//! The cost of the player's live path (design §6.2, Phase 5a): dev tracks pushed through the beat
//! tracker and the scene's audio analysis ([`visualizer::LiveReplay`], the production path), at
//! both sample rates, three frame rates and a backlog and an empty-frame pattern.
//!
//! ```text
//! rhythm_bench run     --split dev --split-file F --manifest M --tracks LIST [--count 10]
//!                      [--reps 3] --out bench.json
//! rhythm_bench verdict --split dev --split-file F --manifest M --base A1.json .. A5.json --new B1.json .. B5.json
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
//! statistic inside each pair, and the median over the 5 pairs of that ratio.
//!
//! `verdict` refuses (an error, exit 1) anything but a complete experiment: exactly 5 pairs
//! (`ROUNDS`), every run in a different file and with numbers of its own (a copy is refused), every
//! run with `reps` 3, holding all 8 settings of `settings()` and no other (each with the frame rate
//! of the preset, positive statistics and the same frame count in every run), one list of 10
//! distinct non-empty dev tracks of the pinned split, and in every run of both trees the complete
//! pinned identity (the split and manifest hashes and the dev count of `--split-file` and
//! `--manifest`, which `verdict` opens as `run` does).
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

/// One run file: its tracks, its pinned identity and its settings.
struct RunDoc {
    tracks: Vec<String>,
    identity: Value,
    reps: Option<u64>,
    settings: Settings,
}

fn load(path: &str) -> Result<RunDoc> {
    let doc: Value =
        serde_json::from_str(&fs::read_to_string(path).with_context(|| path.to_string())?)?;
    Ok(RunDoc {
        tracks: doc["tracks"]
            .as_array()
            .with_context(|| format!("{path}: no tracks"))?
            .iter()
            .map(|t| t.as_str().unwrap_or("").to_string())
            .collect(),
        identity: doc["identity"].clone(),
        reps: doc["reps"].as_u64(),
        settings: doc["settings"]
            .as_object()
            .with_context(|| format!("{path}: no settings"))?
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    })
}

/// The pairs of rounds a verdict needs (design §6.2): exactly this many.
const ROUNDS: usize = 5;
/// The tracks of every run.
const TRACKS: usize = 10;
/// The repetitions of every run (`run --reps`): the best pass of these is kept whole.
const REPS: u64 = 3;

