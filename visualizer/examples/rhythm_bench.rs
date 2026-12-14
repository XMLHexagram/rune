//! The cost of the player's live path (design §6.2, Phase 5a): dev tracks pushed through the beat
//! tracker and the scene's audio analysis ([`visualizer::LiveReplay`], the production path), at
//! both sample rates, three frame rates and a backlog and an empty-frame pattern.
//!
//! ```text
//! rhythm_bench run     --split dev --split-file F --manifest M --tracks LIST [--count 10]
//!                      [--reps 3] --out bench.json
//! rhythm_bench min     RUN.json RUN.json ... --out min.json
//! rhythm_bench verdict --base A.json --new B.json
//! ```
//!
//! `run` takes the first `--count` tracks of LIST (each must be a dev track of the pinned split)
//! and, for each setting, feeds all of them frame by frame, timing each frame (wall time and
//! thread CPU time). It reports, per setting, the CPU seconds per second of audio (mean) and the
//! 50th, 99th percentile and the maximum of a frame's wall time, each the best (lowest) of
//! `--reps` repetitions, so that load from other processes moves it less.
//!
//! `min` keeps, per setting and statistic, the lowest over several runs. A single run of a tree moves
//! by a factor of two under the load of other processes, so each tree is run several times, the
//! runs of the trees taking turns, and `verdict` is read on the lowest of each.
//!
//! `verdict` fails (exit 1) unless for every setting of BASE that NEW also has: mean <= 1.02x,
//! p99 <= 1.05x, worst frame <= 1.10x, and at 60 fps the p99 is at most 0.25 ms (when BASE is
//! above that already, at most BASE + 5 %).

#[path = "../../chart-analyzer/examples/support/guard.rs"]
#[allow(dead_code)]
mod guard;
#[path = "support/replay.rs"]
mod replay;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use visualizer::LiveReplay;

use replay::{Setting, decode_track, frames, quantile, resample, settings};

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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Stats {
    /// CPU seconds a second of audio costs.
    mean: f64,
    p50_ms: f64,
    p99_ms: f64,
    max_ms: f64,
    frames: usize,
}

