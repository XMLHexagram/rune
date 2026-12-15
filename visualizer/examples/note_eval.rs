//! The note streams of the visualizer scored against piano onsets (design 5.3 and 5.4, Phase 5d:
//! V3, the chart's notes, and L4, the live notes), on the 25 SMD dev tracks.
//!
//! ```text
//! note_eval chart --split dev --split-file F --manifest M --folds P5-FOLDS.json --charts DIR
//!                 [--set NAME=VALUE]... [--workers N] --out rows.json
//! note_eval live  --split dev --split-file F --manifest M --folds P5-FOLDS.json
//!                 [--settings RATE:FPS,...] [--set NAME=VALUE]... [--workers N] --out rows.json
//! ```
//!
//! - `chart`: the chart `DIR/<fnv1a of the audio path>.json` (an `eval` dump) is played through the
//!   built-in scene by `plan_builtin`, as `plan_eval` does; the time of each note is the step it was
//!   told in (`SongPlan::notes`, 1/60 s).
//! - `live`: the track goes through the player's own live path ([`visualizer::LiveReplay`], with no
//!   chart) at each setting (`RATE:FPS`, steady frames; default 44100 and 48000 Hz at 20, 30 and 60
//!   fps); the time of each note is the end of the frame it was told in.
//!
//! The truth is the `Start` column of the track's `onsets_csv`, merged as `eval` merges it (a
//! chord, notes within 30 ms of the one before, is one onset at its mean). A row has the notes
//! counted, and the precision, recall and F of the estimates at 50 ms (`ONSET_WINDOW`, the window
//! of `eval`'s `onset_f_harmonic`) and at 70 ms, and the median signed offset at 50 ms.
//!
//! `--set NAME=VALUE` overrides one of the seven constants of `visualizer::sweep::NAMES`; it needs a
//! build with the cargo feature `sweep-literals`. The tracks are the SMD tracks of `--folds`
//! (`chart-analyzer/P5-FOLDS.json`), which must be dev tracks of the pinned split.

#[path = "../../chart-analyzer/examples/support/guard.rs"]
#[allow(dead_code)]
mod guard;
#[path = "support/replay.rs"]
#[allow(dead_code)]
mod replay;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use visualizer::{Chances, Chart, LiveReplay, plan_builtin};

use replay::{Pattern, Setting, decode_track, frames, resample};

/// FNV-1a, 64 bits, as `eval` names its charts by (the hash of the audio path text).
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The window (seconds) of `eval`'s `onset_f_harmonic`, and the one of its beat F.
const ONSET_WINDOW: f64 = 0.05;
const WIDE_WINDOW: f64 = 0.07;

/// `events` sorted, with a note joining the cluster when it is at most `gap` after the note before
/// it; each cluster is its mean (`eval`'s `merge_close`: a rolled chord is one onset).
fn merge_close(events: &[f64], gap: f64) -> Vec<f64> {
    let mut sorted = events.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mut out = vec![];
    let (mut sum, mut n, mut prev) = (0.0, 0usize, f64::NEG_INFINITY);
    for t in sorted {
        if n > 0 && t - prev > gap {
            out.push(sum / n as f64);
            (sum, n) = (0.0, 0);
        }
        sum += t;
        n += 1;
        prev = t;
    }
    if n > 0 {
        out.push(sum / n as f64);
    }
    out
}

/// How many of `reference` are matched one to one with `estimated` within `window` (a match is two
/// events at most `window` apart): a maximum matching, which on a line is the greedy one.
fn matched(reference: &[f64], estimated: &[f64], window: f64) -> usize {
    let (mut r, mut e) = (reference.to_vec(), estimated.to_vec());
    r.sort_by(f64::total_cmp);
    e.sort_by(f64::total_cmp);
    let (mut j, mut n) = (0, 0);
    for t in r {
        while j < e.len() && e[j] < t - window {
            j += 1;
        }
        if j < e.len() && e[j] <= t + window {
            n += 1;
            j += 1;
        }
    }
    n
}

/// Precision, recall and F of `estimated` against `reference`; 0 when there is nothing to match.
fn prf(reference: &[f64], estimated: &[f64], window: f64) -> (f64, f64, f64) {
    let hits = matched(reference, estimated, window) as f64;
    let p = if estimated.is_empty() {
        0.0
    } else {
        hits / estimated.len() as f64
    };
    let r = if reference.is_empty() {
        0.0
    } else {
        hits / reference.len() as f64
    };
    (
        p,
        r,
        if p + r > 0.0 {
            2.0 * p * r / (p + r)
        } else {
            0.0
        },
    )
}