/// Whether the runs are one complete experiment: exactly `ROUNDS` pairs, each run its own file
/// with its own content, `REPS` repetitions, all the settings of `expected` (none missing, none
/// extra, none empty) with the canonical frame rate and the same frame count in every run, the
/// same `TRACKS` distinct non-empty dev tracks of the pinned split, and the complete pinned
/// identity (what `pinned` writes) in every run of both trees. An empty or short set of settings
/// is a failure, never "nothing to compare".
fn check_runs(
    files: &[(String, String)],
    docs: &[(RunDoc, RunDoc)],
    expected: &[Setting],
    pinned: &guard::Pinned,
) -> Result<()> {
    if docs.len() != ROUNDS {
        bail!(
            "exactly {ROUNDS} paired rounds are needed, {} given",
            docs.len()
        );
    }
    let mut seen = std::collections::BTreeSet::new();
    for f in files.iter().flat_map(|(b, n)| [b, n]) {
        let canonical = fs::canonicalize(f).unwrap_or_else(|_| PathBuf::from(f));
        if !seen.insert(canonical) {
            bail!("{f} is given twice: every round is a different run");
        }
    }
    let identity = pinned.identity();
    let mut keys: Vec<String> = expected.iter().map(|s| s.key()).collect();
    keys.sort_unstable();
    let (first, _) = &docs[0];
    let mut contents = std::collections::BTreeSet::new();
    let mut frames: BTreeMap<String, u64> = BTreeMap::new();
    for (i, (b, n)) in docs.iter().enumerate() {
        for (side, d) in [("BASE", b), ("NEW", n)] {
            let at = format!("round {} {side}", i + 1);
            let got: Vec<&str> = d.settings.keys().map(String::as_str).collect();
            if got != keys {
                bail!(
                    "{at} has the settings {got:?}, not exactly the {} fixed ones {keys:?}",
                    keys.len()
                );
            }
            if d.identity != identity {
                bail!(
                    "{at} has the identity {}, not the pinned one {identity} (it must name the split, the manifest and the dev count of `--split-file` and `--manifest`)",
                    d.identity
                );
            }
            if d.reps != Some(REPS) {
                bail!("{at} has reps {:?}, not {REPS}", d.reps);
            }
            if d.tracks.len() != TRACKS {
                bail!("{at} has {} tracks, not {TRACKS}", d.tracks.len());
            }
            if d.tracks.iter().any(|t| t.is_empty()) {
                bail!("{at} has an empty track path");
            }
            pinned
                .check_rows(d.tracks.iter().map(String::as_str), false)
                .with_context(|| at.clone())?;
            if d.tracks != first.tracks {
                bail!("{at} ran other tracks than round 1 BASE");
            }
            for setting in expected {
                let key = setting.key();
                let cell = &d.settings[&key];
                if cell["fps"].as_f64() != Some(f64::from(setting.fps)) {
                    bail!(
                        "{at} {key}: fps {}, not the {} of the preset",
                        cell["fps"],
                        setting.fps
                    );
                }
                for field in ["mean", "p50_ms", "p99_ms", "max_ms"] {
                    if !cell[field]
                        .as_f64()
                        .is_some_and(|v| v.is_finite() && v > 0.0)
                    {
                        bail!(
                            "{at} {key}: {field} is {}, not a positive number",
                            cell[field]
                        );
                    }
                }
                let Some(n_frames) = cell["frames"].as_u64().filter(|&n| n > 0) else {
                    bail!("{at} {key}: no frame count");
                };
                if *frames.entry(key.clone()).or_insert(n_frames) != n_frames {
                    bail!("{at} {key}: {n_frames} frames, another run had another count");
                }
            }
            if !contents.insert(format!("{:?}{:?}", d.tracks, d.settings)) {
                bail!("{at} has the very same numbers as another run: a copy, not a run");
            }
        }
    }
    Ok(())
}

