//! `library_diff`: analyse a music library once, then compare two analyzer versions on it, or look
//! for tracks that read wrongly.
//!
//! ```text
//! library_diff dump LIST --out DIR [--workers N]   # LIST: one audio path per line
//! library_diff diff A B                            # two dump directories
//! library_diff anomalies A [--conf 0.8] [--percussive 0.1]
//! ```
//!
//! `dump` writes `DIR/<hash>.json` (the chart; the hash is the FNV-1a 64 of the path, in hex) and
//! `DIR/index.jsonl` (`{"hash", "path"}`, with an `error` for a file that failed). It is
//! resumable: a file whose chart (or error) is already in the index is skipped, so a stopped
//! dump can be started again with the same command. The library is only read.

#[path = "support/metrics.rs"]
mod metrics;

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail};
use chart_analyzer::analyze_file;
use chart_analyzer::chart::Chart;
use fsio::FsIo;
use serde_json::{Value, json};

/// A tempo this far outside what music has (bpm) is suspect.
const BPM_RANGE: (f64, f64) = (60.0, 200.0);
/// More than this share of beats with a confidence under `LOW_CONF` marks a track.
const LOW_CONF_SHARE: f64 = 0.4;
const LOW_CONF: f64 = 0.5;

fn hash_of(path: &str) -> String {
    format!("{:016x}", metrics::fnv1a(path.as_bytes()))
}

/// The `hash -> path` map of a dump (`None` paths for files that failed are kept apart).
fn read_index(dir: &Path) -> Result<Vec<Value>> {
    let path = dir.join("index.jsonl");
    if !path.exists() {
        return Ok(vec![]);
    }
    fs::read_to_string(&path)?
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| Ok(serde_json::from_str(l)?))
        .collect()
}

fn dump(list: &Path, out: &Path, workers: usize) -> Result<()> {
    fs::create_dir_all(out)?;
    let paths: Vec<String> = fs::read_to_string(list)?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect();
    let done: HashSet<String> = read_index(out)?
        .iter()
        .filter_map(|v| v.get("hash")?.as_str().map(str::to_string))
        .collect();
    let todo: Vec<&String> = paths
        .iter()
        .filter(|p| !done.contains(&hash_of(p)))
        .collect();
    eprintln!(
        "{} files in the list, {} done, {} to do",
        paths.len(),
        paths.len() - todo.len(),
        todo.len()
    );
    let index = Mutex::new(
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(out.join("index.jsonl"))?,
    );
    let next = AtomicUsize::new(0);
    let finished = AtomicUsize::new(0);
    let start = Instant::now();
    thread::scope(|scope| {
        for _ in 0..workers.max(1) {
            scope.spawn(|| {
                let fsio = FsIo::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = todo.get(i) else { break };
                    let hash = hash_of(path);
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        analyze_file(&fsio, Path::new(path.as_str()), &AtomicBool::new(false))
                    }))
                    .unwrap_or_else(|_| Err(anyhow!("the analysis panicked")));
                    let entry = match result.and_then(|chart| write_chart(out, &hash, &chart)) {
                        Ok(()) => json!({"hash": hash, "path": path}),
                        Err(e) => json!({"hash": hash, "path": path, "error": format!("{e:#}")}),
                    };
                    if let Some(e) = entry.get("error") {
                        eprintln!("failed: {path}: {e}");
                    }
                    // A lock poisoned by another worker's panic still holds a usable file.
                    let mut f = index.lock().unwrap_or_else(|p| p.into_inner());
                    if let Err(e) = writeln!(f, "{entry}").and_then(|()| f.flush()) {
                        eprintln!("cannot write the index: {e}");
                    }
                    drop(f);
                    let n = finished.fetch_add(1, Ordering::Relaxed) + 1;
                    if n.is_multiple_of(25) || n == todo.len() {
                        eprintln!(
                            "{n}/{} files, {:.0} s",
                            todo.len(),
                            start.elapsed().as_secs_f64()
                        );
                    }
                }
            });
        }
    });
    Ok(())
}