/// The median signed offset (estimated minus reference) of the nearest estimate of each reference
/// within `window`; none when there is none.
fn median_offset(reference: &[f64], estimated: &[f64], window: f64) -> Option<f64> {
    let mut e = estimated.to_vec();
    e.sort_by(f64::total_cmp);
    let mut offsets: Vec<f64> = reference
        .iter()
        .filter_map(|&r| {
            let k = e.partition_point(|&x| x < r);
            let before = k.checked_sub(1).map(|i| e[i] - r);
            let after = e.get(k).map(|x| x - r);
            let d = match (before, after) {
                (Some(b), Some(a)) => Some(if a.abs() <= b.abs() { a } else { b }),
                (b, a) => b.or(a),
            };
            d.filter(|d| d.abs() <= window)
        })
        .collect();
    offsets.sort_by(f64::total_cmp);
    let n = offsets.len();
    (n > 0).then(|| (offsets[(n - 1) / 2] + offsets[n / 2]) / 2.0)
}

/// The onsets of an SMD csv (`Start;Duration;Pitch;...`): the `Start` column, with a chord one onset.
fn onsets_of_csv(text: &str) -> Vec<f64> {
    let starts: Vec<f64> = text
        .lines()
        .skip(1)
        .filter_map(|l| l.split(';').next()?.trim().parse().ok())
        .collect();
    merge_close(&starts, 0.03)
}

/// What the estimated note times score against the truth onsets.
fn score(truth: &[f64], est: &[f64]) -> Value {
    let (p50, r50, f50) = prf(truth, est, ONSET_WINDOW);
    let (_, _, f70) = prf(truth, est, WIDE_WINDOW);
    json!({
        "n_truth": truth.len(),
        "n_est": est.len(),
        "p50": p50,
        "r50": r50,
        "f50": f50,
        "f70": f70,
        "offset50": median_offset(truth, est, ONSET_WINDOW),
    })
}

/// The SMD tracks of the folds file, in fold order, with their fold.
fn smd_tracks(folds: &Path) -> Result<Vec<(String, usize)>> {
    let doc: Value = serde_json::from_str(&fs::read_to_string(folds)?)?;
    let mut out = vec![];
    for (k, fold) in doc["folds"]
        .as_array()
        .context("no folds")?
        .iter()
        .enumerate()
    {
        for path in fold.as_array().context("a fold is a list")? {
            let path = path.as_str().context("a track is a path")?;
            if path.contains("/smd/") {
                out.push((path.to_string(), k));
            }
        }
    }
    if out.is_empty() {
        bail!("{} has no SMD track", folds.display());
    }
    Ok(out)
}

/// The `onsets_csv` of each audio path of the manifest.
fn truth_files(manifest: &Path) -> Result<BTreeMap<String, String>> {
    let list: Vec<Value> = serde_json::from_str(&fs::read_to_string(manifest)?)?;
    Ok(list
        .iter()
        .filter_map(|e| {
            Some((
                e["audio"].as_str()?.to_string(),
                e["onsets_csv"].as_str()?.to_string(),
            ))
        })
        .collect())
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn flags<'a>(args: &'a [String], name: &str) -> Vec<&'a str> {
    args.iter()
        .enumerate()
        .filter(|(_, a)| *a == name)
        .filter_map(|(i, _)| args.get(i + 1).map(String::as_str))
        .collect()
}

/// `NAME=VALUE` overrides, applied to `visualizer::sweep`. The values are returned for the file.
#[cfg(feature = "sweep-literals")]
fn apply_sets(sets: &[&str]) -> Result<BTreeMap<String, f64>> {
    let mut out = BTreeMap::new();
    for s in sets {
        let (name, value) = s
            .split_once('=')
            .with_context(|| format!("--set {s}: NAME=VALUE"))?;
        let value: f64 = value
            .parse()
            .with_context(|| format!("--set {s}: not a number"))?;
        if !visualizer::sweep::set(name, Some(value)) {
            bail!("--set {name}: not one of {:?}", visualizer::sweep::NAMES);
        }
        out.insert(name.to_string(), value);
    }
    Ok(out)
}

