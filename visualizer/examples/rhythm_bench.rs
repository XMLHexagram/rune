//! The cost of the player's live path (design §6.2, Phase 5a): dev tracks pushed through the beat
//! tracker and the scene's audio analysis ([`visualizer::LiveReplay`], the production path), at
//! both sample rates, three frame rates and a backlog and an empty-frame pattern.
//!
//! ```text
//! rhythm_bench run     --split dev --split-file F --manifest M --tracks LIST [--count 10]
//!                      [--reps 3] --out bench.json
//! rhythm_bench verdict --base A1.json A2.json A3.json --new B1.json B2.json B3.json
//! ```
//!
//! `run` takes the first `--count` tracks of LIST (each must be a dev track of the pinned split)
//! and, for each setting, feeds all of them frame by frame, timing each frame by thread CPU time
//! (`CLOCK_THREAD_CPUTIME_ID`: a busy host cannot stretch it by scheduling the thread out) and by wall
//! time. It reports the CPU seconds per second of audio (`mean`) and the 50th, 99th percentile and
//! maximum of the CPU time of a frame; the wall p99 and maximum are kept in the JSON for the record.
//! The pass with the lowest `mean` of `--reps` is kept whole, so the four statistics of a run
//! always come from one pass.
//!
//! A single run of a tree moves by a factor of two under the load of other processes, so the trees
//! are run in pairs, one run of each, the order inside the pairs going ABBA (`A B`, `B A`, `A B`),
//! and the run of a pair is never taken apart: `verdict` takes the ratio NEW / BASE of each
//! statistic inside each pair, and the median over the pairs (at least 3) of that ratio.
//!
//! `verdict` fails (exit 1) unless for every setting of NEW: the median mean ratio <= 1.02, the
//! median p99 ratio <= 1.05, the median worst-frame ratio <= 1.10, and at 60 fps the median p99 of
//! NEW is at most 0.25 ms (when the median p99 of BASE is above that already, at most BASE + 5 %).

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
    /// The statistics that gate are of the CPU time of one frame (thread CPU time, which a busy
    /// host cannot stretch by scheduling the thread out); the wall ones are kept for the record.
    p50_ms: f64,
    p99_ms: f64,
    max_ms: f64,
    wall_p99_ms: f64,
    wall_max_ms: f64,
    frames: usize,
}

/// Of two passes the one with the lower mean, whole: its statistics are never mixed with another's.
fn better(best: Option<Stats>, s: Stats) -> Stats {
    match best {
        Some(b) if b.mean <= s.mean => b,
        _ => s,
    }
}