/// One run's settings.
type Settings = BTreeMap<String, Value>;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// The failures of NEW against BASE over the pairs of runs (empty: it passes), and a table.
fn judge(pairs: &[(Settings, Settings)]) -> Result<(String, Vec<String>)> {
    if pairs.len() < ROUNDS {
        bail!(
            "at least {ROUNDS} pairs of runs are needed, {} given",
            pairs.len()
        );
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
    let docs: Vec<(RunDoc, RunDoc)> = base
        .iter()
        .zip(&new)
        .map(|(b, n)| Ok((load(b)?, load(n)?)))
        .collect::<Result<_>>()?;
    let files: Vec<(String, String)> = base
        .iter()
        .zip(&new)
        .map(|(b, n)| ((*b).to_string(), (*n).to_string()))
        .collect();
    let pinned = guard::open(
        flag(args, "--split"),
        flag(args, "--split-file").map(Path::new),
        flag(args, "--manifest").map(Path::new),
    )?;
    check_runs(&files, &docs, &settings(), &pinned)?;
    let pairs: Vec<(Settings, Settings)> = docs
        .into_iter()
        .map(|(b, n)| (b.settings, n.settings))
        .collect();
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

    /// Five pairs where each NEW run is the BASE run of the pair scaled by the same factors.
    fn pairs_of(base: [(f64, f64, f64); 5], scale: (f64, f64, f64), fps: u32) -> Vec<(Run, Run)> {
        base.iter()
            .map(|&(m, p, x)| {
                (
                    cell(fps, m, p, x),
                    cell(fps, m * scale.0, p * scale.1, x * scale.2),
                )
            })
            .collect()
    }

    const BASE: [(f64, f64, f64); 5] = [
        (0.01, 0.2, 1.0),
        (0.02, 0.22, 2.0),
        (0.015, 0.21, 1.5),
        (0.012, 0.2, 1.2),
        (0.018, 0.23, 1.8),
    ];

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
        // Two pairs where the machine was loaded for NEW (x2) and three even ones: the median holds.
        let mut pairs = pairs_of(BASE, (1.0, 1.0, 1.0), 20);
        pairs[1].1 = cell(20, 0.04, 0.44, 4.0);
        pairs[3].1 = cell(20, 0.024, 0.4, 2.4);
        assert!(judge(&pairs).unwrap().1.is_empty());
        // Three loaded pairs of five: the median is a loaded one.
        pairs[2].1 = cell(20, 0.03, 0.42, 3.0);
        assert!(!judge(&pairs).unwrap().1.is_empty());
        // Fewer than 5 pairs are refused.
        assert!(judge(&pairs[..4]).is_err());
    }

    #[test]
    fn the_budget_at_60_fps_is_025_ms_or_the_baseline_plus_5_percent() {
        // Ratios are 1 but the p99 of NEW is 0.26 ms over a 0.2 ms baseline: over the budget.
        let slow = [(0.01, 0.2, 1.0); 5];
        assert_eq!(
            judge(&pairs_of(slow, (1.0, 1.3, 1.0), 60)).unwrap().1.len(),
            2
        );
        // A baseline already over: baseline + 5 %.
        let over = [(0.01, 0.30, 1.0); 5];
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

    /// The dev tracks the tests pin: `/d/t0.wav` .. `/d/t9.wav`.
    fn pinned() -> guard::Pinned {
        let names: Vec<String> = (0..10).map(|i| format!("/d/t{i}.wav")).collect();
        guard::Pinned::of_dev_tracks(&names.iter().map(String::as_str).collect::<Vec<_>>())
    }

    /// A run of `seed`: every setting with its preset fps and numbers that depend on the seed.
    fn doc(seed: usize) -> RunDoc {
        RunDoc {
            tracks: (0..10).map(|i| format!("/d/t{i}.wav")).collect(),
            identity: pinned().identity(),
            reps: Some(REPS),
            settings: settings()
                .iter()
                .map(|s| {
                    let x = 1.0 + seed as f64 / 1000.0;
                    (
                        s.key(),
                        json!({"fps": s.fps, "mean": 0.01 * x, "p50_ms": 0.1 * x, "p99_ms": 0.2 * x,
                               "max_ms": 0.3 * x, "frames": 1000 + u64::from(s.fps)}),
                    )
                })
                .collect(),
        }
    }

    fn rounds() -> Vec<(RunDoc, RunDoc)> {
        (0..5).map(|i| (doc(2 * i), doc(2 * i + 1))).collect()
    }

    fn files(n: usize) -> Vec<(String, String)> {
        (0..n)
            .map(|i| (format!("/nope/a{i}.json"), format!("/nope/b{i}.json")))
            .collect()
    }

    fn refused(r: &[(RunDoc, RunDoc)]) -> String {
        format!(
            "{:#}",
            check_runs(&files(5), r, &settings(), &pinned()).unwrap_err()
        )
    }

    #[test]
    fn a_verdict_needs_five_distinct_rounds_all_eight_settings_one_track_list_and_one_identity() {
        assert_eq!(settings().len(), 8);
        assert!(check_runs(&files(5), &rounds(), &settings(), &pinned()).is_ok());
        // Fewer or more rounds.
        let mut r = rounds();
        r.pop();
        assert!(check_runs(&files(4), &r, &settings(), &pinned()).is_err());
        let mut r = rounds();
        r.push((doc(20), doc(21)));
        assert!(check_runs(&files(6), &r, &settings(), &pinned()).is_err());
        // The same file given twice (one round counted twice).
        let mut dup = files(5);
        dup[3].1 = dup[1].1.clone();
        assert!(check_runs(&dup, &rounds(), &settings(), &pinned()).is_err());
        // An empty, a short and an extra set of settings.
        let keys: Vec<String> = settings().iter().map(|s| s.key()).collect();
        for kept in [0, 7] {
            let mut r = rounds();
            r[2].1.settings.retain(|k, _| keys[..kept].contains(k));
            assert!(refused(&r).contains("settings"), "{kept}");
        }
        let mut r = rounds();
        r[0].0
            .settings
            .insert("96000hz_60fps_steady".into(), json!({"fps": 60}));
        assert!(refused(&r).contains("settings"));
        // Another number of tracks, other tracks, an empty track.
        let mut r = rounds();
        r[4].0.tracks.pop();
        assert!(refused(&r).contains("tracks"));
        let mut r = rounds();
        r[1].1.tracks[3] = "/d/other.wav".into();
        assert!(refused(&r).contains("not in the pinned split"));
        let mut r = rounds();
        r[1].1.tracks[3] = String::new();
        assert!(refused(&r).contains("empty track"));
    }

    #[test]
    fn the_identity_must_be_the_complete_pinned_one() {
        let pin = pinned().identity();
        for forged in [
            Value::Null,
            json!({}),
            json!({"split": "dev", "split_sha256": "x"}),
            {
                let mut v = pin.clone();
                v["manifest_sha256"] = json!("0".repeat(64));
                v
            },
            {
                let mut v = pin.clone();
                v["dev_tracks"] = json!(11);
                v
            },
            {
                let mut v = pin.clone();
                v["split"] = json!("test");
                v
            },
            {
                let mut v = pin.clone();
                v["extra"] = json!(1);
                v
            },
        ] {
            let mut r = rounds();
            r[0].0.identity = forged.clone();
            assert!(refused(&r).contains("identity"), "{forged}");
        }
        // A run of another round than the first with another identity: refused too.
        let mut r = rounds();
        r[3].1.identity = json!({"split": "dev", "split_sha256": "x"});
        assert!(refused(&r).contains("identity"));
    }

    #[test]
    fn tracks_must_be_distinct_dev_tracks_of_the_split() {
        // A track twice.
        let mut r = rounds();
        for (b, n) in &mut r {
            b.tracks[9] = b.tracks[8].clone();
            n.tracks[9] = n.tracks[8].clone();
        }
        assert!(refused(&r).contains("two rows"), "{}", refused(&r));
        // A track that is not dev in the split.
        let names = [
            "/d/t0.wav",
            "/d/t1.wav",
            "/d/t2.wav",
            "/d/t3.wav",
            "/d/t4.wav",
        ];
        let small = guard::Pinned::of_dev_tracks(&names);
        let mut r = rounds();
        for (b, n) in &mut r {
            b.identity = small.identity();
            n.identity = small.identity();
        }
        let err = check_runs(&files(5), &r, &settings(), &small).unwrap_err();
        assert!(format!("{err:#}").contains("not in the pinned split"));
    }

    #[test]
    fn reps_must_be_three() {
        for reps in [None, Some(0), Some(1), Some(5)] {
            let mut r = rounds();
            r[2].0.reps = reps;
            assert!(refused(&r).contains("reps"), "{reps:?}");
        }
    }

    #[test]
    fn a_forged_fps_or_a_missing_statistic_is_refused() {
        // The 60 fps budget is for the cells that are 60 fps: a 20 fps cell that says 60 is forged.
        let mut r = rounds();
        r[1].1.settings.get_mut("44100hz_20fps_steady").unwrap()["fps"] = json!(60);
        assert!(refused(&r).contains("preset"));
        let mut r = rounds();
        r[0].0.settings.get_mut("44100hz_60fps_steady").unwrap()["fps"] = json!("60");
        assert!(refused(&r).contains("preset"));
        let mut r = rounds();
        r[0].0.settings.get_mut("48000hz_30fps_steady").unwrap()["fps"] = json!(30.5);
        assert!(refused(&r).contains("preset"));
        // A statistic that is missing, zero or not finite, and a frame count that moves.
        for (field, value) in [
            ("p99_ms", Value::Null),
            ("mean", json!(0.0)),
            ("max_ms", json!(-1.0)),
        ] {
            let mut r = rounds();
            r[3].0.settings.get_mut("44100hz_30fps_steady").unwrap()[field] = value;
            assert!(refused(&r).contains(field), "{field}");
        }
        let mut r = rounds();
        r[3].1.settings.get_mut("44100hz_30fps_steady").unwrap()["frames"] = json!(5);
        assert!(refused(&r).contains("frames"));
    }

    #[test]
    fn a_batch_of_copies_is_refused() {
        // Every round the very same run, as if one run had been copied ten times.
        let r: Vec<(RunDoc, RunDoc)> = (0..5).map(|_| (doc(1), doc(1))).collect();
        assert!(refused(&r).contains("very same numbers"));
        // One copy among real runs.
        let mut r = rounds();
        r[4].1 = doc(0);
        assert!(refused(&r).contains("very same numbers"));
    }
}