/// Writes the chart to a temporary name and renames it, so that a killed run leaves no
/// half-written chart that a restart would take for done (the index line comes after it).
fn write_chart(dir: &Path, hash: &str, chart: &Chart) -> Result<()> {
    let tmp = dir.join(format!("{hash}.json.tmp"));
    fs::write(&tmp, serde_json::to_vec(chart)?)?;
    fs::rename(&tmp, dir.join(format!("{hash}.json")))?;
    Ok(())
}

/// The charts of a dump by hash, with their paths.
struct Dump {
    dir: PathBuf,
    paths: BTreeMap<String, String>,
    failed: usize,
}

impl Dump {
    fn open(dir: &Path) -> Result<Dump> {
        let mut paths = BTreeMap::new();
        let mut failed = 0;
        for v in read_index(dir)? {
            let (Some(h), Some(p)) = (
                v.get("hash").and_then(Value::as_str),
                v.get("path").and_then(Value::as_str),
            ) else {
                continue;
            };
            if v.get("error").is_some() {
                failed += 1;
            } else {
                paths.insert(h.to_string(), p.to_string());
            }
        }
        if paths.is_empty() && failed == 0 {
            bail!("{} has no index.jsonl, or it is empty", dir.display());
        }
        Ok(Dump {
            dir: dir.to_path_buf(),
            paths,
            failed,
        })
    }

    fn chart(&self, hash: &str) -> Result<Chart> {
        let p = self.dir.join(format!("{hash}.json"));
        serde_json::from_slice(&fs::read(&p).with_context(|| p.display().to_string())?)
            .with_context(|| p.display().to_string())
    }
}

fn beat_times(c: &Chart) -> Vec<f64> {
    c.beats.iter().map(|b| b.t).collect()
}

/// For each track in both dumps: the tempo before and after, how the tempo class changed (`B`
/// against `A` as if `A` were the truth: ok, double, half, other, none), the beat agreement (beat F
/// of `B`'s beats against `A`'s), the meter change and the beat counts. One tab-separated line
/// each; a summary follows on stderr.
fn diff(a: &Path, b: &Path) -> Result<()> {
    let (a, b) = (Dump::open(a)?, Dump::open(b)?);
    println!("path\tbpm_a\tbpm_b\ttempo_change\tbeat_f_b_vs_a\tmeter_a\tmeter_b\tbeats_a\tbeats_b");
    let (mut compared, mut same_tempo, mut unreadable) = (0, 0, 0);
    let mut by_class: BTreeMap<&str, usize> = BTreeMap::new();
    let mut agreements = vec![];
    for (hash, path) in &a.paths {
        if !b.paths.contains_key(hash) {
            continue;
        }
        let (Ok(ca), Ok(cb)) = (a.chart(hash), b.chart(hash)) else {
            unreadable += 1;
            continue;
        };
        compared += 1;
        let class = if ca.tempo.bpm <= 0.0 {
            if cb.tempo.bpm <= 0.0 {
                "none→none"
            } else {
                "none→tempo"
            }
        } else {
            metrics::tempo_class(cb.tempo.bpm, ca.tempo.bpm).name()
        };
        same_tempo += usize::from(class == "ok");
        *by_class.entry(class).or_default() += 1;
        let (ba, bb) = (beat_times(&ca), beat_times(&cb));
        let agreement = if ba.is_empty() && bb.is_empty() {
            1.0
        } else {
            metrics::beat_f(&ba, &bb)
        };
        agreements.push(agreement);
        println!(
            "{path}\t{:.2}\t{:.2}\t{class}\t{agreement:.3}\t{}\t{}\t{}\t{}",
            ca.tempo.bpm,
            cb.tempo.bpm,
            ca.meter.beats_per_bar,
            cb.meter.beats_per_bar,
            ba.len(),
            bb.len()
        );
    }
    eprintln!(
        "compared {compared} tracks ({unreadable} unreadable); tempo unchanged on {same_tempo}"
    );
    eprintln!("B against A, by tempo class: {by_class:?}");
    if let Some(m) = metrics::median(&agreements) {
        eprintln!("median beat F of B against A: {m:.3}");
    }
    Ok(())
}