/// One pass of `setting` over `tracks` (each already at `setting.rate`).
fn pass(tracks: &[Vec<f32>], setting: Setting) -> Stats {
    let (mut cpu, mut audio) = (0.0, 0.0);
    let mut walls: Vec<f64> = vec![];
    for x in tracks {
        let mut live = LiveReplay::new(setting.rate, 1);
        let dt = 1.0 / f64::from(setting.fps);
        let mut sink = 0.0f32;
        for (i, r) in frames(x.len(), setting).into_iter().enumerate() {
            let (w, c) = (Instant::now(), thread_cpu());
            let f = live.frame(&x[r], dt, None, (i as f64 * dt, true));
            cpu += thread_cpu() - c;
            walls.push(w.elapsed().as_secs_f64() * 1e3);
            sink += f.music.energy + f.music.bass;
        }
        std::hint::black_box(sink);
        audio += x.len() as f64 / f64::from(setting.rate);
    }
    walls.sort_by(f64::total_cmp);
    Stats {
        mean: cpu / audio,
        p50_ms: quantile(&walls, 0.5),
        p99_ms: quantile(&walls, 0.99),
        max_ms: walls.last().copied().unwrap_or(0.0),
        frames: walls.len(),
    }
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn run(args: &[String]) -> Result<()> {
    let pinned = guard::open(
        flag(args, "--split"),
        flag(args, "--split-file").map(Path::new),
        flag(args, "--manifest").map(Path::new),
    )?;
    let list = fs::read_to_string(flag(args, "--tracks").context("--tracks LIST")?)?;
    let count: usize = flag(args, "--count").map_or(Ok(10), str::parse)?;
    let reps: usize = flag(args, "--reps").map_or(Ok(3), str::parse)?;
    let out = flag(args, "--out").context("--out FILE")?;
    let paths: Vec<&str> = list
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .take(count)
        .collect();
    pinned.check_rows(paths.iter().copied(), false)?;
    let decoded: Vec<Vec<f32>> = paths
        .iter()
        .map(|p| decode_track(&PathBuf::from(p)))
        .collect::<Result<_>>()?;
    let mut table = serde_json::Map::new();
    for setting in settings() {
        let tracks: Vec<Vec<f32>> = decoded.iter().map(|x| resample(x, setting.rate)).collect();
        let mut best: Option<Stats> = None;
        for _ in 0..reps {
            let s = pass(&tracks, setting);
            best = Some(best.map_or(s, |b| Stats {
                mean: b.mean.min(s.mean),
                p50_ms: b.p50_ms.min(s.p50_ms),
                p99_ms: b.p99_ms.min(s.p99_ms),
                max_ms: b.max_ms.min(s.max_ms),
                frames: s.frames,
            }));
        }
        let s = best.context("--reps is 0")?;
        eprintln!(
            "{:28} mean {:.5} cpu/s  p50 {:.4} ms  p99 {:.4} ms  max {:.3} ms  ({} frames)",
            setting.key(),
            s.mean,
            s.p50_ms,
            s.p99_ms,
            s.max_ms,
            s.frames
        );
        table.insert(
            setting.key(),
            json!({"fps": setting.fps, "mean": s.mean, "p50_ms": s.p50_ms, "p99_ms": s.p99_ms,
                   "max_ms": s.max_ms, "frames": s.frames}),
        );
    }
    let doc =
        json!({"tracks": paths, "reps": reps, "identity": pinned.identity(), "settings": table});
    fs::write(out, serde_json::to_string_pretty(&doc)? + "\n")?;
    Ok(())
}

fn load(path: &str) -> Result<BTreeMap<String, Value>> {
    let doc: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    Ok(doc["settings"]
        .as_object()
        .context("no settings")?
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect())
}

/// The failures of NEW against BASE (empty: it passes), and a table of both.
fn judge(base: &BTreeMap<String, Value>, new: &BTreeMap<String, Value>) -> (String, Vec<String>) {
    let mut table = String::from(
        "| setting | mean x | p99 x | max x | p99 ms (base, new) |\n|---|---|---|---|---|\n",
    );
    let mut fails = vec![];
    for (key, n) in new {
        let Some(b) = base.get(key) else { continue };
        let f = |v: &Value, k: &str| v[k].as_f64().unwrap_or(0.0);
        let ratio = |k: &str| f(n, k) / f(b, k).max(1e-12);
        let (mean, p99, max) = (ratio("mean"), ratio("p99_ms"), ratio("max_ms"));
        table += &format!(
            "| {key} | {mean:.3} | {p99:.3} | {max:.3} | {:.4}, {:.4} |\n",
            f(b, "p99_ms"),
            f(n, "p99_ms")
        );
        if mean > 1.02 {
            fails.push(format!("{key}: mean {mean:.3}x"));
        }
        if p99 > 1.05 {
            fails.push(format!("{key}: p99 {p99:.3}x"));
        }
        if max > 1.10 {
            fails.push(format!("{key}: worst frame {max:.3}x"));
        }
        if n["fps"] == 60 {
            let budget = 0.25f64.max(f(b, "p99_ms") * 1.05);
            if f(n, "p99_ms") > budget {
                fails.push(format!(
                    "{key}: p99 {:.4} ms over the {budget:.4} ms budget",
                    f(n, "p99_ms")
                ));
            }
        }
    }
    (table, fails)
}

fn verdict(args: &[String]) -> Result<bool> {
    let base = load(flag(args, "--base").context("--base FILE")?)?;
    let new = load(flag(args, "--new").context("--new FILE")?)?;
    let (table, fails) = judge(&base, &new);
    print!("{table}");
    for f in &fails {
        println!("FAIL {f}");
    }
    println!(
        "\nRESULT: {}",
        if fails.is_empty() { "PASS" } else { "FAIL" }
    );
    Ok(fails.is_empty())
}

/// The lowest of each statistic over the settings of several runs.
fn lowest(runs: &[BTreeMap<String, Value>]) -> Value {
    let mut out = serde_json::Map::new();
    for key in runs[0].keys() {
        let mut cell = runs[0][key].clone();
        for stat in ["mean", "p50_ms", "p99_ms", "max_ms"] {
            let low = runs
                .iter()
                .filter_map(|r| r.get(key)?[stat].as_f64())
                .fold(f64::INFINITY, f64::min);
            cell[stat] = json!(low);
        }
        out.insert(key.clone(), cell);
    }
    json!({"runs": runs.len(), "settings": out})
}

fn min_command(args: &[String]) -> Result<()> {
    let out = flag(args, "--out").context("--out FILE")?;
    let files: Vec<&String> = args.iter().take_while(|a| !a.starts_with("--")).collect();
    if files.is_empty() {
        bail!("rhythm_bench min RUN.json ... --out FILE");
    }
    let runs: Vec<_> = files.iter().map(|f| load(f)).collect::<Result<_>>()?;
    fs::write(out, serde_json::to_string_pretty(&lowest(&runs))? + "\n")?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("run") => run(&args[1..]),
        Some("min") => min_command(&args[1..]),
        Some("verdict") => {
            if !verdict(&args[1..])? {
                std::process::exit(1);
            }
            Ok(())
        }
        _ => bail!("rhythm_bench run|min|verdict (see the head of the file)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(fps: u32, mean: f64, p99: f64, max: f64) -> BTreeMap<String, Value> {
        BTreeMap::from([(
            "44100hz_60fps_steady".to_string(),
            json!({"fps": fps, "mean": mean, "p99_ms": p99, "max_ms": max}),
        )])
    }

    #[test]
    fn the_lowest_of_several_runs_is_taken_per_statistic() {
        let a = cell(60, 0.02, 0.3, 1.0);
        let b = cell(60, 0.01, 0.4, 0.5);
        let low = lowest(&[a, b]);
        let c = &low["settings"]["44100hz_60fps_steady"];
        assert_eq!(
            (
                c["mean"].as_f64(),
                c["p99_ms"].as_f64(),
                c["max_ms"].as_f64()
            ),
            (Some(0.01), Some(0.3), Some(0.5))
        );
    }

    #[test]
    fn the_verdict_holds_the_three_ratios_and_the_budget_at_60_fps() {
        let base = cell(60, 0.01, 0.2, 1.0);
        assert!(judge(&base, &cell(60, 0.0102, 0.21, 1.1)).1.is_empty());
        assert_eq!(judge(&base, &cell(60, 0.0103, 0.2, 1.0)).1.len(), 1);
        assert_eq!(judge(&base, &cell(60, 0.01, 0.211, 1.0)).1.len(), 1);
        assert_eq!(judge(&base, &cell(60, 0.01, 0.2, 1.11)).1.len(), 1);
        // Under the ratios and over 0.25 ms at 60 fps: the budget fails.
        let slow = cell(60, 0.01, 0.2, 1.0);
        assert_eq!(judge(&slow, &cell(60, 0.01, 0.26, 1.0)).1.len(), 2);
        // A baseline already over the budget gets baseline + 5 %.
        let over = cell(60, 0.01, 0.30, 1.0);
        assert!(judge(&over, &cell(60, 0.01, 0.31, 1.0)).1.is_empty());
        // The budget is for 60 fps only.
        assert!(
            judge(&cell(20, 0.01, 0.3, 1.0), &cell(20, 0.01, 0.3, 1.0))
                .1
                .is_empty()
        );
    }
}