#[cfg(not(feature = "sweep-literals"))]
fn apply_sets(sets: &[&str]) -> Result<BTreeMap<String, f64>> {
    if !sets.is_empty() {
        bail!("--set needs a build with the cargo feature sweep-literals");
    }
    Ok(BTreeMap::new())
}

fn parse_settings(text: Option<&str>) -> Result<Vec<Setting>> {
    let Some(text) = text else {
        return Ok(replay::settings()
            .into_iter()
            .filter(|s| s.pattern == Pattern::Steady)
            .collect());
    };
    text.split(',')
        .map(|part| {
            let (rate, fps) = part
                .split_once(':')
                .with_context(|| format!("{part}: RATE:FPS"))?;
            let (rate, fps): (u32, u32) = (rate.parse()?, fps.parse()?);
            if rate == 0 || fps == 0 || fps > rate {
                bail!("{part}: RATE and FPS must be above 0 and FPS at most RATE");
            }
            Ok(Setting {
                rate,
                fps,
                pattern: Pattern::Steady,
            })
        })
        .collect()
}

/// The note times (seconds) of a chart played through the built-in scene.
fn chart_notes(chart_file: &Path) -> Result<Vec<f64>> {
    let text = fs::read_to_string(chart_file).with_context(|| chart_file.display().to_string())?;
    let analysis: chart_analyzer::Chart = serde_json::from_str(&text)
        .with_context(|| format!("{}: not a chart", chart_file.display()))?;
    let chart = Chart::from_analysis(analysis);
    let (plan, _) = plan_builtin(&chart, "Armillary", 1, Chances::every(1.0))?;
    Ok(plan.notes)
}

/// The note times (seconds) of the live path over `x` (mono, at `setting.rate`): the end of each
/// frame that told a note.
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

