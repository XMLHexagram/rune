//! The melody-note fit of Wave C C2d (S12): the note streams of the visualizer scored against the
//! melody onsets of three domains (GuitarSet solos, the Slakh melody stems, SMD piano), over a grid
//! of the constants of `visualizer::sweep` (the note and level ones), with every track decoded or analysed once.
//!
//! ```text
//! note_calib analyze --tracks T.json --charts DIR --split-file F --manifest M --aux-split A --aux-manifest AM
//!                    [--workers N]
//! note_calib grid chart|live --tracks T.json --grid G.json --split-file F --manifest M --aux-split A
//!                    --aux-manifest AM [--charts DIR] [--setting RATE:FPS] [--max-seconds S]
//!                    [--workers N] --out O.json
//! ```
//!
//! `T.json` lists the tracks (`tools/wave-c/build_melody_tracks.py`): `corpus` (`smd` or `aux`),
//! `key` (the audio path of an SMD track, the aux key of an aux one), `audio` (the path to read),
//! `domain`, `group`, `fold` and `truth` (the melody onsets, seconds). Every SMD track must be a
//! track of the pinned `dev` split (`guard::open`) and every aux track one of `aux-dev`
//! (`guard::open_aux`): nothing of `test` or `aux-holdout` is opened, and this build refuses both.
//! `G.json` is `{"points": [{"label": L, "sets": {NAME: VALUE}}]}`; each point is run on every track
//! (the points one after the other, because the constants are process-wide, the tracks over the
//! workers). The result has, per point, the row of every track: `n_truth`, `n_est`, `p50`, `r50` and
//! `f50` over the first `--max-seconds` seconds. A build with the cargo feature `sweep-literals`
//! is needed for any `sets`.

#[path = "support/calib.rs"]
#[allow(dead_code)]
mod calib;
#[path = "../../chart-analyzer/examples/support/guard.rs"]
#[allow(dead_code)]
mod guard;
#[path = "support/replay.rs"]
#[allow(dead_code)]
mod replay;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use visualizer::{Chances, Chart, LiveReplay, plan_builtin};

use calib::{Track, apply, flag, fnv1a, for_each, open_guards, prf, read_tracks, times};
use replay::{Pattern, Setting, decode_track, frames, resample};

fn score(truth: &[f64], est: &[f64]) -> Value {
    let (p, r, f) = prf(truth, est);
    json!({"n_truth": truth.len(), "n_est": est.len(), "p50": p, "r50": r, "f50": f})
}

fn chart_file(dir: &Path, t: &Track) -> PathBuf {
    dir.join(format!("{:016x}.json", fnv1a(t.key.as_bytes())))
}

fn analyze(args: &[String]) -> Result<()> {
    let tracks = read_tracks(Path::new(flag(args, "--tracks").context("--tracks")?))?;
    open_guards(args, &tracks)?;
    let dir = PathBuf::from(flag(args, "--charts").context("--charts DIR")?);
    fs::create_dir_all(&dir)?;
    let workers: usize = flag(args, "--workers").map_or(Ok(4), str::parse)?;
    let done = for_each(tracks.len(), workers, |i| {
        let t = &tracks[i];
        let file = chart_file(&dir, t);
        if file.exists() {
            return Ok(0usize);
        }
        let fsio = fsio::FsIo::new();
        let chart = chart_analyzer::analyze_file(&fsio, &t.audio, &AtomicBool::new(false))
            .with_context(|| t.key.clone())?;
        let tmp = file.with_extension("tmp");
        fs::write(&tmp, serde_json::to_string(&chart)?)?;
        fs::rename(&tmp, &file)?;
        Ok(1)
    })?;
    eprintln!(
        "analysed {} of {} tracks",
        done.iter().sum::<usize>(),
        tracks.len()
    );
    Ok(())
}

fn chart_notes(chart: &Chart) -> Result<Vec<f64>> {
    let (plan, _) = plan_builtin(chart, "Armillary", 1, Chances::every(1.0))?;
    Ok(plan.notes)
}