/// One pass of `setting` over `tracks` (each already at `setting.rate`).
fn pass(tracks: &[Vec<f32>], setting: Setting) -> Stats {
    let (mut cpu, mut audio) = (0.0, 0.0);
    let (mut cpus, mut walls): (Vec<f64>, Vec<f64>) = (vec![], vec![]);
    for x in tracks {
        let mut live = LiveReplay::new(setting.rate, 1);
        let dt = 1.0 / f64::from(setting.fps);
        let mut sink = 0.0f32;
        for (i, r) in frames(x.len(), setting).into_iter().enumerate() {
            let (w, c) = (Instant::now(), thread_cpu());
            let f = live.frame(&x[r], dt, None, (i as f64 * dt, true));
            let spent = thread_cpu() - c;
            cpu += spent;
            cpus.push(spent * 1e3);
            walls.push(w.elapsed().as_secs_f64() * 1e3);
            sink += f.music.energy + f.music.bass;
        }
        std::hint::black_box(sink);
        audio += x.len() as f64 / f64::from(setting.rate);
    }
    cpus.sort_by(f64::total_cmp);
    walls.sort_by(f64::total_cmp);
    Stats {
        mean: cpu / audio,
        p50_ms: quantile(&cpus, 0.5),
        p99_ms: quantile(&cpus, 0.99),
        max_ms: cpus.last().copied().unwrap_or(0.0),
        wall_p99_ms: quantile(&walls, 0.99),
        wall_max_ms: walls.last().copied().unwrap_or(0.0),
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
            best = Some(better(best, s));
        }
        let s = best.context("--reps is 0")?;
        eprintln!(
            "{:28} mean {:.5} cpu/s  p50 {:.4} ms  p99 {:.4} ms  max {:.3} ms  (cpu per frame; wall p99 {:.4} max {:.3})  ({} frames)",
            setting.key(),
            s.mean,
            s.p50_ms,
            s.p99_ms,
            s.max_ms,
            s.wall_p99_ms,
            s.wall_max_ms,
            s.frames
        );
        table.insert(
            setting.key(),
            json!({"fps": setting.fps, "mean": s.mean, "p50_ms": s.p50_ms, "p99_ms": s.p99_ms,
                   "max_ms": s.max_ms, "wall_p99_ms": s.wall_p99_ms,
                   "wall_max_ms": s.wall_max_ms, "frames": s.frames}),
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

/// One run's settings.
type Settings = BTreeMap<String, Value>;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// The failures of NEW against BASE over the pairs of runs (empty: it passes), and a table.
fn judge(pairs: &[(Settings, Settings)]) -> Result<(String, Vec<String>)> {
    if pairs.len() < 3 {
        bail!("at least 3 pairs of runs are needed, {} given", pairs.len());
    }
    let mut table = String::from(
        "| setting | mean x | p99 x | max x | p99 ms (base, new) |\n|---|---|---|---|---|\n",
    );
    let mut fails = vec![];
    for key in pairs[0].1.keys() {
        let f = |v: &Settings, k: &str| -> Result<f64> {
            v.get(key)
                .and_then(|c| c[k].as_f64())
                .with_context(|| format!("a run has no {k} for {key}"))
        };
        let ratios = |k: &str| -> Result<f64> {
            let r: Result<Vec<f64>> = pairs
                .iter()
                .map(|(b, n)| Ok(f(n, k)? / f(b, k)?.max(1e-12)))
                .collect();
            Ok(median(r?))
        };
        let (mean, p99, max) = (ratios("mean")?, ratios("p99_ms")?, ratios("max_ms")?);
        let p99s = |side: usize| -> Result<f64> {
            let v: Result<Vec<f64>> = pairs
                .iter()
                .map(|(b, n)| f(if side == 0 { b } else { n }, "p99_ms"))
                .collect();
            Ok(median(v?))
        };
        let (base_p99, new_p99) = (p99s(0)?, p99s(1)?);
        table +=
            &format!("| {key} | {mean:.3} | {p99:.3} | {max:.3} | {base_p99:.4}, {new_p99:.4} |\n");
        if mean > 1.02 {
            fails.push(format!("{key}: mean {mean:.3}x"));
        }
        if p99 > 1.05 {
            fails.push(format!("{key}: p99 {p99:.3}x"));
        }
        if max > 1.10 {
            fails.push(format!("{key}: worst frame {max:.3}x"));
        }
        if f(&pairs[0].1, "fps")? == 60.0 {
            let budget = 0.25f64.max(base_p99 * 1.05);
            if new_p99 > budget {
                fails.push(format!(
                    "{key}: p99 {new_p99:.4} ms over the {budget:.4} ms budget"
                ));
            }
        }
    }
    Ok((table, fails))
}

fn verdict(args: &[String]) -> Result<bool> {
    let (base, new) = (values(args, "--base"), values(args, "--new"));
    if base.len() != new.len() {
        bail!(
            "{} base runs and {} new runs: they go in pairs",
            base.len(),
            new.len()
        );
    }
    let pairs: Vec<_> = base
        .iter()
        .zip(&new)
        .map(|(b, n)| Ok((load(b)?, load(n)?)))
        .collect::<Result<_>>()?;
    let (table, fails) = judge(&pairs)?;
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

/// The values after `name` up to the next flag.
fn values<'a>(args: &'a [String], name: &str) -> Vec<&'a str> {
    args.iter()
        .skip_while(|a| *a != name)
        .skip(1)
        .take_while(|a| !a.starts_with("--"))
        .map(String::as_str)
        .collect()
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("run") => run(&args[1..]),
        Some("verdict") => {
            if !verdict(&args[1..])? {
                std::process::exit(1);
            }
            Ok(())
        }
        _ => bail!("rhythm_bench run|verdict (see the head of the file)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Run = BTreeMap<String, Value>;

    fn cell(fps: u32, mean: f64, p99: f64, max: f64) -> Run {
        BTreeMap::from([(
            "44100hz_60fps_steady".to_string(),
            json!({"fps": fps, "mean": mean, "p99_ms": p99, "max_ms": max}),
        )])
    }

    /// Three pairs where each NEW run is the BASE run of the pair scaled by the same factors.
    fn pairs_of(base: [(f64, f64, f64); 3], scale: (f64, f64, f64), fps: u32) -> Vec<(Run, Run)> {
        base.iter()
            .map(|&(m, p, x)| {
                (
                    cell(fps, m, p, x),
                    cell(fps, m * scale.0, p * scale.1, x * scale.2),
                )
            })
            .collect()
    }

    const BASE: [(f64, f64, f64); 3] = [(0.01, 0.2, 1.0), (0.02, 0.22, 2.0), (0.015, 0.21, 1.5)];

    #[test]
    fn the_verdict_holds_the_three_ratios_inside_the_pairs() {
        let fails = |scale| judge(&pairs_of(BASE, scale, 60)).unwrap().1;
        assert!(fails((1.02, 1.05, 1.10)).is_empty());
        assert_eq!(fails((1.03, 1.0, 1.0)).len(), 1);
        assert_eq!(fails((1.0, 1.06, 1.0)).len(), 1);
        assert_eq!(fails((1.0, 1.0, 1.11)).len(), 1);
    }

    #[test]
    fn a_slow_run_of_one_pair_does_not_decide_and_the_pairs_are_never_taken_apart() {
        // One pair where the machine was loaded for NEW (x2) and two even ones: the median holds.
        let mut pairs = pairs_of(BASE, (1.0, 1.0, 1.0), 20);
        pairs[1].1 = cell(20, 0.04, 0.44, 4.0);
        assert!(judge(&pairs).unwrap().1.is_empty());
        // Two loaded pairs of three: the median is the loaded one.
        pairs[2].1 = cell(20, 0.03, 0.42, 3.0);
        assert!(!judge(&pairs).unwrap().1.is_empty());
        // Fewer than 3 pairs are refused.
        assert!(judge(&pairs[..2]).is_err());
    }

    #[test]
    fn the_budget_at_60_fps_is_025_ms_or_the_baseline_plus_5_percent() {
        // Ratios are 1 but the p99 of NEW is 0.26 ms over a 0.2 ms baseline: over the budget.
        let slow = [(0.01, 0.2, 1.0); 3];
        assert_eq!(
            judge(&pairs_of(slow, (1.0, 1.3, 1.0), 60)).unwrap().1.len(),
            2
        );
        // A baseline already over: baseline + 5 %.
        let over = [(0.01, 0.30, 1.0); 3];
        assert!(
            judge(&pairs_of(over, (1.0, 1.04, 1.0), 60))
                .unwrap()
                .1
                .is_empty()
        );
        // The budget is for 60 fps only.
        assert!(
            judge(&pairs_of(over, (1.0, 1.0, 1.0), 20))
                .unwrap()
                .1
                .is_empty()
        );
    }

    #[test]
    fn the_best_pass_is_kept_whole() {
        let pass = |mean, p99| Stats {
            mean,
            p50_ms: p99 / 2.0,
            p99_ms: p99,
            max_ms: p99 * 3.0,
            wall_p99_ms: p99 * 10.0,
            wall_max_ms: p99 * 30.0,
            frames: 7,
        };
        let (a, b) = (pass(0.02, 0.1), pass(0.01, 0.4));
        // The second has the lower mean: all of its statistics come with it, p99 included.
        assert_eq!(better(Some(a), b), b);
        assert_eq!(better(Some(b), a), b);
        assert_eq!(better(None, a), a);
    }

    #[test]
    fn values_stop_at_the_next_flag() {
        let a: Vec<String> = ["--base", "x", "y", "--new", "z"].map(String::from).into();
        assert_eq!(values(&a, "--base"), ["x", "y"]);
        assert_eq!(values(&a, "--new"), ["z"]);
    }
}
