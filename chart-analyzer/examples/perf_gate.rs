//! The performance gate of Phase 5 (design §6.2): CPU, wall time and peak memory of the analysis,
//! the same driver built over each tree.
//!
//! ```text
//! perf_gate tracks  --split dev --split-file F --manifest M --list bench-tracks.txt --longest 3 --out tracks.txt
//! perf_gate time    --tracks tracks.txt [--first 16] --reps 5 --out matrix.json
//! perf_gate rss     --track PATH --cell NAME            (one run, for `/usr/bin/time -l`)
//! perf_gate verdict --base m1.json m2.json m3.json --new n1.json n2.json n3.json [--limit 1.02]
//! perf_gate rss-verdict --base rss-base.json --new rss-new.json   (the summed peak RSS may be 2 % over)
//! ```
//!
//! `tracks` is the one command that reads the split: it keeps the listed tracks that are dev
//! tracks of the pinned split (any other is an error) and adds the longest dev tracks by file
//! size (for the memory runs). `time`, `rss` and `verdict` read that list only (so the same
//! driver builds over `ae587d38e`, which has neither the guard nor its dependencies, with
//! `RUSTFLAGS="--cfg perf_legacy"`: that tree has the chart path only, no bundle and no prior).
//!
//! (`--first N` times only the first N: the list is the bench tracks, then the longest dev tracks, which
//! are for the memory runs.) `time` decodes each track once, outside the timing, and times each cell `reps` times, in
//! turn, taking the best wall time and the best thread CPU time (`CLOCK_THREAD_CPUTIME_ID`).
//! The cells are `{chart, bundle} x {compute, decode} x {none, some}`: compute is the analysis
//! of decoded samples, decode is `analyze_file*` (decode included); `some` is a fixed prior.
//!
//! `verdict` reads 3 matrices of each tree (made interleaved, each the best of 5 per track),
//! takes per cell the median of the 3 sums, and fails (exit 1) when a cell of NEW is more than
//! `--limit` times BASE in CPU or in wall time. Cells BASE lacks are not compared.
#![allow(unexpected_cfgs)]

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use chart_analyzer::decode;
use fsio::FsIo;
use serde_json::{Value, json};

#[cfg(not(perf_legacy))]
#[path = "support/guard.rs"]
#[allow(dead_code)] // the guard serves several runners; this one opens the split only
mod guard;

#[repr(C)]
struct Timespec {
    sec: i64,
    nsec: i64,
}

unsafe extern "C" {
    fn clock_gettime(clock: u32, ts: *mut Timespec) -> i32;
}

/// CPU seconds this thread has used (macOS `CLOCK_THREAD_CPUTIME_ID`).
fn thread_cpu() -> f64 {
    let mut ts = Timespec { sec: 0, nsec: 0 };
    // SAFETY: `ts` is a valid `timespec` for the call to fill.
    unsafe { clock_gettime(16, &mut ts) };
    ts.sec as f64 + ts.nsec as f64 * 1e-9
}

#[cfg(perf_legacy)]
const CELLS: [&str; 2] = ["chart_compute_none", "chart_decode_none"];
#[cfg(not(perf_legacy))]
const CELLS: [&str; 8] = [
    "chart_compute_none",
    "chart_decode_none",
    "chart_compute_some",
    "chart_decode_some",
    "bundle_compute_none",
    "bundle_decode_none",
    "bundle_compute_some",
    "bundle_decode_some",
];

/// A fixed prior: the same in every tree and every run.
#[cfg(not(perf_legacy))]
fn fixed_prior() -> chart_analyzer::SemanticPrior {
    use chart_analyzer::{PriorValue, SemanticPrior};
    let v = |value| {
        Some(PriorValue {
            value,
            confidence: 0.8,
        })
    };
    SemanticPrior {
        drum_presence: v(0.9),
        instrumental: v(0.6),
        tempo_hint_bpm: v(120.0),
        ..SemanticPrior::default()
    }
}