fn live_notes(x: &[f32], setting: Setting) -> Vec<f64> {
    let mut live = LiveReplay::new(setting.rate, 1);
    let dt = 1.0 / f64::from(setting.fps);
    let mut out = vec![];
    for (i, r) in frames(x.len(), setting).into_iter().enumerate() {
        let end = r.end;
        let f = live.frame(&x[r], dt, None, (i as f64 * dt, true));
        for _ in 0..f.music.notes {
            out.push(end as f64 / f64::from(setting.rate));
        }
    }
    out
}

fn grid(mode: &str, args: &[String]) -> Result<()> {
    let tracks = read_tracks(Path::new(flag(args, "--tracks").context("--tracks")?))?;
    let identity = open_guards(args, &tracks)?;
    let doc: Value = serde_json::from_str(&fs::read_to_string(
        flag(args, "--grid").context("--grid")?,
    )?)?;
    let points = doc["points"].as_array().context("grid: points")?;
    let workers: usize = flag(args, "--workers").map_or(Ok(4), str::parse)?;
    let max_seconds: f64 = flag(args, "--max-seconds").map_or(Ok(90.0), str::parse)?;
    let setting = {
        let text = flag(args, "--setting").unwrap_or("44100:30");
        let (rate, fps) = text.split_once(':').context("--setting RATE:FPS")?;
        Setting {
            rate: rate.parse()?,
            fps: fps.parse()?,
            pattern: Pattern::Steady,
        }
    };
    let out = flag(args, "--out").context("--out FILE")?;
    // Everything a point needs is read once.
    let charts: Vec<Option<Chart>> = if mode == "chart" {
        let dir = PathBuf::from(flag(args, "--charts").context("--charts DIR")?);
        for_each(tracks.len(), workers, |i| {
            let file = chart_file(&dir, &tracks[i]);
            let text = fs::read_to_string(&file).with_context(|| file.display().to_string())?;
            let analysis: chart_analyzer::Chart = serde_json::from_str(&text)?;
            Ok(Some(Chart::from_analysis(analysis)))
        })?
    } else {
        vec![]
    };
    let audio: Vec<Vec<f32>> = if mode == "live" {
        for_each(tracks.len(), workers, |i| {
            let x = decode_track(&tracks[i].audio)?;
            let keep = (max_seconds * f64::from(replay::DECODED_RATE)) as usize;
            Ok(resample(&x[..x.len().min(keep)], setting.rate))
        })?
    } else {
        vec![]
    };
    let truths: Vec<Vec<f64>> = tracks
        .iter()
        .map(|t| times(&t.truth, max_seconds))
        .collect();

    let mut results = vec![];
    for point in points {
        let label = point["label"].as_str().context("point: label")?;
        let empty = serde_json::Map::new();
        let sets = point["sets"].as_object().unwrap_or(&empty);
        apply(sets)?;
        let rows = for_each(tracks.len(), workers, |i| {
            let est: Vec<f64> = if mode == "chart" {
                let chart = charts[i].as_ref().context("chart")?;
                chart_notes(chart)?
            } else {
                live_notes(&audio[i], setting)
            };
            let est: Vec<f64> = est.into_iter().filter(|&x| x <= max_seconds).collect();
            let mut row = score(&truths[i], &est);
            row["key"] = json!(tracks[i].key);
            row["domain"] = json!(tracks[i].domain);
            row["group"] = json!(tracks[i].group);
            row["fold"] = json!(tracks[i].fold);
            Ok(row)
        })?;
        eprintln!("{label}");
        results.push(json!({"label": label, "sets": sets, "rows": rows}));
    }
    #[cfg(feature = "sweep-literals")]
    apply(&serde_json::Map::new())?;
    fs::write(
        out,
        serde_json::to_string(&json!({
            "mode": mode,
            "setting": setting.key(),
            "max_seconds": max_seconds,
            "identity": identity,
            "points": results,
        }))? + "\n",
    )?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match (
        args.first().map(String::as_str),
        args.get(1).map(String::as_str),
    ) {
        (Some("analyze"), _) => analyze(&args[1..]),
        (Some("grid"), Some(mode @ ("chart" | "live"))) => grid(mode, &args[2..]),
        _ => bail!("note_calib analyze|grid chart|grid live (see the head of the file)"),
    }
}
