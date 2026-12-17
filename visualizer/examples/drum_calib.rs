//! The live drum-onset fit of Wave C C2e (S11): the live tracker's kick, snare and hat onsets and
//! its hits scored against the drum onsets of Groove MIDI and of the Slakh drum stems, over a grid
//! of the constants of `visualizer::sweep`, each track decoded once.
//!
//! ```text
//! drum_calib grid --tracks T.json --grid G.json --split-file F --manifest M --aux-split A
//!                 --aux-manifest AM [--setting RATE:FPS] [--max-seconds S] [--workers N] --out O.json
//! ```
//!
//! `T.json` is `tools/wave-c/build_drum_tracks.py`'s list; the guards are as `note_calib`'s (only
//! `aux-dev`). A track goes through the player's own live path ([`visualizer::LiveReplay`], no chart)
//! at one setting (default 44100 Hz at 60 fps). The estimates are, per class, the rising edges of
//! the tracker's `raw.kick`, `raw.snare` or `raw.hat` through `LIVE_HIT_MIN` (the value of the
//! point, 0.5 by default), at the end of the frame; and the frames that made a hit (`music.hits`,
//! the union). A row has the F at 50 ms of each class with at least 5 onsets in the window and of the
//! union (`f_kick`, `f_snare`, `f_hat`, `f_union`), `f50` their mean, and the number of estimates.
//! The tracks of the domain `guitarset` have no drums: their estimates are false alarms (`n_est`).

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
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use visualizer::LiveReplay;

use calib::{apply, flag, for_each, open_guards, prf, read_tracks, times};
use replay::{Pattern, Setting, decode_track, frames, resample};

/// The least number of onsets of a class (in the window) that make its F count.
const MIN_TRUTH: usize = 5;

/// What the live path told of one track: the edges of each class and the hits.
struct Told {
    kick: Vec<f64>,
    snare: Vec<f64>,
    hat: Vec<f64>,
    hits: Vec<f64>,
}

fn live_drums(x: &[f32], setting: Setting, hit_min: f64) -> Told {
    let mut live = LiveReplay::new(setting.rate, 1);
    let dt = 1.0 / f64::from(setting.fps);
    let mut told = Told {
        kick: vec![],
        snare: vec![],
        hat: vec![],
        hits: vec![],
    };
    let mut above = [false; 3];
    for (i, r) in frames(x.len(), setting).into_iter().enumerate() {
        let end = r.end as f64 / f64::from(setting.rate);
        let f = live.frame(&x[r], dt, None, (i as f64 * dt, true));
        for (k, (value, out)) in [
            (f.raw.kick, &mut told.kick),
            (f.raw.snare, &mut told.snare),
            (f.raw.hat, &mut told.hat),
        ]
        .into_iter()
        .enumerate()
        {
            let now = value >= hit_min;
            if now && !above[k] {
                out.push(end);
            }
            above[k] = now;
        }
        for _ in 0..f.music.hits {
            told.hits.push(end);
        }
    }
    told
}

fn score(truth: &Value, told: &Told, max: f64) -> Value {
    let mut row = json!({});
    let mut fs = vec![];
    for (name, est) in [
        ("kick", &told.kick),
        ("snare", &told.snare),
        ("hat", &told.hat),
        ("union", &told.hits),
    ] {
        let reference = times(&truth[name], max);
        let est: Vec<f64> = est.iter().copied().filter(|&t| t <= max).collect();
        row[format!("n_{name}")] = json!(est.len());
        if reference.len() >= MIN_TRUTH {
            let (_, _, f) = prf(&reference, &est);
            row[format!("f_{name}")] = json!(f);
            fs.push(f);
        }
    }
    row["f50"] = json!(if fs.is_empty() {
        0.0
    } else {
        fs.iter().sum::<f64>() / fs.len() as f64
    });
    row["n_est"] = json!(told.hits.iter().filter(|&&t| t <= max).count());
    row["n_truth"] = json!(times(&truth["union"], max).len());
    row
}