/// Runs one cell and returns a number that depends on the result (so nothing is optimised away).
fn run_cell(cell: &str, pcm: &[f32], path: &Path, fsio: &FsIo) -> Result<f64> {
    let cancel = AtomicBool::new(false);
    #[cfg(perf_legacy)]
    {
        let chart = match cell {
            "chart_compute_none" => chart_analyzer::analyze(pcm),
            "chart_decode_none" => chart_analyzer::analyze_file(fsio, path, &cancel)?,
            other => bail!("unknown cell {other}"),
        };
        Ok(chart.tempo.bpm + chart.beats.len() as f64)
    }
    #[cfg(not(perf_legacy))]
    {
        use chart_analyzer::{Params, analyze_bundle_with_prior, analyze_file_bundle_with_prior};
        use chart_analyzer::{analyze_file_with_prior, analyze_with_prior};
        let params = Params::default();
        let prior = fixed_prior();
        let p = if cell.ends_with("_some") {
            Some(&prior)
        } else {
            None
        };
        Ok(
            match cell.trim_end_matches("_none").trim_end_matches("_some") {
                "chart_compute" => {
                    let c = analyze_with_prior(pcm, p, &params)?;
                    c.tempo.bpm + c.beats.len() as f64
                }
                "chart_decode" => {
                    let c = analyze_file_with_prior(fsio, path, &cancel, p, &params)?;
                    c.tempo.bpm + c.beats.len() as f64
                }
                "bundle_compute" => {
                    let b = analyze_bundle_with_prior(pcm, p, &params)?;
                    b.tempo.bpm + b.motion.beats.len() as f64
                }
                "bundle_decode" => {
                    let b = analyze_file_bundle_with_prior(fsio, path, &cancel, p, &params)?;
                    b.tempo.bpm + b.motion.beats.len() as f64
                }
                other => bail!("unknown cell {other}"),
            },
        )
    }
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

/// The values after `name` up to the next flag.
fn values<'a>(args: &'a [String], name: &str) -> Vec<&'a str> {
    args.iter()
        .skip_while(|a| *a != name)
        .skip(1)
        .take_while(|a| !a.starts_with("--"))
        .map(String::as_str)
        .collect()
}

fn read_list(path: &str) -> Result<Vec<String>> {
    Ok(fs::read_to_string(path)
        .with_context(|| path.to_string())?
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect())
}

#[cfg(not(perf_legacy))]
fn tracks(args: &[String]) -> Result<()> {
    let pinned = guard::open(
        flag(args, "--split"),
        flag(args, "--split-file").map(Path::new),
        flag(args, "--manifest").map(Path::new),
    )?;
    let mut list = read_list(flag(args, "--list").context("--list FILE")?)?;
    for t in &list {
        if !pinned.is_dev(t) {
            bail!("{t} is not a dev track of the pinned split");
        }
    }
    let longest: usize = flag(args, "--longest").map_or(Ok(0), str::parse)?;
    let mut by_size: Vec<(u64, String)> = pinned
        .dev()
        .filter(|a| !list.iter().any(|l| l == a))
        .filter_map(|a| fs::metadata(a).ok().map(|m| (m.len(), a.to_string())))
        .collect();
    by_size.sort_by(|a, b| b.cmp(a));
    list.extend(by_size.into_iter().take(longest).map(|(_, a)| a));
    let out = flag(args, "--out").context("--out FILE")?;
    fs::write(out, list.join("\n") + "\n")?;
    eprintln!("{} tracks in {out}", list.len());
    Ok(())
}

#[cfg(perf_legacy)]
fn tracks(_: &[String]) -> Result<()> {
    bail!("`tracks` is not in the legacy build: make the list with the current tree")
}

fn time(args: &[String]) -> Result<()> {
    let mut tracks = read_list(flag(args, "--tracks").context("--tracks FILE")?)?;
    if let Some(n) = flag(args, "--first") {
        tracks.truncate(n.parse()?);
    }
    let reps: usize = flag(args, "--reps").map_or(Ok(5), str::parse)?;
    let out = flag(args, "--out").context("--out FILE")?;
    let only = flag(args, "--cells");
    let fsio = FsIo::new();
    let cancel = AtomicBool::new(false);
    let mut rows = vec![];
    for t in &tracks {
        let path = PathBuf::from(t);
        let mut pcm = Vec::new();
        decode::decode_with(&fsio, &path, &cancel, &mut |s| pcm.extend_from_slice(s))
            .with_context(|| t.clone())?;
        for cell in CELLS {
            if only.is_some_and(|o| !o.split(',').any(|c| c == cell)) {
                continue;
            }
            let (mut wall, mut cpu, mut sink) = (f64::MAX, f64::MAX, 0.0);
            for _ in 0..reps {
                let (s, c) = (Instant::now(), thread_cpu());
                sink += run_cell(cell, &pcm, &path, &fsio)?;
                wall = wall.min(s.elapsed().as_secs_f64());
                cpu = cpu.min(thread_cpu() - c);
            }
            eprintln!("{wall:7.3}s wall {cpu:7.3}s cpu  {cell:20} {t} (sink {sink:.1})");
            rows.push(json!({"audio": t, "cell": cell, "wall": wall, "cpu": cpu}));
        }
    }
    fs::write(
        out,
        serde_json::to_string(&json!({"reps": reps, "rows": rows}))? + "\n",
    )?;
    Ok(())
}