/// The tracks that read suspiciously: a confident tempo but almost nothing percussive (a pulse
/// that is not a drum, or a tempo read off sustained sound); a tempo outside 60 to 200 bpm; and
/// more than 40 % of the beats with a confidence under 0.5.
fn anomalies(a: &Path, conf: f64, percussive: f64) -> Result<()> {
    let dump = Dump::open(a)?;
    let (mut n, mut unreadable, mut no_tempo) = (0, 0, 0);
    let mut lists: [Vec<String>; 3] = Default::default();
    for (hash, path) in &dump.paths {
        let Ok(c) = dump.chart(hash) else {
            unreadable += 1;
            continue;
        };
        n += 1;
        let perc = metrics::mean(&c.curves.percussive).unwrap_or(0.0);
        if c.tempo.confidence >= conf && perc < percussive {
            lists[0].push(format!(
                "{path}\tbpm {:.1}\ttempo conf {:.2}\tpercussive {perc:.3}",
                c.tempo.bpm, c.tempo.confidence
            ));
        }
        if c.tempo.bpm <= 0.0 {
            no_tempo += 1;
        } else if c.tempo.bpm < BPM_RANGE.0 || c.tempo.bpm > BPM_RANGE.1 {
            lists[1].push(format!(
                "{path}\tbpm {:.1}\ttempo conf {:.2}",
                c.tempo.bpm, c.tempo.confidence
            ));
        }
        if !c.beats.is_empty() {
            let low = c.beats.iter().filter(|b| b.confidence < LOW_CONF).count() as f64
                / c.beats.len() as f64;
            if low > LOW_CONF_SHARE {
                lists[2].push(format!(
                    "{path}\tlow-confidence beats {:.0} %\tbeats {}",
                    low * 100.0,
                    c.beats.len()
                ));
            }
        }
    }
    let titles = [
        format!("tempo confidence >= {conf} but mean percussive < {percussive}"),
        format!("bpm outside {}-{}", BPM_RANGE.0, BPM_RANGE.1),
        format!(
            "more than {:.0} % of beats with confidence < {LOW_CONF}",
            LOW_CONF_SHARE * 100.0
        ),
    ];
    for (title, list) in titles.iter().zip(&lists) {
        println!("## {title}: {} tracks", list.len());
        list.iter().for_each(|l| println!("{l}"));
        println!();
    }
    println!(
        "{n} charts read ({unreadable} unreadable, {} failed in the dump, {no_tempo} with no tempo)",
        dump.failed
    );
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
    };
    let positional: Vec<&String> = {
        let mut v = vec![];
        let mut skip = false;
        for a in args.iter().skip(1) {
            if skip {
                skip = false;
            } else if a.starts_with("--") {
                skip = true;
            } else {
                v.push(a);
            }
        }
        v
    };
    let usage = || {
        anyhow!("usage: library_diff dump LIST --out DIR [--workers N] | diff A B | anomalies A")
    };
    match args.first().map(String::as_str) {
        Some("dump") => {
            let list = positional.first().ok_or_else(usage)?;
            let out = flag("--out").context("dump needs --out DIR")?;
            let workers = flag("--workers").map_or(Ok(2), |w| w.parse())?;
            dump(Path::new(list), Path::new(out), workers)
        }
        Some("diff") => match positional.as_slice() {
            [a, b] => diff(Path::new(a), Path::new(b)),
            _ => Err(usage()),
        },
        Some("anomalies") => {
            let a = positional.first().ok_or_else(usage)?;
            let conf = flag("--conf").map_or(Ok(0.8), |v| v.parse())?;
            let perc = flag("--percussive").map_or(Ok(0.1), |v| v.parse())?;
            anomalies(Path::new(a), conf, perc)
        }
        _ => Err(usage()),
    }
}