fn grid(args: &[String]) -> Result<()> {
    let tracks = read_tracks(Path::new(flag(args, "--tracks").context("--tracks")?))?;
    let identity = open_guards(args, &tracks)?;
    let doc: Value = serde_json::from_str(&fs::read_to_string(
        flag(args, "--grid").context("--grid")?,
    )?)?;
    let points = doc["points"].as_array().context("grid: points")?;
    let workers: usize = flag(args, "--workers").map_or(Ok(4), str::parse)?;
    let max_seconds: f64 = flag(args, "--max-seconds").map_or(Ok(90.0), str::parse)?;
    let setting = {
        let text = flag(args, "--setting").unwrap_or("44100:60");
        let (rate, fps) = text.split_once(':').context("--setting RATE:FPS")?;
        Setting {
            rate: rate.parse()?,
            fps: fps.parse()?,
            pattern: Pattern::Steady,
        }
    };
    let out = flag(args, "--out").context("--out FILE")?;
    let audio: Vec<Vec<f32>> = for_each(tracks.len(), workers, |i| {
        let x = decode_track(&tracks[i].audio)?;
        let keep = (max_seconds * f64::from(replay::DECODED_RATE)) as usize;
        Ok(resample(&x[..x.len().min(keep)], setting.rate))
    })?;
    let mut results = vec![];
    for point in points {
        let label = point["label"].as_str().context("point: label")?;
        let empty = serde_json::Map::new();
        let sets = point["sets"].as_object().unwrap_or(&empty);
        apply(sets)?;
        let hit_min = sets
            .get("LIVE_HIT_MIN")
            .and_then(Value::as_f64)
            .unwrap_or(0.5);
        let rows = for_each(tracks.len(), workers, |i| {
            let told = live_drums(&audio[i], setting, hit_min);
            let mut row = score(&tracks[i].truth, &told, max_seconds);
            row["key"] = json!(tracks[i].key);
            row["domain"] = json!(tracks[i].domain);
            row["group"] = json!(tracks[i].group);
            row["fold"] = json!(tracks[i].fold);
            Ok(row)
        })?;
        eprintln!("{label}");
        results.push(json!({"label": label, "sets": sets, "rows": rows}));
    }
    apply(&serde_json::Map::new())?;
    fs::write(
        out,
        serde_json::to_string(&json!({
            "mode": "drums",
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
    match args.first().map(String::as_str) {
        Some("grid") => grid(&args[1..]),
        _ => bail!("drum_calib grid (see the head of the file)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_needs_five_onsets_to_count_and_the_union_is_scored_on_hits() {
        let truth = json!({
            "kick": [1.0, 2.0, 3.0, 4.0, 5.0],
            "snare": [1.0, 2.0],
            "hat": [],
            "union": [1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
        });
        let told = Told {
            kick: vec![1.0, 2.0, 3.0, 4.0, 5.0, 9.0],
            snare: vec![1.0],
            hat: vec![],
            hits: vec![1.0, 2.0, 3.0],
        };
        let row = score(&truth, &told, 90.0);
        assert!(row.get("f_snare").is_none() && row.get("f_hat").is_none());
        assert!((row["f_kick"].as_f64().unwrap() - 10.0 / 11.0).abs() < 1e-9);
        assert!((row["f_union"].as_f64().unwrap() - 2.0 / 3.0).abs() < 1e-9);
        assert_eq!(row["n_est"], 3);
    }

    #[test]
    fn a_click_track_has_kick_edges_at_each_setting() {
        let rate = 44_100u32;
        let x: Vec<f32> = (0..(6 * rate) as usize)
            .map(|i| {
                let t = i as f64 / f64::from(rate);
                if t % 0.5 < 0.01 { 0.8 } else { 0.0 }
            })
            .collect();
        let s = Setting {
            rate,
            fps: 60,
            pattern: Pattern::Steady,
        };
        let told = live_drums(&x, s, 0.5);
        assert!(!told.kick.is_empty() || !told.snare.is_empty() || !told.hat.is_empty());
    }
}