fn rss(args: &[String]) -> Result<()> {
    let track = flag(args, "--track").context("--track PATH")?;
    let cell = flag(args, "--cell").context("--cell NAME")?;
    let path = PathBuf::from(track);
    let fsio = FsIo::new();
    let mut pcm = Vec::new();
    if cell.contains("compute") {
        decode::decode_with(&fsio, &path, &AtomicBool::new(false), &mut |s| {
            pcm.extend_from_slice(s)
        })?;
    }
    let sink = run_cell(cell, &pcm, &path, &fsio)?;
    println!("{sink}");
    Ok(())
}

/// Per cell, the sum over the tracks of the best times of one matrix.
fn sums(path: &str) -> Result<BTreeMap<String, (f64, f64)>> {
    let doc: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    let mut sums: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    for r in doc["rows"].as_array().context("no rows")? {
        let s = sums
            .entry(r["cell"].as_str().unwrap().to_string())
            .or_default();
        s.0 += r["wall"].as_f64().unwrap();
        s.1 += r["cpu"].as_f64().unwrap();
    }
    Ok(sums)
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// The median over matrices of a cell's sums: `(wall, cpu)`.
fn medians(files: &[&str]) -> Result<BTreeMap<String, (f64, f64)>> {
    let all: Vec<_> = files.iter().map(|f| sums(f)).collect::<Result<_>>()?;
    let mut out = BTreeMap::new();
    for cell in all[0].keys() {
        let w: Vec<f64> = all
            .iter()
            .filter_map(|m| m.get(cell))
            .map(|s| s.0)
            .collect();
        let c: Vec<f64> = all
            .iter()
            .filter_map(|m| m.get(cell))
            .map(|s| s.1)
            .collect();
        out.insert(cell.clone(), (median(w), median(c)));
    }
    Ok(out)
}

fn verdict(args: &[String]) -> Result<bool> {
    let limit: f64 = flag(args, "--limit").map_or(Ok(1.02), str::parse)?;
    let (base, new) = (
        medians(&values(args, "--base"))?,
        medians(&values(args, "--new"))?,
    );
    println!("| cell | base wall s | new wall s | wall x | base cpu s | new cpu s | cpu x |");
    println!("|---|---|---|---|---|---|---|");
    let mut ok = true;
    for (cell, &(nw, nc)) in &new {
        let Some(&(bw, bc)) = base.get(cell) else {
            continue;
        };
        let (rw, rc) = (nw / bw, nc / bc);
        let bad = rw > limit || rc > limit;
        ok &= !bad;
        println!(
            "| {cell} | {bw:.2} | {nw:.2} | {rw:.3} | {bc:.2} | {nc:.2} | {rc:.3} |{}",
            if bad { " FAIL" } else { "" }
        );
    }
    println!(
        "\nRESULT: {} (limit {limit}x, CPU and wall)",
        if ok { "PASS" } else { "FAIL" }
    );
    Ok(ok)
}

/// The memory verdict. One process's peak RSS of the same binary on the same track varies by 2 to 4
/// MB from run to run (allocator and load: measured, Phase 5a), so no single track can show the
/// design's +max(1 MB, 2 %) per track. The gate is on the whole: over the tracks and cells both
/// have, the summed lowest peak of NEW may be at most 2 % over BASE's; the tracks that pass the
/// per-track rule's size are listed, not gating.
fn judge_rss(
    base: &BTreeMap<(String, String), f64>,
    new: &BTreeMap<(String, String), f64>,
) -> (bool, String) {
    let (mut sb, mut sn, mut n, mut over) = (0.0, 0.0, 0usize, 0usize);
    let mut worst = (0.0f64, String::new());
    for (key, &x) in new {
        let Some(&b) = base.get(key) else { continue };
        sb += b;
        sn += x;
        n += 1;
        if x > b + (1024.0f64).max(b * 0.02) {
            over += 1;
        }
        if x - b > worst.0 {
            worst = (x - b, format!("{} {}", key.1, key.0));
        }
    }
    let ratio = if sb > 0.0 { sn / sb } else { f64::NAN };
    let ok = n > 0 && ratio <= 1.02;
    let text = format!(
        "{n} tracks and cells: summed peak RSS {sn:.0} kB against {sb:.0} kB = {ratio:.4}x; {over} over the per-track +max(1 MB, 2 %) (noise, not gating); worst +{:.0} kB ({})\nRESULT: {} (limit 1.02x over the whole)",
        worst.0,
        worst.1,
        if ok { "PASS" } else { "FAIL" }
    );
    (ok, text)
}

/// `{"rows": [{"audio","cell","kb"}]}` of both (see [`judge_rss`]).
fn rss_verdict(args: &[String]) -> Result<bool> {
    let load = |name: &str| -> Result<BTreeMap<(String, String), f64>> {
        let doc: Value = serde_json::from_str(&fs::read_to_string(
            flag(args, name).with_context(|| name.to_string())?,
        )?)?;
        Ok(doc["rows"]
            .as_array()
            .context("no rows")?
            .iter()
            .map(|r| {
                (
                    (
                        r["audio"].as_str().unwrap().to_string(),
                        r["cell"].as_str().unwrap().to_string(),
                    ),
                    r["kb"].as_f64().unwrap(),
                )
            })
            .collect())
    };
    let (ok, text) = judge_rss(&load("--base")?, &load("--new")?);
    println!("{text}");
    Ok(ok)
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("tracks") => tracks(&args[1..]),
        Some("time") => time(&args[1..]),
        Some("rss") => rss(&args[1..]),
        Some("verdict") => {
            if !verdict(&args[1..])? {
                std::process::exit(1);
            }
            Ok(())
        }
        Some("rss-verdict") => {
            if !rss_verdict(&args[1..])? {
                std::process::exit(1);
            }
            Ok(())
        }
        _ => bail!("perf_gate tracks|time|rss|verdict|rss-verdict (see the head of the file)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matrix(name: &str, wall: f64) -> String {
        let path = env::temp_dir().join(format!("perf_gate_{name}_{}.json", std::process::id()));
        let rows = json!([
            {"audio": "a", "cell": "chart_compute_none", "wall": wall, "cpu": wall},
            {"audio": "b", "cell": "chart_compute_none", "wall": wall, "cpu": wall},
        ]);
        fs::write(&path, json!({"rows": rows}).to_string()).unwrap();
        path.display().to_string()
    }

    #[test]
    fn the_verdict_takes_the_median_of_three_sums_and_the_limit_is_two_percent() {
        let base = ["b1", "b2", "b3"].map(|n| matrix(n, 1.0));
        let args = |new: &[String], limit: &str| -> Vec<String> {
            let mut a: Vec<String> = vec!["--base".into()];
            a.extend(base.iter().cloned());
            a.push("--new".into());
            a.extend(new.iter().cloned());
            a.extend(["--limit".into(), limit.into()]);
            a
        };
        // One slow matrix of three does not decide: the median does.
        let noisy = [matrix("n1", 1.0), matrix("n2", 1.5), matrix("n3", 1.01)];
        assert!(verdict(&args(&noisy, "1.02")).unwrap());
        let slow = [matrix("s1", 1.03), matrix("s2", 1.04), matrix("s3", 1.5)];
        assert!(!verdict(&args(&slow, "1.02")).unwrap());
        let edge = [matrix("e1", 1.02), matrix("e2", 1.02), matrix("e3", 1.02)];
        assert!(verdict(&args(&edge, "1.0200001")).unwrap());
    }

    #[test]
    fn the_memory_gate_is_on_the_sum_and_one_noisy_track_does_not_fail_it() {
        let m = |v: &[f64]| -> BTreeMap<(String, String), f64> {
            v.iter()
                .enumerate()
                .map(|(i, &x)| ((format!("t{i}"), "c".to_string()), x))
                .collect()
        };
        let base = m(&[20_000.0, 20_000.0, 20_000.0, 20_000.0]);
        // One track 4 MB up and another 3 MB down: the sum holds.
        assert!(judge_rss(&base, &m(&[24_000.0, 17_000.0, 20_000.0, 20_000.0])).0);
        // Every track 3 % up: it fails.
        assert!(!judge_rss(&base, &m(&[20_600.0; 4])).0);
        // Nothing in common is no pass.
        assert!(!judge_rss(&base, &BTreeMap::new()).0);
    }

    #[test]
    fn values_stop_at_the_next_flag() {
        let a: Vec<String> = ["--base", "x", "y", "--new", "z"].map(String::from).into();
        assert_eq!(values(&a, "--base"), ["x", "y"]);
        assert_eq!(values(&a, "--new"), ["z"]);
        assert_eq!(median(vec![3.0, 1.0, 2.0]), 2.0);
    }
}