fn run(mode: &str, args: &[String]) -> Result<()> {
    let pinned = guard::open(
        flag(args, "--split"),
        flag(args, "--split-file").map(Path::new),
        flag(args, "--manifest").map(Path::new),
    )?;
    let sets = apply_sets(&flags(args, "--set"))?;
    let tracks = smd_tracks(Path::new(flag(args, "--folds").context("--folds FILE")?))?;
    pinned.check_rows(tracks.iter().map(|(p, _)| p.as_str()), false)?;
    let truth_of = truth_files(Path::new(flag(args, "--manifest").context("--manifest")?))?;
    let out = flag(args, "--out").context("--out FILE")?;
    let workers: usize = flag(args, "--workers").map_or(Ok(4), str::parse)?;
    let settings = match mode {
        "live" => parse_settings(flag(args, "--settings"))?,
        _ => vec![],
    };
    let charts = flag(args, "--charts").map(PathBuf::from);

    let next = AtomicUsize::new(0);
    let rows = Mutex::new(BTreeMap::<String, Value>::new());
    let failure = Mutex::new(None::<anyhow::Error>);
    std::thread::scope(|scope| {
        for _ in 0..workers.max(1) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((audio, fold)) = tracks.get(i) else {
                        return;
                    };
                    let result = (|| -> Result<Vec<(String, Value)>> {
                        let csv = truth_of
                            .get(audio)
                            .with_context(|| format!("{audio}: no onsets_csv in the manifest"))?;
                        let truth = onsets_of_csv(&fs::read_to_string(csv)?);
                        let mut got = vec![];
                        if mode == "chart" {
                            let dir = charts.as_ref().context("--charts DIR")?;
                            let file = dir.join(format!("{:016x}.json", fnv1a(audio.as_bytes())));
                            let est = chart_notes(&file)?;
                            let mut row = score(&truth, &est);
                            row["fold"] = json!(fold);
                            got.push((format!("{audio}|chart"), row));
                        } else {
                            let x = decode_track(Path::new(audio))?;
                            for setting in &settings {
                                let at_rate = resample(&x, setting.rate);
                                let est = live_notes(&at_rate, *setting);
                                let mut row = score(&truth, &est);
                                row["fold"] = json!(fold);
                                got.push((format!("{audio}|{}", setting.key()), row));
                            }
                        }
                        Ok(got)
                    })();
                    match result {
                        Ok(got) => {
                            let mut rows = rows.lock().unwrap_or_else(|e| e.into_inner());
                            rows.extend(got);
                        }
                        Err(e) => {
                            *failure.lock().unwrap_or_else(|e| e.into_inner()) =
                                Some(e.context(audio.clone()));
                            return;
                        }
                    }
                }
            });
        }
    });
    if let Some(e) = failure.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(e);
    }
    let doc = json!({
        "identity": pinned.identity(),
        "mode": mode,
        "sets": sets,
        "rows": rows.into_inner().unwrap_or_else(|e| e.into_inner()),
    });
    fs::write(out, serde_json::to_string_pretty(&doc)? + "\n")?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some(mode @ ("chart" | "live")) => run(mode, &args[1..]),
        _ => bail!("note_eval chart|live (see the head of the file)"),
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;

    #[test]
    fn settings_are_checked_and_a_zero_or_a_step_of_zero_is_refused() {
        let ok = parse_settings(Some("44100:60,48000:20")).unwrap();
        assert_eq!(
            (ok[0].rate, ok[0].fps, ok[1].rate, ok[1].fps),
            (44100, 60, 48000, 20)
        );
        for bad in ["44100:0", "0:60", "44100:44101", "44100", "x:1"] {
            assert!(parse_settings(Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_chord_is_one_onset_and_the_score_counts_them() {
        let onsets = onsets_of_csv("Start;Duration;Pitch\n1.000;1;60\n1.020;1;64\n2.000;1;60\n");
        assert_eq!(onsets.len(), 2);
        assert!((onsets[0] - 1.01).abs() < 1e-9);
        // One of the two onsets found, one estimate that is nowhere.
        let row = score(&onsets, &[1.0, 5.0]);
        assert_eq!(
            (row["n_truth"].as_u64(), row["n_est"].as_u64()),
            (Some(2), Some(2))
        );
        assert!((row["f50"].as_f64().unwrap() - 0.5).abs() < 1e-9);
        // 60 ms off: a miss at 50 ms and a hit at 70 ms.
        let late = score(&[1.0], &[1.06]);
        assert_eq!(late["f50"].as_f64(), Some(0.0));
        assert_eq!(late["f70"].as_f64(), Some(1.0));
    }

    #[test]
    fn the_matching_is_one_to_one_and_maximal() {
        // Two estimates near one reference are one match; a chain where the greedy nearest match
        // would lose one still matches both references.
        assert_eq!(matched(&[1.0], &[0.99, 1.01], 0.05), 1);
        assert_eq!(matched(&[1.00, 1.08], &[1.04, 1.12], 0.05), 2);
        assert_eq!(matched(&[1.0], &[], 0.05), 0);
        let (p, r, f) = prf(&[1.0, 2.0, 3.0], &[1.0, 2.01], 0.05);
        assert!((p - 1.0).abs() < 1e-12 && (r - 2.0 / 3.0).abs() < 1e-12);
        assert!((f - 0.8).abs() < 1e-12);
        assert_eq!(prf(&[], &[], 0.05), (0.0, 0.0, 0.0));
        let off = median_offset(&[1.0, 2.0], &[1.01, 2.03], 0.05).unwrap();
        assert!((off - 0.02).abs() < 1e-9);
        assert_eq!(median_offset(&[1.0], &[2.0], 0.05), None);
    }

    #[test]
    fn the_settings_default_to_both_rates_at_three_frame_rates() {
        let all = parse_settings(None).unwrap();
        assert_eq!(all.len(), 6);
        let one = parse_settings(Some("48000:20")).unwrap();
        assert_eq!((one[0].rate, one[0].fps), (48_000, 20));
        assert!(parse_settings(Some("44100")).is_err());
    }

    #[test]
    fn a_click_track_has_live_notes_at_each_setting_and_a_chart_with_none_has_no_notes() {
        // Notes (mids rising above their slow average) need level changes in the mid band: tone bursts.
        let rate = 44_100u32;
        let x: Vec<f32> = (0..(8 * rate) as usize)
            .map(|i| {
                let t = i as f64 / f64::from(rate);
                let on = t % 1.0 < 0.2;
                if on {
                    ((t * 1000.0 * TAU).sin() * 0.6) as f32
                } else {
                    0.0
                }
            })
            .collect();
        for fps in [20, 30, 60] {
            let s = Setting {
                rate,
                fps,
                pattern: Pattern::Steady,
            };
            let notes = live_notes(&x, s);
            assert!(!notes.is_empty(), "{fps} fps");
            assert!(notes.windows(2).all(|w| w[0] <= w[1]));
        }
    }
}
