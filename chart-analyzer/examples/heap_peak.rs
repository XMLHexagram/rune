//! The exact peak of live heap bytes of one analysis, counted by a global allocator: the
//! deterministic counterpart of `perf_gate rss`, whose `maxrss` varies by a few MB from run to run.
//!
//!   heap_peak TRACK [chart|bundle] --split dev --split-file F --manifest M
//!
//! Prints `peak_bytes=N allocs=M` for `analyze_file` (chart) or `analyze_file_bundle` (bundle).
//! Build once with the default features and once with `--no-default-features` (scalar) to compare.
use std::alloc::{GlobalAlloc, Layout, System};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

use anyhow::{Context, Result, bail};
use fsio::FsIo;

// The dev-split guard every runner opens: `--split dev --split-file F --manifest M` is needed and
// the track must be a dev track of the pinned split.
#[path = "support/guard.rs"]
#[allow(dead_code)] // the guard serves several runners; this one opens the split only
mod guard;

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

fn grow(n: usize) {
    let now = LIVE.fetch_add(n, Relaxed) + n;
    PEAK.fetch_max(now, Relaxed);
}

// SAFETY: every call is forwarded unchanged to `System`; the counters only observe the sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        grow(l.size());
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        grow(l.size());
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(l.size(), Relaxed);
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        LIVE.fetch_sub(l.size(), Relaxed);
        grow(new);
        unsafe { System.realloc(p, l, new) }
    }
}

#[global_allocator]
static A: Counting = Counting;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .map(String::as_str)
    };
    let pinned = guard::open(
        flag("--split"),
        flag("--split-file").map(Path::new),
        flag("--manifest").map(Path::new),
    )?;
    let track = args.get(1).context("TRACK")?;
    pinned.check_rows([track.as_str()], false)?;
    let cancel = AtomicBool::new(false);
    let fsio = FsIo::new();
    let path = Path::new(track);
    let base = LIVE.load(Relaxed);
    PEAK.store(base, Relaxed);
    ALLOCS.store(0, Relaxed);
    match args.get(2).map(String::as_str).unwrap_or("chart") {
        "chart" => drop(chart_analyzer::analyze_file(&fsio, path, &cancel)?),
        "bundle" => drop(chart_analyzer::analyze_file_bundle(&fsio, path, &cancel)?),
        other => bail!("unknown mode {other}"),
    }
    println!(
        "peak_bytes={} allocs={}",
        PEAK.load(Relaxed) - base,
        ALLOCS.load(Relaxed)
    );
    Ok(())
}
