//! How expressive the visualizer is over a set of songs, measured offline:
//! `plan_eval [OPTIONS] CHART.json...`
//!
//! Each chart is a JSON file the analyzer wrote (`chart-analyzer/examples/analyze.rs`). The
//! example builds the visualizer's chart from it, plays the whole song through a built-in scene
//! with `plan_song` (the same step the scene on screen takes, with the lab's series on) and
//! reports, per track:
//!
//! - hits, cuts and strong moments per minute;
//! - with a truth file, the share of hits, cuts and moments that land within 70 ms of a true beat
//!   or onset, and within 2 s of a true section start;
//! - the Pearson correlation of the `intensity` and `drive` series with the chart's loudness;
//! - the transitions between levels (A, B, C) per minute, the shortest time spent in one level and
//!   the cuts within 1 s of a change;
//! - flashes per second against the limit of WCAG 2.3.1, as a **lower bound** (see
//!   [`flash_events`]: the plan has no picture, so a check of the limit needs the luminance of
//!   rendered frames, by the Harding/PEAT method, which this tool does not do); and the most hits
//!   in any second;
//! - the events Pixel City reads from `Chart::events_in` over the song.
//!
//! `flow` and `band_*` are not measured: `plan_song` feeds `Levels::default()`, so they are NaN
//! in every series. Hit times are the song time of the step each hit was heard in (1/60 s).
//!
//! Three ways to run it:
//!
//! - `plan_eval [OPTIONS] CHART.json...`: charts given by path, in the cell of `--cells` or of
//!   their folder.
//! - `plan_eval --tracks tracks.jsonl --charts DIR [--manifest FILE] --out DIR`: the tracks of an
//!   `eval` run (its cell, split and drum tag are read from the row; the chart is
//!   `DIR/<fnv1a of the audio path>.json`; truth comes from the manifest's `beats` and
//!   `onsets_csv` files, and from `STEM.truth.json` beside a prototype-corpus song). `--out`
//!   writes `plan.jsonl`, `plan.md` and `series/<key>.bin` (the `tempo`, `beat_tempo`, `locked`, `level`,
//!   `hit`, `intensity` and `drive` series).
//! - `plan_eval compare BASE_DIR NEW_DIR`: two such runs, track by track and cell by cell.
//!   `plan_eval tolerances RUN_DIR`: the tolerance table of a run.
//!
//! Options:
//!
//! - `--seed N`: the seed the plans are made with (default 1). The app seeds each song by a hash
//!   of its path; one seed for all makes a run the same each time. `--seeds K` makes `K` plans
//!   (seeds `N` to `N + K - 1`) per track: the row is the first, and `seeds` in it has the
//!   numbers that depend on chance, for each seed.
//! - `--scene NAME`: the built-in scene to plan in (default `Armillary`, which lists every
//!   effect, so it is the one that flashes most).
//! - `--effects default|more|always`: the chance a moment plays an effect: the user's default
//!   (40 % strong, 15 % medium), the "more" setting, or every moment. The gate number is
//!   `always`.
//! - `--auto`: count each dissolve Auto Mode would make (the song's own plan of scene switches
//!   with the built-in scenes) as one event that can flash, with the director's own: so
//!   `flash_lower_bound.strict_max_per_s` is the number the Auto Mode gate (A14) reads.
//! - `--workers N`: tracks evaluated at once (a worker per track, one thread each).
//! - `--cells FILE`: lines `NAME CELL`; `NAME` is a file stem, or a stem prefix ending in `*`
//!   (the longest match wins). A chart without a line is in the cell of its folder's name.
//! - `--truth-dir DIR`: `DIR/STEM.json` holds `{"beats": [s...], "downbeats": [s...], "onsets":
//!   [s...], "sections": [s...]}`, each list optional.
//! - `--split dev|test`, `--summary-only`: only that split; only the table of means per cell.
//! - `--jsonl PATH`: one JSON object per track. `--md PATH`: the summary (default: standard
//!   output).

#[path = "../../chart-analyzer/examples/support/guard.rs"]
#[allow(dead_code)]
mod guard;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use visualizer::{
    Chances, Chart, ChartEvent, ChartEventKind, EffectLevel, LAB_RATE, LabColumns, PlanSeries,
    SongPlan, Strength, plan_builtin,
};

/// WCAG 2.3.1 (level A): no more than this many flashes in any one second.
const FLASH_LIMIT: usize = 3;
/// A hit, cut or moment is on a true beat or onset when it is this close (seconds), as in
/// `mir_eval`'s beat F-measure.
const BEAT_TOLERANCE: f64 = 0.07;
/// A cut or moment is on a true section start when it is this close (seconds), as the boundary
/// scores of the section evaluation.
const SECTION_TOLERANCE: f64 = 2.0;
/// A cut is "at a level change" when it is this close to one (seconds).
const LEVEL_CUT_WINDOW: f64 = 1.0;
/// Two flash events this close (seconds) are one in the worst case: a dressed cut and its moment.
const SAME_EVENT: f64 = 0.1;
/// The effects that may flash: every strong effect (`moments::STRONG`) and the lens flare. A
/// fade, a dissolve and a light leak change the picture slowly, so they are left out.
const FLASH_EFFECTS: [&str; 5] = ["flash", "glitch", "mosaic", "cutin", "flare"];

/// Times of events in a song that the plan is judged against, in seconds. A list that is not
/// there is not scored.
#[derive(Debug, Default, Clone)]
struct Truth {
    beats: Option<Vec<f64>>,
    downbeats: Option<Vec<f64>>,
    onsets: Option<Vec<f64>>,
    sections: Option<Vec<f64>>,
}

impl Truth {
    fn parse(text: &str) -> Result<Self> {
        let value: Value = serde_json::from_str(text)?;
        let list = |key: &str| -> Option<Vec<f64>> {
            let mut times: Vec<f64> = value
                .get(key)?
                .as_array()?
                .iter()
                .filter_map(Value::as_f64)
                .collect();
            times.sort_by(f64::total_cmp);
            Some(times)
        };
        Ok(Self {
            beats: list("beats"),
            downbeats: list("downbeats"),
            onsets: list("onsets"),
            sections: list("sections"),
        })
    }

    /// A Beat This! `.beats` file: `time beat-number` per line (`#` lines skipped); number 1 is a
    /// downbeat.
    fn from_beats(text: &str) -> Self {
        let (mut beats, mut downbeats) = (Vec::new(), Vec::new());
        for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
            let mut fields = line.split_whitespace();
            let Some(t) = fields.next().and_then(|t| t.parse::<f64>().ok()) else {
                continue;
            };
            beats.push(t);
            if fields.next().and_then(|n| n.parse::<f64>().ok()) == Some(1.0) {
                downbeats.push(t);
            }
        }
        Self {
            beats: Some(beats),
            downbeats: Some(downbeats),
            ..Self::default()
        }
    }

    /// The `Start` column of an SMD csv (`Start;Duration;Pitch;...`), merged as `eval` merges
    /// them (`merge_close`, 30 ms): single linkage, a note joins the cluster when it is at most
    /// 30 ms after the note before it, and each cluster is its mean, so a rolled chord is one
    /// onset whichever note came first.
    fn from_onsets_csv(text: &str) -> Self {
        let mut starts: Vec<f64> = text
            .lines()
            .skip(1)
            .filter_map(|l| l.split(';').next()?.trim().parse().ok())
            .collect();
        starts.sort_by(f64::total_cmp);
        let mut onsets: Vec<f64> = Vec::new();
        let (mut sum, mut n, mut prev) = (0.0, 0usize, f64::NEG_INFINITY);
        for t in starts {
            if n > 0 && t - prev > 0.03 {
                onsets.push(sum / n as f64);
                (sum, n) = (0.0, 0);
            }
            sum += t;
            n += 1;
            prev = t;
        }
        if n > 0 {
            onsets.push(sum / n as f64);
        }
        Self {
            onsets: Some(onsets),
            ..Self::default()
        }
    }

    /// A prototype `*.truth.json`: `beats: [{t, pos}]` (pos 0 is a downbeat; none for rubato) and
    /// `sections: [{start, ...}]`.
    fn from_corpus(text: &str) -> Result<Self> {
        let value: Value = serde_json::from_str(text)?;
        let list = |key: &str, field: &str| -> Vec<f64> {
            let mut v: Vec<f64> = value[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| e[field].as_f64())
                .collect();
            v.sort_by(f64::total_cmp);
            v
        };
        let beats = list("beats", "t");
        let downbeats: Vec<f64> = value["beats"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["pos"].as_i64() == Some(0))
            .filter_map(|b| b["t"].as_f64())
            .collect();
        let sections = list("sections", "start");
        Ok(Self {
            beats: (!beats.is_empty()).then_some(beats),
            downbeats: (!downbeats.is_empty()).then_some(downbeats),
            onsets: None,
            sections: (!sections.is_empty()).then_some(sections),
        })
    }
}

/// What one run does with every track.
#[derive(Debug, Clone)]
struct Setup {
    scene: String,
    seed: u32,
    effects: String,
    chances: Chances,
    /// `--auto`: count the dissolves of Auto Mode (see `visualizer::auto_switch_times`) as flashes.
    auto: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            scene: "Armillary".to_string(),
            seed: 1,
            effects: "default".to_string(),
            chances: EffectLevel::Default.chances(),
            auto: false,
        }
    }
}

// ---- Metric helpers: plain numbers in, plain numbers out, so that tests need no audio. ----

/// The Pearson correlation of the pairs of `xs` and `ys` where both are finite; none with fewer
/// than two pairs or when either is constant.
fn pearson(xs: &[f64], ys: &[f64]) -> Option<f64> {
    let pairs: Vec<(f64, f64)> = xs
        .iter()
        .zip(ys)
        .filter(|(x, y)| x.is_finite() && y.is_finite())
        .map(|(&x, &y)| (x, y))
        .collect();
    let n = pairs.len() as f64;
    if pairs.len() < 2 {
        return None;
    }
    let (mx, my) = (
        pairs.iter().map(|p| p.0).sum::<f64>() / n,
        pairs.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (x, y) in pairs {
        sxy += (x - mx) * (y - my);
        sxx += (x - mx) * (x - mx);
        syy += (y - my) * (y - my);
    }
    (sxx > 1e-12 && syy > 1e-12).then(|| sxy / (sxx * syy).sqrt())
}

/// The distance from `t` to the nearest of the sorted `truth`.
fn nearest(truth: &[f64], t: f64) -> f64 {
    let at = truth.partition_point(|&x| x < t);
    let before = at.checked_sub(1).map(|i| (t - truth[i]).abs());
    let after = truth.get(at).map(|x| (x - t).abs());
    match (before, after) {
        (Some(a), Some(b)) => a.min(b),
        (Some(a), None) | (None, Some(a)) => a,
        (None, None) => f64::INFINITY,
    }
}

/// The share of `times` within `tolerance` of a time of the sorted `truth`; none without either.
fn share_within(times: &[f64], truth: &[f64], tolerance: f64) -> Option<f64> {
    if times.is_empty() || truth.is_empty() {
        return None;
    }
    let hit = times
        .iter()
        .filter(|&&t| nearest(truth, t) <= tolerance)
        .count();
    Some(hit as f64 / times.len() as f64)
}

/// The most of the sorted `times` in any window of one second (`[t, t + 1)` from each time), and
/// where the first such window starts.
fn max_per_second(times: &[f64]) -> (usize, Option<f64>) {
    let mut best = (0, None);
    let mut start = 0;
    for (end, &t) in times.iter().enumerate() {
        while t - times[start] >= 1.0 - 1e-9 {
            start += 1;
        }
        if end + 1 - start > best.0 {
            best = (end + 1 - start, Some(times[start]));
        }
    }
    best
}

/// Runs of equal values in a series, as (value, first bucket, buckets). A value that is not
/// there (NaN) is skipped, so the runs on either side of it are one if their values are equal.
fn runs(values: &[f32]) -> Vec<(i32, usize, usize)> {
    let mut out: Vec<(i32, usize, usize)> = Vec::new();
    for (bucket, &value) in values.iter().enumerate() {
        if value.is_nan() {
            continue;
        }
        let value = value as i32;
        match out.last_mut() {
            Some(run) if run.0 == value => run.2 = bucket + 1 - run.1,
            _ => out.push((value, bucket, 1)),
        }
    }
    out
}

fn mean(values: impl IntoIterator<Item = f64>) -> Option<f64> {
    let (sum, n) = values
        .into_iter()
        .filter(|v| v.is_finite())
        .fold((0.0, 0), |(s, n), v| (s + v, n + 1));
    (n > 0).then(|| sum / f64::from(n))
}

fn std_dev(values: &[f32]) -> Option<f64> {
    let v: Vec<f64> = values
        .iter()
        .filter(|v| v.is_finite())
        .map(|&v| f64::from(v))
        .collect();
    let m = mean(v.iter().copied())?;
    Some((v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt())
}

/// The times of the plan's flashes, for the limit of WCAG 2.3.1.
///
/// The plan has no picture, so it cannot measure a change of luminance. Two counts stand in:
///
/// - **strict**: the moments whose effect may flash ([`FLASH_EFFECTS`]: a flash, a glitch, a
///   mosaic, a cut-in, a lens flare), and the cuts dressed with one that no moment lists. Each
///   effect is one flash, counted at its start. This is what the runtime plays as a flash.
/// - **worst**: the strict ones, and every hard cut of the camera as well (a jump of the view may
///   change the luminance), with an effect and the cut it dresses counted once. Cuts that glide
///   are not counted: the picture moves on continuously.
///
/// Both are sorted.
fn flash_events(plan: &SongPlan) -> (Vec<f64>, Vec<f64>) {
    let flashes = |effect: &Option<String>| {
        effect
            .as_deref()
            .is_some_and(|name| FLASH_EFFECTS.contains(&name))
    };
    let mut strict: Vec<f64> = plan
        .moments
        .iter()
        .filter(|m| flashes(&m.effect))
        .map(|m| m.time)
        .collect();
    for cut in plan.cuts.iter().filter(|c| flashes(&c.dress)) {
        if !strict.iter().any(|&t| (t - cut.time).abs() <= SAME_EVENT) {
            strict.push(cut.time);
        }
    }
    strict.sort_by(f64::total_cmp);
    let mut worst = strict.clone();
    for cut in plan.cuts.iter().filter(|c| c.hard && !c.first) {
        if !strict.iter().any(|&t| (t - cut.time).abs() <= SAME_EVENT) {
            worst.push(cut.time);
        }
    }
    worst.sort_by(f64::total_cmp);
    (strict, worst)
}

/// `(strict, worst)` of [`flash_events`] with the times of Auto Mode's dissolves added to both.
fn with_auto((mut strict, mut worst): (Vec<f64>, Vec<f64>), auto: &[f64]) -> (Vec<f64>, Vec<f64>) {
    strict.extend_from_slice(auto);
    worst.extend_from_slice(auto);
    strict.sort_by(f64::total_cmp);
    worst.sort_by(f64::total_cmp);
    (strict, worst)
}

fn column<'a>(series: &'a PlanSeries, columns: &LabColumns, id: &str) -> Option<&'a [f32]> {
    let at = columns.columns.iter().position(|c| c.id == id)?;
    Some(series.column(at))
}

fn round(value: f64) -> Value {
    if value.is_finite() {
        json!((value * 10_000.0).round() / 10_000.0)
    } else {
        Value::Null
    }
}

fn opt(value: Option<f64>) -> Value {
    value.map_or(Value::Null, round)
}

/// What the chart's loudness curve says at song time `t`.
fn loudness_at(loudness: &[f64], hop: f64, t: f64) -> f64 {
    if loudness.is_empty() || hop <= 0.0 {
        return f64::NAN;
    }
    let at = ((t / hop) as usize).min(loudness.len() - 1);
    loudness[at]
}

/// The series a run keeps of each track, for `compare`: the lab's columns of these names.
const KEPT: [&str; 13] = [
    "tempo",
    "beat_tempo",
    "locked",
    "level",
    "hit",
    "intensity",
    "drive",
    "build",
    "dynamics",
    "cues",
    // The event columns of the signals (Phase 5a): what `--strict` also holds equal.
    "hits",
    "impacts",
    "notes",
];

/// A ramp of `build` ends within this many buckets (1/20 s each) of the bucket of a cue: one plan
/// step (1/60 s) and one hop of the chart's curves (about 50 ms), as the buckets fall.
const RAMP_CUE_BUCKETS: usize = 2;

/// What a run says of the `build` series against the `cues` one (see [`ramps_and_cues`]).
#[derive(Debug, Default, PartialEq)]
struct Ramps {
    /// Where each ramp ends: the last bucket of a run of buckets above 0, the one before it fell.
    ends: Vec<usize>,
    /// How many of them have a cue within [`RAMP_CUE_BUCKETS`] after, and how many have none but
    /// follow a cue by less than `CUE_GAP` (the cue was held back), and how many have neither.
    on_cue: usize,
    gap_held: usize,
    unexplained: usize,
}

/// The ramps of `build` (each ends where the series falls) and whether a cue of `cues` (a count
/// per bucket) comes where it ends. A cue held back by the least gap between two (`CUE_GAP`) is
/// told apart from a ramp with none to be seen.
fn ramps_and_cues(build: &[f32], cues: &[f32]) -> Ramps {
    let value = |i: usize| {
        build
            .get(i)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    };
    let cue = |i: usize| {
        cues.get(i)
            .copied()
            .is_some_and(|c| c.is_finite() && c > 0.0)
    };
    let gap = (visualizer::CUE_GAP * f64::from(LAB_RATE)).ceil() as usize;
    let mut out = Ramps::default();
    // A ramp ends where the series first falls; it may take more than one bucket to reach 0.
    let mut falling = false;
    for i in 0..build.len().saturating_sub(1) {
        let (now, next) = (value(i), value(i + 1));
        if next > now {
            falling = false;
        } else if next < now && now > 0.0 && !falling {
            falling = true;
            out.ends.push(i);
            if (i..=i + RAMP_CUE_BUCKETS).any(cue) {
                out.on_cue += 1;
            } else if (i.saturating_sub(gap)..i).any(cue) {
                out.gap_held += 1;
            } else {
                out.unexplained += 1;
            }
        }
    }
    out
}

/// The value at the quantile `q` (0 to 1) of the sorted `values`, nearest rank; none when empty.
fn quantile(values: &[f64], q: f64) -> Option<f64> {
    (!values.is_empty())
        .then(|| values[((q * (values.len() - 1) as f64).round() as usize).min(values.len() - 1)])
}

/// Mean and quantiles of the values that are there (not NaN) of a series.
fn distribution(values: &[f32]) -> Value {
    let mut v: Vec<f64> = values
        .iter()
        .filter(|v| v.is_finite())
        .map(|&v| f64::from(v))
        .collect();
    v.sort_by(f64::total_cmp);
    json!({
        "mean": opt(mean(v.iter().copied())),
        "min": opt(quantile(&v, 0.0)),
        "p10": opt(quantile(&v, 0.1)),
        "p50": opt(quantile(&v, 0.5)),
        "p90": opt(quantile(&v, 0.9)),
        "p99": opt(quantile(&v, 0.99)),
        "max": opt(quantile(&v, 1.0)),
    })
}

/// A track's metrics and the series `compare` reads.
struct Evaluated {
    row: Value,
    series: Vec<(&'static str, Vec<f32>)>,
}

/// Every metric of one song, as the JSON the track's line is made of.
#[cfg(test)]
fn evaluate(
    name: &str,
    analysis: chart_analyzer::Chart,
    truth: Option<&Truth>,
    setup: &Setup,
) -> Result<Value> {
    Ok(evaluate_full(name, analysis, truth, setup)?.row)
}

fn evaluate_full(
    name: &str,
    analysis: chart_analyzer::Chart,
    truth: Option<&Truth>,
    setup: &Setup,
) -> Result<Evaluated> {
    let (loudness, hop) = (analysis.curves.loudness.clone(), analysis.curves.hop);
    let song = json!({
        "bpm": analysis.tempo.bpm,
        "sections": analysis.sections.len(),
        "lra": analysis.lra,
        "drum_weight": analysis.drum_weight,
        // The least of the drum curve over the song (the song's weight where it has no curve).
        "drum_curve_min": analysis
            .curves
            .drum_weight
            .iter()
            .copied()
            .reduce(f64::min)
            .unwrap_or(analysis.drum_weight),
    });
    let chart = Chart::from_analysis(analysis);
    let (plan, columns) = plan_builtin(&chart, &setup.scene, setup.seed, setup.chances)?;
    let series = plan.series.as_ref().context("the plan has no series")?;
    let minutes = plan.length / 60.0;
    let per_minute = |n: usize| (minutes > 0.0).then(|| n as f64 / minutes);
    let col = |id: &str| column(series, &columns, id);

    // The time of each hit is the step it was heard in (1/60 s).
    let hit_times = plan.hits.clone();
    let cut_times: Vec<f64> = plan
        .cuts
        .iter()
        .filter(|c| !c.first)
        .map(|c| c.time)
        .collect();
    let strong_times: Vec<f64> = plan
        .moments
        .iter()
        .filter(|m| m.strength == Strength::Strong)
        .map(|m| m.time)
        .collect();
    let moment_times: Vec<f64> = plan.moments.iter().map(|m| m.time).collect();

    let align = truth.map(|truth| {
        let score = |times: &[f64]| {
            json!({
                "n": times.len(),
                "beat": opt(truth.beats.as_deref().and_then(|t| share_within(times, t, BEAT_TOLERANCE))),
                "downbeat": opt(truth.downbeats.as_deref().and_then(|t| share_within(times, t, BEAT_TOLERANCE))),
                "onset": opt(truth.onsets.as_deref().and_then(|t| share_within(times, t, BEAT_TOLERANCE))),
                "section": opt(truth.sections.as_deref().and_then(|t| share_within(times, t, SECTION_TOLERANCE))),
            })
        };
        json!({
            "tolerance_s": {"beat_onset": BEAT_TOLERANCE, "section": SECTION_TOLERANCE},
            "hits": score(&hit_times),
            "cuts": score(&cut_times),
            "moments": score(&moment_times),
            "strong_moments": score(&strong_times),
        })
    });

    // Intensity and drive against the loudness curve, at the middle of each bucket.
    let rate = f64::from(LAB_RATE);
    let corr = |id: &str| {
        let values = col(id)?;
        let a: Vec<f64> = values.iter().map(|&v| f64::from(v)).collect();
        let b: Vec<f64> = (0..values.len())
            .map(|i| loudness_at(&loudness, hop, (i as f64 + 0.5) / rate))
            .collect();
        pearson(&a, &b)
    };

    let level = col("level").unwrap_or_default();
    let level_runs = runs(level);
    let change_times: Vec<f64> = level_runs
        .iter()
        .skip(1)
        .map(|&(_, first, _)| first as f64 / rate)
        .collect();
    let dwell = |run: &(i32, usize, usize)| run.2 as f64 / rate;
    let interior = level_runs
        .get(1..level_runs.len().saturating_sub(1))
        .unwrap_or_default();
    let near_change = cut_times
        .iter()
        .filter(|&&t| {
            change_times
                .iter()
                .any(|&c| (c - t).abs() <= LEVEL_CUT_WINDOW)
        })
        .count();
    let level_share = |index: i32| {
        let seen = level.iter().filter(|v| !v.is_nan()).count();
        (seen > 0).then(|| {
            level
                .iter()
                .filter(|&&v| !v.is_nan() && v as i32 == index)
                .count() as f64
                / seen as f64
        })
    };

    // A dissolve of Auto Mode is one event that can flash: the picture of the old scene is mixed
    // into the new one. The plan of the switches is the song's, so a dissolve is not merged with
    // anything of the director's: it counts on top.
    let auto_switches = if setup.auto {
        visualizer::auto_switch_times(&chart, setup.seed, &setup.scene, visualizer::DeviceTier::T3)
    } else {
        Vec::new()
    };
    let (strict, worst) = with_auto(flash_events(&plan), &auto_switches);
    let ((strict_max, strict_at), (worst_max, worst_at)) =
        (max_per_second(&strict), max_per_second(&worst));
    // How many cuts of a burst (the director's run of quick cuts before a lift) are in the
    // densest second of the worst case.
    let burst_in_peak = worst_at.map_or(0, |at| {
        plan.cuts
            .iter()
            .filter(|c| c.fill > 0 && c.time >= at - 1e-9 && c.time < at + 1.0 - 1e-9)
            .count()
    });

    // What Pixel City reads, over the whole song.
    let mut events: Vec<ChartEvent> = Vec::new();
    chart.events_in(0.0, plan.length, &mut events);
    let count = |kind: ChartEventKind| events.iter().filter(|e| e.kind == kind).count();
    let kinds = [
        ("beat", ChartEventKind::Beat),
        ("low", ChartEventKind::Low),
        ("mid", ChartEventKind::Mid),
        ("high", ChartEventKind::High),
        ("accent", ChartEventKind::Accent),
    ];
    let mut pixel = serde_json::Map::new();
    let mut pixel_per_minute = serde_json::Map::new();
    for (label, kind) in kinds {
        let n = count(kind);
        pixel.insert(label.to_string(), json!(n));
        pixel_per_minute.insert(label.to_string(), opt(per_minute(n)));
    }

    let unseen: Vec<&str> = columns
        .columns
        .iter()
        .filter(|c| c.plan == visualizer::ColumnPlan::No)
        .map(|c| c.id.as_str())
        .collect();
    let locked = col("locked");
    let signals = signals_of_phase_4(
        &song,
        &plan,
        col("build"),
        col("dynamics"),
        col("cues"),
        minutes,
    );

    let kept: Vec<(&'static str, Vec<f32>)> = KEPT
        .iter()
        .filter_map(|&id| Some((id, col(id)?.to_vec())))
        .collect();
    let row = json!({
        "track": name,
        "scene": plan.scene,
        "seed": setup.seed,
        "effects": setup.effects,
        "length_s": round(plan.length),
        "hits": hit_times.len(),
        "hits_per_min": opt(per_minute(hit_times.len())),
        "hits_max_per_s": max_per_second(&hit_times).0,
        "hit_dist": col("hit").map_or(Value::Null, distribution),
        "tempo_dist": col("tempo").map_or(Value::Null, distribution),
        "beat_tempo_dist": col("beat_tempo").map_or(Value::Null, distribution),
        "cuts": cut_times.len(),
        "cuts_per_min": opt(per_minute(cut_times.len())),
        "moments_strong": strong_times.len(),
        "moments_strong_per_min": opt(per_minute(strong_times.len())),
        "moments_medium_per_min": opt(per_minute(moment_times.len() - strong_times.len())),
        "moments_with_effect": plan.moments.iter().filter(|m| m.effect.is_some()).count(),
        "effects_per_min": opt(per_minute(plan.moments.iter().filter(|m| m.effect.is_some()).count())),
        "align": align,
        "corr_loudness": {"intensity": opt(corr("intensity")), "drive": opt(corr("drive"))},
        "std": {
            "intensity": opt(col("intensity").and_then(std_dev)),
            "drive": opt(col("drive").and_then(std_dev)),
        },
        "locked_share": opt(locked.map(|l| {
            let seen = l.iter().filter(|v| !v.is_nan()).count().max(1);
            l.iter().filter(|&&v| v > 0.5).count() as f64 / seen as f64
        })),
        "level": {
            "transitions": level_runs.len().saturating_sub(1),
            "transitions_per_min": opt(per_minute(level_runs.len().saturating_sub(1))),
            "min_dwell_s": opt(level_runs.get(1..).filter(|r| !r.is_empty()).and_then(|_| level_runs.iter().map(dwell).min_by(f64::total_cmp))),
            "min_dwell_interior_s": opt(interior.iter().map(dwell).min_by(f64::total_cmp)),
            "share": {"A": opt(level_share(0)), "B": opt(level_share(1)), "C": opt(level_share(2))},
            "cuts_within_1s_of_change": near_change,
        },
        "flash_lower_bound": {
            "limit": FLASH_LIMIT,
            "auto_switches": auto_switches.len(),
            "strict_total": strict.len(),
            "strict_max_per_s": strict_max,
            "strict_peak_at_s": opt(strict_at),
            "worst_total": worst.len(),
            "worst_max_per_s": worst_max,
            "worst_peak_at_s": opt(worst_at),
            "burst_cuts_in_worst_peak": burst_in_peak,
            "strict_over_limit": strict_max > FLASH_LIMIT,
            "worst_over_limit": worst_max > FLASH_LIMIT,
        },
        "pixel_city": {"events": pixel, "per_min": pixel_per_minute},
        "unseen_columns": unseen,
        "chart": song,
        "build": signals["build"],
        "dynamics": signals["dynamics"],
    });
    Ok(Evaluated { row, series: kept })
}

/// The new signals of phase 4 in a track's row: `build` (its range, the ramps, how many end on a
/// cue) and `dynamics` (its range, whether it is steady after the first 5 s and what the mapping
/// of the track's `lra` says).
fn signals_of_phase_4(
    song: &Value,
    plan: &SongPlan,
    build: Option<&[f32]>,
    dynamics: Option<&[f32]>,
    cues: Option<&[f32]>,
    minutes: f64,
) -> Value {
    let rate = f64::from(LAB_RATE);
    let finite = |series: Option<&[f32]>| -> Vec<f32> {
        series
            .unwrap_or_default()
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .collect()
    };
    // A series that is missing, empty or has a sample that is not a number does not pass: the
    // check is on what the plan made, and nothing made is no answer.
    let unit = |series: Option<&[f32]>| {
        series.is_some_and(|v| !v.is_empty() && v.iter().all(|x| (0.0..=1.0).contains(x)))
    };
    let sections = song["sections"].as_u64().unwrap_or(0);

    let b = finite(build);
    let ramps = ramps_and_cues(build.unwrap_or_default(), cues.unwrap_or_default());
    let strong: Vec<usize> = plan
        .moments
        .iter()
        .filter(|m| m.strength == Strength::Strong)
        .map(|m| (m.time * rate).floor() as usize)
        .collect();
    let with_ramp = strong
        .iter()
        .filter(|&&at| {
            ramps
                .ends
                .iter()
                .any(|&e| e <= at && at <= e + RAMP_CUE_BUCKETS)
        })
        .count();
    let explained = ramps.ends.len() - ramps.gap_held;
    let build = json!({
        "in_unit": unit(build),
        "max": b.iter().copied().fold(0.0f32, f32::max),
        "zero_without_two_sections": sections >= 2 || b.iter().all(|&v| v == 0.0),
        "ramps": ramps.ends.len(),
        "ramps_per_min": opt((minutes > 0.0).then(|| ramps.ends.len() as f64 / minutes)),
        "ramps_on_cue": ramps.on_cue,
        "ramps_gap_held": ramps.gap_held,
        "ramps_unexplained": ramps.unexplained,
        "ramps_on_cue_share": opt((explained > 0).then(|| ramps.on_cue as f64 / explained as f64)),
        "strong_moments": strong.len(),
        "strong_moments_with_ramp": with_ramp,
    });

    let all = dynamics.unwrap_or_default();
    let after: Vec<f32> = all
        .iter()
        .enumerate()
        .filter(|&(i, v)| i as f64 / rate >= 5.0 && v.is_finite())
        .map(|(_, &v)| v)
        .collect();
    let lra = song["lra"].as_f64().unwrap_or(0.0);
    let expected = if lra > 0.0 {
        lra / (lra + visualizer::LRA_HALF)
    } else {
        visualizer::DYNAMICS_UNKNOWN
    };
    // A song of 5 s or less has no stretch after 5 s to check; no series at all is a failure.
    let long = all.is_empty() || all.len() as f64 / rate > 5.0;
    let (lo, hi) = (
        after.iter().copied().fold(f32::INFINITY, f32::min),
        after.iter().copied().fold(f32::NEG_INFINITY, f32::max),
    );
    let dynamics = json!({
        "in_unit": unit(dynamics),
        "value": opt(after.last().map(|&v| f64::from(v))),
        "expected": round(expected),
        "steady_after_5s": if after.is_empty() { !long } else { (hi - lo) <= 1e-6 },
        "matches_lra": match after.last() {
            Some(&v) => (f64::from(v) - expected).abs() < 1e-4,
            None => !long,
        },
    });
    json!({"build": build, "dynamics": dynamics})
}

// ---- The run: files in, JSONL and Markdown out. ----

/// The cell of `stem` by the mapping, if it names one.
fn cell_of(map: &[(String, String)], stem: &str) -> Option<String> {
    map.iter()
        .filter(|(key, _)| match key.strip_suffix('*') {
            Some(prefix) => stem.starts_with(prefix),
            None => key == stem,
        })
        .max_by_key(|(key, _)| key.len())
        .map(|(_, cell)| cell.clone())
}

fn parse_cells(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let (key, cell) = l.split_once(char::is_whitespace)?;
            Some((key.to_string(), cell.trim().to_string()))
        })
        .collect()
}

fn num(track: &Value, path: &[&str]) -> Option<f64> {
    path.iter()
        .try_fold(track, |v, key| v.get(key))
        .and_then(Value::as_f64)
}

fn fmt(value: Option<f64>, digits: usize) -> String {
    value.map_or("-".to_string(), |v| format!("{v:.digits$}"))
}

/// The summary of the tracks by cell: a table of the plan's numbers and one of the events Pixel
/// City reads (with the share of aligned hits, cuts and moments when there is truth), each cell
/// with its mean row, and the tracks above the flash limit.
fn markdown(setup: &Setup, cells: &BTreeMap<String, Vec<Value>>) -> String {
    let mut out = format!(
        "# Plan evaluation\n\nScene {}, seed {}, effects {}. Flash limit {FLASH_LIMIT} per second (WCAG 2.3.1); both counts are lower bounds: \
         `strict` counts the effects that may flash, `worst` adds every hard cut. `flow` and `band_*` are not measured.\n\n",
        setup.scene, setup.seed, setup.effects
    );
    let columns: [(&str, &[&str], usize); 13] = [
        ("hits/min", &["hits_per_min"], 1),
        ("cuts/min", &["cuts_per_min"], 1),
        ("strong/min", &["moments_strong_per_min"], 2),
        ("lvl chg/min", &["level", "transitions_per_min"], 2),
        ("min dwell s", &["level", "min_dwell_s"], 2),
        ("interior", &["level", "min_dwell_interior_s"], 2),
        ("cuts≤1s of chg", &["level", "cuts_within_1s_of_change"], 0),
        (
            "flash strict",
            &["flash_lower_bound", "strict_max_per_s"],
            0,
        ),
        ("flash worst", &["flash_lower_bound", "worst_max_per_s"], 0),
        ("r(intensity)", &["corr_loudness", "intensity"], 2),
        ("r(drive)", &["corr_loudness", "drive"], 2),
        ("ramps/min", &["build", "ramps_per_min"], 2),
        ("dynamics", &["dynamics", "value"], 2),
    ];
    let pixel = ["beat", "low", "mid", "high", "accent"];
    let mut over: Vec<String> = Vec::new();
    for (cell, tracks) in cells {
        out += &format!("## Cell: {cell} ({} tracks)\n\n", tracks.len());
        out += &format!(
            "| track | {} |\n|---|{}\n",
            columns.map(|c| c.0).join(" | "),
            "---:|".repeat(columns.len())
        );
        for track in tracks {
            let name = track["track"].as_str().unwrap_or("?");
            let cells: Vec<String> = columns
                .iter()
                .map(|(_, path, d)| fmt(num(track, path), *d))
                .collect();
            out += &format!("| {name} | {} |\n", cells.join(" | "));
            if track["flash_lower_bound"]["strict_over_limit"] == json!(true)
                || track["flash_lower_bound"]["worst_over_limit"] == json!(true)
            {
                over.push(format!(
                    "{name} ({cell}): strict {}, worst {}",
                    track["flash_lower_bound"]["strict_max_per_s"],
                    track["flash_lower_bound"]["worst_max_per_s"]
                ));
            }
        }
        let means: Vec<String> = columns
            .iter()
            .map(|(_, path, d)| {
                fmt(
                    mean(tracks.iter().filter_map(|t| num(t, path))),
                    (*d).max(1),
                )
            })
            .collect();
        out += &format!("| **mean** | {} |\n\n", means.join(" | "));

        out += &format!(
            "Pixel City events per minute (`Chart::events_in`):\n\n| track | {} |\n|---|{}\n",
            pixel.join(" | "),
            "---:|".repeat(pixel.len())
        );
        for track in tracks {
            let row: Vec<String> = pixel
                .iter()
                .map(|k| fmt(num(track, &["pixel_city", "per_min", k]), 1))
                .collect();
            out += &format!(
                "| {} | {} |\n",
                track["track"].as_str().unwrap_or("?"),
                row.join(" | ")
            );
        }
        out += "\n";

        if tracks.iter().any(|t| !t["align"].is_null()) {
            out += "Share within tolerance of the truth (hits, cuts and moments against beats and onsets 70 ms, section starts 2 s):\n\n\
                    | track | hits→beat | hits→onset | cuts→beat | cuts→onset | cuts→section | moments→section | strong→section |\n|---|---:|---:|---:|---:|---:|---:|---:|\n";
            for track in tracks.iter().filter(|t| !t["align"].is_null()) {
                let a = |what: &str, to: &str| fmt(num(track, &["align", what, to]), 2);
                out += &format!(
                    "| {} | {} | {} | {} | {} | {} | {} | {} |\n",
                    track["track"].as_str().unwrap_or("?"),
                    a("hits", "beat"),
                    a("hits", "onset"),
                    a("cuts", "beat"),
                    a("cuts", "onset"),
                    a("cuts", "section"),
                    a("moments", "section"),
                    a("strong_moments", "section"),
                );
            }
            out += "\n";
        }
    }
    out += "## Tracks above the flash limit\n\n";
    if over.is_empty() {
        out += "None.\n";
    } else {
        for line in over {
            out += &format!("- {line}\n");
        }
    }
    out
}

/// Where one track's truth comes from.
#[derive(Clone, Debug)]
enum TruthSource {
    None,
    /// `STEM.json` in a directory (see `--truth-dir`).
    Json(PathBuf),
    /// A Beat This! `.beats` file: `time beat-number` per line; number 1 is a downbeat.
    Beats(PathBuf),
    /// An SMD csv of notes.
    Onsets(PathBuf),
    /// A prototype `*.truth.json`: `beats: [{t, pos}]` and `sections: [{start}]`.
    Corpus(PathBuf),
}

impl TruthSource {
    fn load(&self) -> Result<Option<Truth>> {
        let read =
            |path: &Path| fs::read_to_string(path).with_context(|| path.display().to_string());
        Ok(match self {
            Self::None => None,
            Self::Json(path) => match fs::read_to_string(path) {
                Ok(text) => Some(Truth::parse(&text).with_context(|| path.display().to_string())?),
                Err(_) => None,
            },
            Self::Beats(path) => Some(Truth::from_beats(&read(path)?)),
            Self::Onsets(path) => Some(Truth::from_onsets_csv(&read(path)?)),
            Self::Corpus(path) => match fs::read_to_string(path) {
                Ok(text) => Some(Truth::from_corpus(&text)?),
                Err(_) => None,
            },
        })
    }
}

/// One track to evaluate: its chart, where it belongs and its truth.
struct Item {
    /// What the run's files are named by: the hash of the audio path in a track list, else the
    /// chart's file stem.
    key: String,
    /// The audio path as the track list has it (empty for a chart given by path).
    audio: String,
    name: String,
    chart: PathBuf,
    cell: String,
    split: String,
    dataset: String,
    drums: String,
    /// `none`, `some` or `absent` (`eval --priors`); `none` where the track list says nothing.
    prior_mode: String,
    truth: TruthSource,
}

/// FNV-1a, 64 bits, as `eval` names its charts by (the hash of the audio path text).
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The tracks of an `eval` run (`tracks.jsonl`, one row per track with its `audio`, `cell`,
/// `dataset`, `split` and `drums`), each with its chart in `charts` (named by the hash of the audio
/// path) and its truth from the manifest or the prototype corpus. A row without a chart is an
/// error row.
fn load_tracks(tracks: &Path, charts: &Path, manifest: Option<&Path>) -> Result<Vec<Item>> {
    let mut truths: BTreeMap<String, TruthSource> = BTreeMap::new();
    if let Some(path) = manifest {
        let list: Vec<Value> = serde_json::from_str(&fs::read_to_string(path)?)
            .with_context(|| path.display().to_string())?;
        for entry in list {
            let Some(audio) = entry["audio"].as_str() else {
                continue;
            };
            let source = if let Some(beats) = entry["beats"].as_str() {
                TruthSource::Beats(beats.into())
            } else if let Some(csv) = entry["onsets_csv"].as_str() {
                TruthSource::Onsets(csv.into())
            } else {
                TruthSource::None
            };
            truths.insert(audio.to_string(), source);
        }
    }
    let mut items = Vec::new();
    for line in fs::read_to_string(tracks)?
        .lines()
        .filter(|l| !l.trim().is_empty())
    {
        let row: Value = serde_json::from_str(line)?;
        let audio = row["audio"].as_str().context("a row has no audio")?;
        let text = |key: &str| row[key].as_str().unwrap_or_default().to_string();
        let key = format!("{:016x}", fnv1a(audio.as_bytes()));
        let truth = if text("dataset") == "corpus" {
            TruthSource::Corpus(Path::new(audio).with_extension("truth.json"))
        } else {
            truths.get(audio).cloned().unwrap_or(TruthSource::None)
        };
        items.push(Item {
            name: stem(Path::new(audio)),
            chart: charts.join(format!("{key}.json")),
            audio: audio.to_string(),
            key,
            cell: text("cell"),
            split: text("split"),
            dataset: text("dataset"),
            drums: text("drums"),
            prior_mode: row["prior_mode"].as_str().unwrap_or("none").to_string(),
            truth,
        });
    }
    Ok(items)
}

struct Options {
    charts: Vec<PathBuf>,
    setup: Setup,
    cells: Vec<(String, String)>,
    truth_dir: Option<PathBuf>,
    tracks: Option<PathBuf>,
    chart_dir: Option<PathBuf>,
    manifest: Option<PathBuf>,
    /// The split of a track list: `dev`, the only one a run may read (`--split dev`).
    split: Option<String>,
    /// The pinned split file (`--split-file`), with the frozen manifest (`--manifest`).
    split_file: Option<PathBuf>,
    /// The tests' stand-in for the pinned split.
    #[cfg(test)]
    test_pinned: Option<guard::Pinned>,
    /// How many seeds a plan is made with, from `setup.seed` up: the first gives the row, all of
    /// them the spread of the rates that depend on chance.
    seeds: u32,
    workers: usize,
    summary_only: bool,
    out: Option<PathBuf>,
    jsonl: Option<PathBuf>,
    md: Option<PathBuf>,
}

const USAGE: &str = "usage:
  plan_eval [--seed N] [--seeds K] [--scene NAME] [--effects default|more|always] [--auto] [--workers N]
            [--cells FILE] [--truth-dir DIR] [--jsonl PATH] [--md PATH] CHART.json...
  plan_eval --tracks tracks.jsonl --charts DIR --manifest FILE --split dev --split-file FILE
            [--summary-only] --out DIR [same options]
  plan_eval compare BASE_DIR NEW_DIR --base-charts DIR --new-charts DIR --split dev [--strict] [--md PATH]
  plan_eval tolerances RUN_DIR --split dev [--md PATH]";

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Options> {
    let mut options = Options {
        charts: Vec::new(),
        setup: Setup::default(),
        cells: Vec::new(),
        truth_dir: None,
        tracks: None,
        chart_dir: None,
        manifest: None,
        split: None,
        split_file: None,
        #[cfg(test)]
        test_pinned: None,
        seeds: 1,
        workers: 1,
        summary_only: false,
        out: None,
        jsonl: None,
        md: None,
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = |what: &str| args.next().with_context(|| format!("{arg} needs {what}"));
        match arg.as_str() {
            "--seed" => options.setup.seed = value("a number")?.parse().context("--seed")?,
            "--auto" => options.setup.auto = true,
            "--seeds" => options.seeds = value("a number")?.parse().context("--seeds")?,
            "--workers" => options.workers = value("a number")?.parse().context("--workers")?,
            "--scene" => options.setup.scene = value("a scene name")?,
            "--effects" => {
                let name = value("default, more or always")?;
                options.setup.chances = match name.as_str() {
                    "default" => EffectLevel::Default.chances(),
                    "more" => EffectLevel::More.chances(),
                    "always" => Chances::every(1.0),
                    other => bail!("--effects takes default, more or always, not {other:?}"),
                };
                options.setup.effects = name;
            }
            "--cells" => {
                let path = value("a file")?;
                options.cells = parse_cells(&fs::read_to_string(&path).context(path)?);
            }
            "--truth-dir" => options.truth_dir = Some(value("a directory")?.into()),
            "--tracks" => options.tracks = Some(value("a file")?.into()),
            "--charts" => options.chart_dir = Some(value("a directory")?.into()),
            "--manifest" => options.manifest = Some(value("a file")?.into()),
            "--split" => {
                let split = value("dev, test or excluded")?;
                options.split = Some(check_split(split)?);
            }
            "--split-file" => options.split_file = Some(value("a file")?.into()),
            "--summary-only" => options.summary_only = true,
            "--out" => options.out = Some(value("a directory")?.into()),
            "--jsonl" => options.jsonl = Some(value("a path")?.into()),
            "--md" => options.md = Some(value("a path")?.into()),
            other if other.starts_with("--") => bail!("unknown option {other}"),
            _ => options.charts.push(arg.into()),
        }
    }
    if options.seeds == 0 || options.workers == 0 {
        bail!("--seeds and --workers take at least 1");
    }
    if options.tracks.is_some() != options.chart_dir.is_some() {
        bail!("--tracks and --charts go together");
    }
    if options.charts.is_empty() && options.tracks.is_none() {
        bail!("{USAGE}");
    }
    Ok(options)
}

/// `dev`, `test` or `excluded`: the splits of a track list; anything else is refused.
fn check_split(split: String) -> Result<String> {
    if ["dev", "test", "excluded"].contains(&split.as_str()) {
        Ok(split)
    } else {
        bail!("--split takes dev, test or excluded, not {split:?}")
    }
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// The numbers whose value depends on the seed (the roll of the effects and of the director's
/// choices), kept per seed in a row.
const BY_SEED: [(&str, &[&str]); 9] = [
    ("hits_per_min", &["hits_per_min"]),
    ("hits_max_per_s", &["hits_max_per_s"]),
    ("cuts_per_min", &["cuts_per_min"]),
    ("moments_strong_per_min", &["moments_strong_per_min"]),
    ("effects_per_min", &["effects_per_min"]),
    (
        "flash_strict_max",
        &["flash_lower_bound", "strict_max_per_s"],
    ),
    ("flash_worst_max", &["flash_lower_bound", "worst_max_per_s"]),
    ("level_changes_per_min", &["level", "transitions_per_min"]),
    ("locked_share", &["locked_share"]),
];

/// Evaluate `item` with each seed. The row is that of the first seed, with `seeds` (the values
/// by seed of [`BY_SEED`]) and the item's place; the series are the first seed's.
fn evaluate_item(item: &Item, options: &Options) -> Result<Evaluated> {
    let text = fs::read_to_string(&item.chart).with_context(|| item.chart.display().to_string())?;
    let analysis: chart_analyzer::Chart = serde_json::from_str(&text)
        .with_context(|| format!("{}: not a chart", item.chart.display()))?;
    let truth = item.truth.load()?;
    let mut first: Option<Evaluated> = None;
    let mut by_seed: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
    for k in 0..options.seeds {
        let setup = Setup {
            seed: options.setup.seed.wrapping_add(k),
            ..options.setup.clone()
        };
        let one = evaluate_full(&item.name, analysis.clone(), truth.as_ref(), &setup)?;
        for (name, path) in BY_SEED {
            let value = path.iter().try_fold(&one.row, |v, key| v.get(key));
            by_seed
                .entry(name)
                .or_default()
                .push(value.cloned().unwrap_or(Value::Null));
        }
        first.get_or_insert(one);
    }
    let mut done = first.context("no seed")?;
    done.row["key"] = json!(item.key);
    done.row["cell"] = json!(item.cell);
    done.row["split"] = json!(item.split);
    done.row["dataset"] = json!(item.dataset);
    done.row["drums"] = json!(item.drums);
    done.row["prior_mode"] = json!(item.prior_mode);
    done.row["seeds"] = json!({"first": options.setup.seed, "n": options.seeds, "values": by_seed});
    Ok(done)
}

/// What a run is: the scene, the prior mode of its tracks, the splits they come from, the seeds
/// and effects, and a hash of all of it. A run has one scene and one prior mode, and no track
/// twice (two rows of a key would overwrite one another in `compare`).
fn run_identity(items: &[Item], options: &Options) -> Result<Value> {
    let mut keys = BTreeSet::new();
    for item in items {
        anyhow::ensure!(
            keys.insert(item.key.as_str()),
            "the track {} ({}) is in the run twice",
            item.name,
            item.key
        );
    }
    let modes: BTreeSet<&str> = items.iter().map(|i| i.prior_mode.as_str()).collect();
    // One run has one prior mode, except that a `--priors` run may hold tracks with a prior
    // (`some`) and tracks of none read (`absent`): those two are one run of priors. `none` (no
    // priors asked for) mixes with nothing.
    anyhow::ensure!(
        modes.len() <= 1 || modes.iter().all(|m| matches!(*m, "some" | "absent")),
        "the tracks mix prior modes {modes:?}: one run has one (`some` and `absent` may share a `--priors` run)"
    );
    let splits: BTreeSet<&str> = items
        .iter()
        .map(|i| i.split.as_str())
        .filter(|s| !s.is_empty())
        .collect();
    let prior_mode = if modes.is_empty() {
        "none".to_string()
    } else {
        modes.iter().copied().collect::<Vec<_>>().join("+")
    };
    let text = format!(
        "{}|{}|{}|{}|{:?}|{}",
        options.setup.scene,
        options.setup.effects,
        options.setup.seed,
        options.seeds,
        splits,
        prior_mode
    );
    Ok(json!({
        "scene": options.setup.scene,
        "effects": options.setup.effects,
        "seed": options.setup.seed,
        "seeds": options.seeds,
        "prior_mode": prior_mode,
        "priors": prior_mode,
        "splits": splits,
        "config_hash": format!("{:016x}", fnv1a(text.as_bytes())),
    }))
}

/// The identity a run wrote (`plan.meta.json`), if it has one (a run made before it has not).
fn load_identity(dir: &Path) -> Result<Option<Value>> {
    let path = dir.join("plan.meta.json");
    if !path.exists() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(&fs::read(&path)?)?))
}

/// Two runs are comparable when they ran the same scene on the splits asked for: the prior mode may
/// differ (that is the comparison of a prior against none), the config hash may not be asked to.
/// Returns the line `compare` prints.
fn check_identities(
    base: Option<&Value>,
    new: Option<&Value>,
    split: Option<&str>,
) -> Result<String> {
    let (Some(b), Some(n)) = (base, new) else {
        return Ok("Run identity: not recorded for both runs (`plan.meta.json` missing).".into());
    };
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("?").to_string();
    anyhow::ensure!(
        text(b, "scene") == text(n, "scene"),
        "the runs are of different scenes: {} and {}",
        text(b, "scene"),
        text(n, "scene")
    );
    let splits = |v: &Value| -> BTreeSet<String> {
        v["splits"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    let (bs, ns) = (splits(b), splits(n));
    match split {
        Some(s) => anyhow::ensure!(
            bs.contains(s) && ns.contains(s),
            "split {s} is not in both runs (base {bs:?}, new {ns:?})"
        ),
        None => anyhow::ensure!(
            bs == ns,
            "the runs have different splits: {bs:?} and {ns:?}"
        ),
    }
    Ok(format!(
        "Run identity: scene {}, splits {bs:?}; prior mode base {} / new {}; config base `{}` / new `{}`.",
        text(b, "scene"),
        text(b, "prior_mode"),
        text(n, "prior_mode"),
        text(b, "config_hash"),
        text(n, "config_hash"),
    ))
}

fn run(options: &Options) -> Result<()> {
    let mut items: Vec<Item> = Vec::new();
    let mut pinned = None;
    if let (Some(tracks), Some(charts)) = (&options.tracks, &options.chart_dir) {
        // A track list is read on the pinned dev split only (`guard.rs`, design §2.1).
        #[cfg(test)]
        let stand_in = options.test_pinned.as_ref();
        #[cfg(not(test))]
        let stand_in: Option<&guard::Pinned> = None;
        let open = match stand_in {
            Some(p) => p.clone(),
            None => guard::open(
                options.split.as_deref(),
                options.split_file.as_deref(),
                options.manifest.as_deref(),
            )?,
        };
        guard::check_identity(guard::meta_beside(tracks).as_ref(), false)
            .with_context(|| format!("{}", tracks.display()))?;
        items = load_tracks(tracks, charts, options.manifest.as_deref())?;
        // A row of another split is an error, never dropped quietly (the list was not made by a
        // dev run).
        let read = open.split().to_string();
        if let Some(i) = items.iter().find(|i| i.split != read) {
            bail!(
                "{} is of split `{}` in {}: only {read} rows are read",
                i.audio,
                i.split,
                tracks.display()
            );
        }
        open.check_rows(items.iter().map(|i| i.audio.as_str()), false)?;
        pinned = Some(open);
    }
    for path in &options.charts {
        let name = stem(path);
        let cell = cell_of(&options.cells, &name).unwrap_or_else(|| {
            path.parent()
                .and_then(Path::file_name)
                .map_or_else(|| "none".to_string(), |s| s.to_string_lossy().into_owned())
        });
        items.push(Item {
            key: name.clone(),
            audio: String::new(),
            truth: options.truth_dir.as_ref().map_or(TruthSource::None, |d| {
                TruthSource::Json(d.join(format!("{name}.json")))
            }),
            name,
            chart: path.clone(),
            cell,
            split: String::new(),
            dataset: String::new(),
            drums: String::new(),
            prior_mode: "none".to_string(),
        });
    }
    let mut identity = run_identity(&items, options)?;
    if let (Some(pinned), Some(object)) = (&pinned, identity.as_object_mut())
        && let Some(fields) = pinned.identity().as_object()
    {
        object.extend(fields.clone());
    }
    let series_dir = options.out.as_ref().map(|d| d.join("series"));
    if let Some(dir) = &series_dir {
        fs::create_dir_all(dir)?;
    }
    // Tracks are shared out to the workers one at a time; each result goes to its own place so
    // that the output does not depend on the order they finish in.
    let results: Vec<Mutex<Option<Value>>> = items.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..options.workers {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(at) else { break };
                    let row = match evaluate_item(item, options) {
                        Ok(done) => {
                            let wrote = series_dir.as_ref().map(|dir| {
                                write_series(&dir.join(format!("{}.bin", item.key)), &done.series)
                            });
                            if let Some(Err(e)) = wrote {
                                eprintln!("{}: {e:#}", item.key);
                            }
                            done.row
                        }
                        Err(e) => {
                            eprintln!("{}: {e:#}", item.name);
                            json!({"key": item.key, "track": item.name, "cell": item.cell,
                                "split": item.split, "error": format!("{e:#}")})
                        }
                    };
                    *results[at].lock().unwrap_or_else(PoisonError::into_inner) = Some(row);
                }
            });
        }
    });
    let rows: Vec<Value> = results
        .into_iter()
        .filter_map(|r| r.into_inner().unwrap_or_else(PoisonError::into_inner))
        .collect();
    let failed = rows.iter().filter(|r| r.get("error").is_some()).count();
    let mut cells: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut lines = String::new();
    let ok_rows: Vec<Value> = rows
        .iter()
        .filter(|r| r.get("error").is_none())
        .cloned()
        .collect();
    for row in &rows {
        lines += &format!("{row}\n");
        if row.get("error").is_none() {
            cells
                .entry(row["cell"].as_str().unwrap_or("none").to_string())
                .or_default()
                .push(row.clone());
        }
    }
    let jsonl = options
        .jsonl
        .clone()
        .or_else(|| options.out.as_ref().map(|d| d.join("plan.jsonl")));
    if let Some(path) = jsonl {
        fs::write(&path, lines).with_context(|| path.display().to_string())?;
        // The run's identity beside its rows: what `compare` checks the two runs against.
        let meta = path.with_file_name("plan.meta.json");
        fs::write(&meta, serde_json::to_vec_pretty(&identity)?)
            .with_context(|| meta.display().to_string())?;
    }
    let mut md = if options.summary_only {
        summary_markdown(&options.setup, options.seeds, &ok_rows)
    } else {
        markdown(&options.setup, &cells)
    };
    if failed > 0 {
        md += &format!("\n{failed} tracks failed; see `error` in the JSONL.\n");
    }
    let md_path = options
        .md
        .clone()
        .or_else(|| options.out.as_ref().map(|d| d.join("plan.md")));
    match md_path {
        Some(path) => fs::write(&path, md).with_context(|| path.display().to_string())?,
        None => print!("{md}"),
    }
    if failed > 0 {
        bail!("{failed} tracks failed");
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1).peekable();
    match args.peek().map(String::as_str) {
        Some("compare") => {
            args.next();
            compare_command(args)
        }
        Some("tolerances") => {
            args.next();
            tolerances_command(args)
        }
        Some("stats") => {
            args.next();
            stats_command(args)
        }
        _ => run(&parse_args(args)?),
    }
}

// ---- `stats`: one number of every chart of a split. ----

/// The statistics of one analyzer field over the tracks of a split:
/// `plan_eval stats --field lra --tracks tracks.jsonl --charts DIR --split dev
/// [--split-file split.json] [--expect N] [--md FILE]`.
///
/// The tracks are those of an `eval` run, as `plan_eval` reads them. With `--split-file` the run's
/// tracks of the split must be exactly the ones the file assigns to it (`assignments`: audio path
/// to split), and with `--expect N` there must be N of them (864 for dev): a run with another set
/// of tracks is an error, not a number for a constant. Prints the count, the median (the mean of
/// the two middle values for an even count), the mean, the deciles and a histogram.
fn stats_command(args: impl IntoIterator<Item = String>) -> Result<()> {
    let mut args = args.into_iter();
    let (mut field, mut tracks, mut charts, mut split) = (None, None, None, "dev".to_string());
    let (mut split_file, mut expect, mut md) = (None, None, None);
    while let Some(arg) = args.next() {
        let mut value = |what: &str| args.next().with_context(|| format!("{arg} needs {what}"));
        match arg.as_str() {
            "--field" => field = Some(value("a field")?),
            "--tracks" => tracks = Some(PathBuf::from(value("a file")?)),
            "--charts" => charts = Some(PathBuf::from(value("a directory")?)),
            "--split" => split = value("dev, test or excluded")?,
            "--split-file" => split_file = Some(PathBuf::from(value("a file")?)),
            "--expect" => expect = Some(value("a number")?.parse::<usize>().context("--expect")?),
            "--md" => md = Some(PathBuf::from(value("a path")?)),
            other => bail!("unknown option {other}"),
        }
    }
    anyhow::ensure!(
        split == "dev",
        "stats reads --split dev only, not {split:?}"
    );
    let field = field.context("stats needs --field (lra)")?;
    anyhow::ensure!(field == "lra", "stats reads --field lra, not {field:?}");
    let (tracks, charts) = (
        tracks.context("stats needs --tracks")?,
        charts.context("stats needs --charts")?,
    );
    let items: Vec<Item> = load_tracks(&tracks, &charts, None)?
        .into_iter()
        .filter(|item| item.split == split)
        .collect();
    if let Some(n) = expect {
        anyhow::ensure!(
            items.len() == n,
            "{} tracks of {split}, not {n}",
            items.len()
        );
    }
    if let Some(path) = &split_file {
        let text = fs::read_to_string(path).with_context(|| path.display().to_string())?;
        let file: Value = serde_json::from_str(&text)?;
        let pinned: BTreeSet<String> = file["assignments"]
            .as_object()
            .context("the split file has no assignments")?
            .iter()
            .filter(|(_, s)| s.as_str() == Some(split.as_str()))
            .map(|(audio, _)| audio.clone())
            .collect();
        let mut seen = BTreeSet::new();
        for line in fs::read_to_string(&tracks)?
            .lines()
            .filter(|l| !l.trim().is_empty())
        {
            let row: Value = serde_json::from_str(line)?;
            if row["split"].as_str() == Some(split.as_str()) {
                seen.insert(row["audio"].as_str().unwrap_or_default().to_string());
            }
        }
        anyhow::ensure!(
            seen == pinned,
            "the tracks of {split} are not those of {}: {} only in the run, {} only in the file",
            path.display(),
            seen.difference(&pinned).count(),
            pinned.difference(&seen).count()
        );
    }
    let mut values = Vec::with_capacity(items.len());
    for item in &items {
        let text = fs::read_to_string(&item.chart)
            .with_context(|| format!("the chart of {}", item.name))?;
        let chart: Value =
            serde_json::from_str(&text).with_context(|| format!("the chart of {}", item.name))?;
        // A chart made before the range was measured has none: 0, as the visualizer reads it.
        let v = chart["lra"].as_f64().unwrap_or(0.0);
        anyhow::ensure!(v.is_finite() && v >= 0.0, "{} has an lra of {v}", item.name);
        values.push(v);
    }
    values.sort_by(f64::total_cmp);
    anyhow::ensure!(!values.is_empty(), "no track of {split}");
    let n = values.len();
    let median = if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    };
    let zeros = values.iter().filter(|&&v| v == 0.0).count();
    let mean = values.iter().sum::<f64>() / n as f64;
    let mut out = format!(
        "field {field}, split {split}, n = {n}, tracks with 0: {zeros}\n\nmedian {median}\nmean {mean:.4}\nmin {}\nmax {}\n\n| quantile | {field} |\n|---:|---:|\n",
        values[0],
        values[n - 1]
    );
    for d in 0..=10 {
        let q = f64::from(d) / 10.0;
        out += &format!(
            "| {:.1} | {} |\n",
            q,
            quantile(&values, q).unwrap_or(f64::NAN)
        );
    }
    let top = values[n - 1].max(1.0);
    out += "\n| from | to | tracks |\n|---:|---:|---:|\n";
    let width = 2.0;
    let mut low = 0.0;
    while low < top {
        let count = values
            .iter()
            .filter(|&&v| v >= low && v < low + width)
            .count()
            + usize::from(low + width >= top && values[n - 1] == low + width);
        out += &format!("| {low} | {} | {count} |\n", low + width);
        low += width;
    }
    match md {
        Some(path) => fs::write(&path, &out).with_context(|| path.display().to_string())?,
        None => print!("{out}"),
    }
    Ok(())
}

// ---- Series files, the paired comparison and the tolerances. ----

const SERIES_MAGIC: &[u8; 4] = b"PSR1";

/// Write the series of a track: the magic, the number of columns and of buckets, then for each
/// column its name (one byte of length, the bytes) and its values as little-endian `f32`.
fn write_series(path: &Path, series: &[(&str, Vec<f32>)]) -> Result<()> {
    let buckets = series.first().map_or(0, |s| s.1.len());
    let mut bytes = SERIES_MAGIC.to_vec();
    bytes.extend((series.len() as u32).to_le_bytes());
    bytes.extend((buckets as u32).to_le_bytes());
    for (name, values) in series {
        bytes.push(name.len() as u8);
        bytes.extend(name.as_bytes());
        bytes.extend(values.iter().flat_map(|v| v.to_le_bytes()));
    }
    fs::write(path, bytes).with_context(|| path.display().to_string())
}

fn read_series(path: &Path) -> Result<BTreeMap<String, Vec<f32>>> {
    let bytes = fs::read(path).with_context(|| path.display().to_string())?;
    parse_series(&bytes)
}

/// The names of the columns of a series file's bytes.
fn series_columns(bytes: &[u8]) -> Result<BTreeSet<String>> {
    Ok(parse_series(bytes)?.into_keys().collect())
}

fn parse_series(bytes: &[u8]) -> Result<BTreeMap<String, Vec<f32>>> {
    anyhow::ensure!(
        bytes.get(..4) == Some(&SERIES_MAGIC[..]),
        "not a series file"
    );
    let word = |at: usize| -> Result<usize> {
        let b: [u8; 4] = bytes
            .get(at..at + 4)
            .context("short series file")?
            .try_into()?;
        Ok(u32::from_le_bytes(b) as usize)
    };
    let (columns, buckets) = (word(4)?, word(8)?);
    let mut at = 12;
    let mut out = BTreeMap::new();
    for _ in 0..columns {
        let len = *bytes.get(at).context("short series file")? as usize;
        let name = String::from_utf8_lossy(
            bytes
                .get(at + 1..at + 1 + len)
                .context("short series file")?,
        )
        .into_owned();
        at += 1 + len;
        let data = bytes
            .get(at..at + 4 * buckets)
            .context("short series file")?;
        out.insert(
            name,
            data.as_chunks::<4>()
                .0
                .iter()
                .map(|c| f32::from_le_bytes(*c))
                .collect(),
        );
        at += 4 * buckets;
    }
    Ok(out)
}

/// The two-sample Kolmogorov-Smirnov distance of the values that are there (not NaN) of two
/// series: the largest gap between their cumulative distributions, 0 to 1; none when either is
/// empty.
fn ks_distance(a: &[f32], b: &[f32]) -> Option<f64> {
    let sorted = |v: &[f32]| {
        let mut v: Vec<f32> = v.iter().copied().filter(|x| !x.is_nan()).collect();
        v.sort_by(f32::total_cmp);
        v
    };
    let (a, b) = (sorted(a), sorted(b));
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let (mut i, mut j, mut worst) = (0, 0, 0.0f64);
    while i < a.len() && j < b.len() {
        let x = a[i].min(b[j]);
        while i < a.len() && a[i] <= x {
            i += 1;
        }
        while j < b.len() && b[j] <= x {
            j += 1;
        }
        worst = worst.max((i as f64 / a.len() as f64 - j as f64 / b.len() as f64).abs());
    }
    Some(worst)
}

/// How two series of one column differ: `None` when they are the same (every value the same bit
/// for bit), else the largest relative difference `|a - b| / max(|a|, |b|)` over the buckets, or
/// infinity when they differ in length or in where a value is (NaN).
fn series_difference(a: &[f32], b: &[f32]) -> Option<f64> {
    if a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits()) {
        return None;
    }
    if a.len() != b.len() || a.iter().zip(b).any(|(x, y)| x.is_nan() != y.is_nan()) {
        return Some(f64::INFINITY);
    }
    Some(
        a.iter()
            .zip(b)
            .filter(|(x, _)| !x.is_nan())
            .map(|(&x, &y)| {
                let (x, y) = (f64::from(x), f64::from(y));
                (x - y).abs() / x.abs().max(y.abs()).max(1e-12)
            })
            .fold(0.0, f64::max),
    )
}

/// A small deterministic generator (SplitMix64), as `eval`'s bootstrap uses.
struct SplitMix(u64);

impl SplitMix {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

const BOOTSTRAP_REPS: usize = 1000;

/// The 95 % percentile bootstrap interval of the mean of `values` over tracks (Efron 1979; 1000
/// resamples with replacement, a fixed seed from `key`): the rule of `eval`'s tables, here for the
/// paired differences of `compare` and for the cell means. None for no values.
fn mean_ci(values: &[f64], key: &str) -> Option<(f64, f64)> {
    if values.is_empty() {
        return None;
    }
    let mut rng = SplitMix(fnv1a(key.as_bytes()));
    let mut stats: Vec<f64> = (0..BOOTSTRAP_REPS)
        .map(|_| {
            (0..values.len())
                .map(|_| values[(rng.next_u64() % values.len() as u64) as usize])
                .sum::<f64>()
                / values.len() as f64
        })
        .collect();
    stats.sort_by(f64::total_cmp);
    let pick =
        |q: f64| stats[((q * (stats.len() - 1) as f64).round() as usize).min(stats.len() - 1)];
    Some((pick(0.025), pick(0.975)))
}

/// The numbers `compare` takes the paired difference of, by row path.
const COMPARED: [(&str, &[&str]); 10] = [
    ("hits/min", &["hits_per_min"]),
    ("hits max/s", &["hits_max_per_s"]),
    ("cuts/min", &["cuts_per_min"]),
    ("strong/min", &["moments_strong_per_min"]),
    ("effects/min", &["effects_per_min"]),
    ("lvl chg/min", &["level", "transitions_per_min"]),
    ("locked", &["locked_share"]),
    (
        "flash strict max",
        &["flash_lower_bound", "strict_max_per_s"],
    ),
    ("flash worst max", &["flash_lower_bound", "worst_max_per_s"]),
    ("r(intensity)", &["corr_loudness", "intensity"]),
];

/// The rows of a run's `plan.jsonl` by key.
fn load_run(dir: &Path) -> Result<BTreeMap<String, Value>> {
    let path = dir.join("plan.jsonl");
    let mut rows = BTreeMap::new();
    for line in fs::read_to_string(&path)
        .with_context(|| path.display().to_string())?
        .lines()
        .filter(|l| !l.trim().is_empty())
    {
        let row: Value = serde_json::from_str(line)?;
        let key = row["key"].as_str().context("a row has no key")?.to_string();
        anyhow::ensure!(
            rows.insert(key.clone(), row).is_none(),
            "{} has the key {key} twice",
            path.display()
        );
    }
    Ok(rows)
}

/// What `compare` found: the report, and the counts the gate reads.
struct Comparison {
    md: String,
    /// Tracks of the base that are missing or failed in the new run.
    missing: usize,
    /// Tracks that fail the tempo gate: grid beats unchanged and the `tempo` series not
    /// identical, or grid beats changed and the series not within 4 % at factor 1 (an octave only is a fail).
    tempo_fails: usize,
    /// Tracks that fail the `beat_tempo` gate: the grid beats unchanged and the
    /// `beat_tempo` series not identical to the base's.
    beat_fails: usize,
}

/// Whether the `beat_tempo` gate holds: where the grid beats are unchanged (`grid_same`: the same
/// beat times in the two charts, as for the `tempo` gate) the series must be identical to the
/// base's (`difference` is none); where the grid changed the series follows the new grid, and is
/// reported but not gated.
fn beat_tempo_gate(grid_same: bool, difference: Option<f64>) -> bool {
    !grid_same || difference.is_none()
}

/// The times of the beats of an analyzer chart file (`beats[].t`).
fn grid_beats(path: &Path) -> Result<Vec<f64>> {
    let value: Value = serde_json::from_str(
        &fs::read_to_string(path).with_context(|| path.display().to_string())?,
    )?;
    Ok(value["beats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| b["t"].as_f64())
        .collect())
}

/// Whether the `tempo` series `new` stays within 4 % (Acc1, Gouyon et al. 2006) of `base`, or of
/// an octave of it (x2, x4, /2, /4), in every bucket where both have a value: none when it does
/// not (or the series differ in length or in where a value is); `Some(false)` when it stays within
/// 4 % of the base itself, `Some(true)` when some bucket needs an octave.
fn tempo_within(base: &[f32], new: &[f32]) -> Option<bool> {
    series_within(base, new, &[0.25, 0.5, 2.0, 4.0])
}

/// [`tempo_within`] with the octaves it accepts given: `Some(true)` when some bucket needs one of
/// `factors` (the new value is the base's times a factor, within 4 %).
fn series_within(base: &[f32], new: &[f32], factors: &[f64]) -> Option<bool> {
    if base.len() != new.len() || base.iter().zip(new).any(|(a, b)| a.is_nan() != b.is_nan()) {
        return None;
    }
    let mut octave = false;
    for (&a, &b) in base.iter().zip(new).filter(|(a, _)| !a.is_nan()) {
        let (a, b) = (f64::from(a), f64::from(b));
        if a == b {
            continue;
        }
        if a <= 0.0 || b <= 0.0 {
            return None;
        }
        if (b / a - 1.0).abs() <= 0.04 {
            continue;
        }
        if factors.iter().any(|k| (b / (a * k) - 1.0).abs() <= 0.04) {
            octave = true;
        } else {
            return None;
        }
    }
    Some(octave)
}

/// The motion octave of an analyzer chart file (`tempo.motion_octave`; 0 where it has none).
fn chart_motion_octave(path: &Path) -> Result<i64> {
    let value: Value = serde_json::from_str(
        &fs::read_to_string(path).with_context(|| path.display().to_string())?,
    )?;
    Ok(value["tempo"]["motion_octave"].as_i64().unwrap_or(0))
}

/// Whether a track moves with the slow grid (owner decision 2026-12-09, "运动也跟慢网格"): the new
/// `tempo` is the new `beat_tempo` (the series are bit for bit the same), and the grid is the
/// base's with the motion octave 1 of the base now 0 (`grid_same`: the analysis only stopped
/// writing the octave), or it is at half the tempo of the base's (its `beat_tempo`, or its
/// `tempo` where it has none). The base's `tempo` is not compared: it glides from a tempo made
/// from `feel` and so is not exactly twice the grid's.
fn follows_slow_grid(
    grid_same: bool,
    octaves: (i64, i64),
    base_beat: &[f32],
    new_beat: &[f32],
    new_tempo: &[f32],
) -> bool {
    let grid = if grid_same {
        octaves == (1, 0) && series_difference(base_beat, new_beat).is_none()
    } else {
        series_within(base_beat, new_beat, &[0.5]) == Some(true)
    };
    grid && series_difference(new_tempo, new_beat).is_none()
}

/// Compare two runs track by track (by key) and by cell: whether the `tempo` series is the same,
/// the KS distance of the `hit` distribution, and the paired differences (new minus base) of
/// [`COMPARED`] with their bootstrap interval (`*` when it excludes 0). A track of the base that
/// is missing or failed in the new run is a failure, not left out of the means.
fn compare_runs(
    base: &Path,
    new: &Path,
    split: Option<&str>,
    charts: (&Path, &Path),
) -> Result<Comparison> {
    let (base_rows, new_rows) = (load_run(base)?, load_run(new)?);
    let identity_line = check_identities(
        load_identity(base)?.as_ref(),
        load_identity(new)?.as_ref(),
        split,
    )?;
    // A run keyed by split: two runs are compared on one split, named with `--split` unless the
    // base has only one, and a track must be in the same split in both. An unkeyed `plan.jsonl`
    // (one that mixes the splits) is never compared as a whole.
    let splits: BTreeSet<&str> = base_rows
        .values()
        .filter(|r| r.get("error").is_none())
        .map(|r| r["split"].as_str().unwrap_or(""))
        .collect();
    if split.is_none() && splits.len() > 1 {
        bail!("the base run has the splits {splits:?}: compare one of them with --split");
    }
    for (key, b) in &base_rows {
        if let Some(n) = new_rows.get(key)
            && b["split"] != n["split"]
            && b.get("error").is_none()
            && n.get("error").is_none()
        {
            bail!(
                "{key} is in split {} in the base and {} in the new run: the runs do not share a split",
                b["split"],
                n["split"]
            );
        }
    }
    let mode = |rows: &BTreeMap<String, Value>| -> String {
        let modes: BTreeSet<&str> = rows
            .values()
            .map(|r| r["prior_mode"].as_str().unwrap_or("none"))
            .collect();
        modes.into_iter().collect::<Vec<_>>().join("+")
    };
    let (base_mode, new_mode) = (mode(&base_rows), mode(&new_rows));
    struct Pair {
        cell: String,
        key: String,
        tempo: Option<f64>,
        /// The same for `beat_tempo`, against the base's `beat_tempo`, or its `tempo` where the
        /// base was made before the two were split (then they were one).
        beat_tempo: Option<f64>,
        /// Whether the `beat_tempo` gate holds.
        beat_ok: bool,
        /// Whether the grid beats of the two charts are the same.
        grid_same: bool,
        /// Whether the tempo gate holds, and whether it matched only at an octave (which fails).
        tempo_ok: bool,
        octave: bool,
        /// Whether the motion follows the slow grid (owner 2026-12-09): the gate holds.
        slow: bool,
        ks: Option<f64>,
        diffs: Vec<Option<f64>>,
    }
    let mut pairs: Vec<Pair> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for (key, b) in &base_rows {
        if b.get("error").is_some() || split.is_some_and(|s| b["split"].as_str() != Some(s)) {
            continue;
        }
        let Some(n) = new_rows.get(key).filter(|n| n.get("error").is_none()) else {
            missing.push(format!("{} ({key})", b["track"].as_str().unwrap_or("?")));
            continue;
        };
        let series = |dir: &Path| read_series(&dir.join("series").join(format!("{key}.bin")));
        let (tempo, beat_tempo, ks) = match (series(base), series(new)) {
            (Ok(bs), Ok(ns)) => (
                match (bs.get("tempo"), ns.get("tempo")) {
                    (Some(a), Some(b)) => series_difference(a, b),
                    _ => Some(f64::INFINITY),
                },
                match (
                    bs.get("beat_tempo").or(bs.get("tempo")),
                    ns.get("beat_tempo"),
                ) {
                    (Some(a), Some(b)) => series_difference(a, b),
                    _ => Some(f64::INFINITY),
                },
                match (bs.get("hit"), ns.get("hit")) {
                    (Some(a), Some(b)) => ks_distance(a, b),
                    _ => None,
                },
            ),
            _ => (Some(f64::INFINITY), Some(f64::INFINITY), None),
        };
        let grid_same = grid_beats(&charts.0.join(format!("{key}.json")))?
            == grid_beats(&charts.1.join(format!("{key}.json")))?;
        let beat_ok = beat_tempo_gate(grid_same, beat_tempo);
        let within = match (series(base), series(new)) {
            (Ok(bs), Ok(ns)) => match (bs.get("tempo"), ns.get("tempo")) {
                (Some(a), Some(b)) => tempo_within(a, b),
                _ => None,
            },
            _ => None,
        };
        let octaves = (
            chart_motion_octave(&charts.0.join(format!("{key}.json")))?,
            chart_motion_octave(&charts.1.join(format!("{key}.json")))?,
        );
        let slow = match (series(base), series(new)) {
            (Ok(bs), Ok(ns)) => match (
                bs.get("beat_tempo").or(bs.get("tempo")),
                ns.get("beat_tempo"),
                ns.get("tempo"),
            ) {
                (Some(a), Some(b), Some(t)) => follows_slow_grid(grid_same, octaves, a, b, t),
                _ => false,
            },
            _ => false,
        };
        let (tempo_ok, octave) = if grid_same {
            (tempo.is_none() || slow, false)
        } else {
            // Acc1 at factor 1: a match only at an octave is a fail, for it means the motion
            // octave was not set (plan-v4 section 7.2), unless the motion follows the slow grid.
            (within == Some(false) || slow, within == Some(true) && !slow)
        };
        pairs.push(Pair {
            cell: b["cell"].as_str().unwrap_or("none").to_string(),
            key: key.clone(),
            tempo,
            beat_tempo,
            beat_ok,
            grid_same,
            tempo_ok,
            octave,
            slow,
            ks,
            diffs: COMPARED
                .iter()
                .map(|(_, path)| Some(num(n, path)? - num(b, path)?))
                .collect(),
        });
    }
    anyhow::ensure!(
        !pairs.is_empty(),
        "no track is paired{}",
        split.map_or(String::new(), |s| format!(" in split {s}"))
    );
    let mut cells: BTreeMap<&str, Vec<&Pair>> = BTreeMap::new();
    for pair in &pairs {
        cells.entry(&pair.cell).or_default().push(pair);
    }
    let differs: Vec<&Pair> = pairs.iter().filter(|p| !p.tempo_ok).collect();
    let beat_differs: Vec<&Pair> = pairs.iter().filter(|p| !p.beat_ok).collect();
    let (same_grid, changed_grid): (Vec<&Pair>, Vec<&Pair>) =
        pairs.iter().partition(|p| p.grid_same);
    let mut md = format!(
        "# Plan comparison\n\nBase `{}`, new `{}`{}. Paired by track; differences are new minus base; \
         `*` marks a 95 % bootstrap interval of the mean difference over tracks that excludes 0.\n\n\
         - tracks paired: {}; missing or failed in the new run: {}; tracks that fail the tempo gate: {}.\n\
         - **Tempo gate (plan-v4 section 7.2).** Grid beats unchanged (same beat times in the two charts): {} tracks, `tempo` identical in {}. \
         Grid beats changed: {} tracks, `tempo` within 4 % of the base (Acc1, factor 1) in {} of them; {} more match only at an octave (x2, x4, /2, /4), which fails: the motion octave was not set; {} track(s) in all hold because the motion follows the slow grid (owner 2026-12-09): `tempo` is the new `beat_tempo`, on the base's grid (its motion octave 1 now 0) or on one at half its tempo.\n\
         - **`beat_tempo`** (the length of a beat; against the base's `beat_tempo`, or its `tempo` where it has none): identical in {} of {} tracks with the grid beats unchanged, and in {} of {} tracks in all. \
         Gate: where the grid beats are unchanged the series must be identical; where the grid changed it is reported, not gated. Tracks that fail it: {}.\n\n",
        base.display(),
        new.display(),
        split.map_or(String::new(), |s| format!(", split {s}"))
            + &format!(", prior mode base {base_mode} / new {new_mode}"),
        pairs.len(),
        missing.len(),
        differs.len(),
        same_grid.len(),
        same_grid.iter().filter(|p| p.tempo_ok).count(),
        changed_grid.len(),
        changed_grid.iter().filter(|p| p.tempo_ok).count(),
        changed_grid.iter().filter(|p| p.octave).count(),
        pairs.iter().filter(|p| p.slow).count(),
        same_grid.iter().filter(|p| p.beat_tempo.is_none()).count(),
        same_grid.len(),
        pairs.iter().filter(|p| p.beat_tempo.is_none()).count(),
        pairs.len(),
        beat_differs.len(),
    );
    md += &format!("{identity_line}\n\n");
    md += &format!(
        "| cell | n | grid same: tempo identical | grid changed: tempo ok | tempo max rel diff | KS(hit) mean | {} |\n|---|---:|---:|---:|---:|---:|{}\n",
        COMPARED.map(|c| c.0).join(" | "),
        "---:|".repeat(COMPARED.len())
    );
    for (cell, pairs) in &cells {
        let same: Vec<&&Pair> = pairs.iter().filter(|p| p.grid_same).collect();
        let changed: Vec<&&Pair> = pairs.iter().filter(|p| !p.grid_same).collect();
        let same_ok = same.iter().filter(|p| p.tempo_ok).count();
        let changed_ok = changed.iter().filter(|p| p.tempo_ok).count();
        let worst = pairs
            .iter()
            .filter_map(|p| p.tempo)
            .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
        let ks = mean(pairs.iter().filter_map(|p| p.ks));
        let columns: Vec<String> = (0..COMPARED.len())
            .map(|i| {
                let d: Vec<f64> = pairs.iter().filter_map(|p| p.diffs[i]).collect();
                let Some(m) = mean(d.iter().copied()) else {
                    return "-".to_string();
                };
                if d.len() < 4 {
                    return format!("{m:+.3} (n<4)");
                }
                let star = mean_ci(&d, &format!("compare/{cell}/{}", COMPARED[i].0))
                    .is_some_and(|(lo, hi)| lo > 0.0 || hi < 0.0);
                format!("{m:+.3}{}", if star { " *" } else { "" })
            })
            .collect();
        let worst = worst.map_or("0".to_string(), |w| {
            if w.is_finite() {
                format!("{w:.4}")
            } else {
                "shape".to_string()
            }
        });
        md += &format!(
            "| {cell} | {n} | {same_ok}/{} | {changed_ok}/{} | {worst} | {} | {} |\n",
            same.len(),
            changed.len(),
            fmt(ks, 4),
            columns.join(" | "),
            n = pairs.len(),
        );
    }
    md += "\n## Tracks that fail the tempo gate\n\n";
    if differs.is_empty() {
        md += "None.\n";
    }
    for p in differs.iter().take(200) {
        let how = match p.tempo {
            Some(v) if v.is_finite() => format!("max rel diff {v:.4}"),
            _ => "different shape or no series".to_string(),
        };
        let grid = if p.grid_same {
            "grid same"
        } else {
            "grid changed"
        };
        md += &format!("- {} ({}), {grid}: {how}\n", p.key, p.cell);
    }
    md += "\n## Tracks where the motion follows the slow grid (owner 2026-12-09)\n\n";
    let slow_tracks: Vec<&Pair> = pairs.iter().filter(|p| p.slow).collect();
    if slow_tracks.is_empty() {
        md += "None.\n";
    }
    for p in slow_tracks.iter().take(200) {
        md += &format!(
            "- {} ({}): motion follows the slow grid (owner 2026-12-09)\n",
            p.key, p.cell
        );
    }
    md += "\n## Tracks that fail the `beat_tempo` gate\n\n";
    if beat_differs.is_empty() {
        md += "None.\n";
    }
    for p in beat_differs.iter().take(200) {
        let how = match p.beat_tempo {
            Some(v) if v.is_finite() => format!("max rel diff {v:.4}"),
            _ => "different shape or no series".to_string(),
        };
        md += &format!("- {} ({}), grid beats unchanged: {how}\n", p.key, p.cell);
    }
    md += "\n## Missing or failed in the new run\n\n";
    if missing.is_empty() {
        md += "None.\n";
    }
    for m in &missing {
        md += &format!("- {m}\n");
    }
    Ok(Comparison {
        md,
        missing: missing.len(),
        tempo_fails: differs.len(),
        beat_fails: beat_differs.len(),
    })
}

fn compare_command(args: impl IntoIterator<Item = String>) -> Result<()> {
    let (mut dirs, mut split, mut md) = (Vec::new(), None, None);
    let (mut base_charts, mut new_charts) = (None, None);
    let mut strict = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--strict" => strict = true,
            "--split" => {
                split = Some(check_split(
                    args.next().context("--split needs dev, test or excluded")?,
                )?);
            }
            "--base-charts" => {
                base_charts = Some(PathBuf::from(
                    args.next().context("--base-charts needs a directory")?,
                ));
            }
            "--new-charts" => {
                new_charts = Some(PathBuf::from(
                    args.next().context("--new-charts needs a directory")?,
                ));
            }
            "--md" => md = Some(PathBuf::from(args.next().context("--md needs a path")?)),
            other if other.starts_with("--") => bail!("unknown option {other}"),
            _ => dirs.push(PathBuf::from(arg)),
        }
    }
    let [base, new] = dirs.as_slice() else {
        bail!("{USAGE}")
    };
    require_dev(split.as_deref())?;
    // The two runs are of the pinned split and manifest (a strict comparison wants it recorded).
    for dir in [base, new] {
        guard::check_identity_for_split(load_identity(dir)?.as_ref(), strict, split.as_deref())
            .with_context(|| dir.display().to_string())?;
    }
    let (Some(base_charts), Some(new_charts)) = (base_charts, new_charts) else {
        bail!("compare needs --base-charts and --new-charts: the grid beats decide the tempo gate")
    };
    if strict {
        let report = strict_compare(base, new)?;
        println!("{report}");
    }
    let result = compare_runs(base, new, split.as_deref(), (&base_charts, &new_charts))?;
    match md {
        Some(path) => fs::write(&path, &result.md).with_context(|| path.display().to_string())?,
        None => print!("{}", result.md),
    }
    if result.missing > 0 {
        bail!(
            "{} tracks of the base are missing or failed in the new run",
            result.missing
        );
    }
    if result.tempo_fails > 0 {
        bail!(
            "{} tracks fail the tempo gate (see the report)",
            result.tempo_fails
        );
    }
    if result.beat_fails > 0 {
        bail!(
            "{} tracks fail the beat_tempo gate (see the report)",
            result.beat_fails
        );
    }
    Ok(())
}

/// `x` rounded up to a multiple of `step`, and at least `floor`.
fn round_up(x: f64, step: f64, floor: f64) -> f64 {
    ((x / step - 1e-9).ceil() * step).max(floor)
}

/// The metrics a tolerance is given for: name, path in a row, the step it rounds up to and its
/// floor (0.005 and 0.01 for a share or a correlation; 0.05 and 0.1 for a rate, as `eval`'s
/// tables).
const TOLERATED: [(&str, &[&str], f64, f64); 9] = [
    ("hits/min", &["hits_per_min"], 0.05, 0.1),
    ("cuts/min", &["cuts_per_min"], 0.05, 0.1),
    ("strong/min", &["moments_strong_per_min"], 0.05, 0.1),
    ("effects/min", &["effects_per_min"], 0.05, 0.1),
    ("lvl chg/min", &["level", "transitions_per_min"], 0.05, 0.1),
    ("locked", &["locked_share"], 0.005, 0.01),
    ("r(intensity)", &["corr_loudness", "intensity"], 0.005, 0.01),
    ("r(drive)", &["corr_loudness", "drive"], 0.005, 0.01),
    ("hit mean", &["hit_dist", "mean"], 0.005, 0.01),
];

/// The values of a row's first two seeds for a number kept by seed, so that the paired difference
/// of a change that only redraws chance can be had. None for a number that is not kept by seed.
fn seed_pair(row: &Value, path: &[&str]) -> Option<(f64, f64)> {
    let name = BY_SEED.iter().find(|(_, p)| *p == path)?.0;
    let v = row["seeds"]["values"][name].as_array()?;
    Some((v.first()?.as_f64()?, v.get(1)?.as_f64()?))
}

/// The tolerances of one run, per cell, as Markdown. Two columns per metric:
///
/// - the cell mean with the half-width of its bootstrap interval, by the rule of `eval`'s
///   `BASELINE.md` (rounded up to 0.005, or 0.05 for a rate, and at least 0.01 or 0.1): how far a
///   cell's mean may differ between two sets of tracks;
/// - the bound of the paired difference between the first two seeds over the tracks of the cell
///   (the larger bound of its bootstrap interval, rounded up the same way): what a change that
///   only redraws the seed gives. A seed picks only the order of the looks and the noise of a
///   scene's inputs, so every number here is the same for every seed and this is 0; a gate reads
///   the paired comparison of `compare` for the rest.
fn tolerances_markdown(rows: &[Value]) -> String {
    let mut cells: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
    for row in rows.iter().filter(|r| r.get("error").is_none()) {
        cells
            .entry(row["cell"].as_str().unwrap_or("none"))
            .or_default()
            .push(row);
    }
    let mut md = String::from(
        "| cell | n | metric | cell mean ± half-width | seed difference bound |\n|---|---:|---|---:|---:|\n",
    );
    for (cell, rows) in &cells {
        for (name, path, step, floor) in TOLERATED {
            let values: Vec<f64> = rows.iter().filter_map(|r| num(r, path)).collect();
            let Some(m) = mean(values.iter().copied()) else {
                continue;
            };
            let reference = if values.len() < 4 {
                format!("{m:.3} (n<4)")
            } else {
                mean_ci(&values, &format!("tolerance/{cell}/{name}"))
                    .map_or(format!("{m:.3}"), |(lo, hi)| {
                        format!("{m:.3} ± {:.3}", round_up((hi - lo) / 2.0, step, floor))
                    })
            };
            let d: Vec<f64> = rows
                .iter()
                .filter_map(|r| seed_pair(r, path).map(|(a, b)| a - b))
                .collect();
            let noise = if d.iter().all(|&x| x == 0.0) {
                "0 (the same for every seed)".to_string()
            } else if d.len() < 4 {
                "n<4".to_string()
            } else {
                mean_ci(&d, &format!("noise/{cell}/{name}")).map_or("-".to_string(), |(lo, hi)| {
                    format!("{:.3}", round_up(lo.abs().max(hi.abs()), step, floor))
                })
            };
            md += &format!(
                "| {cell} | {} | {name} | {reference} | {noise} |\n",
                values.len()
            );
        }
    }
    md
}

/// `--split` of a command that reads runs: `dev` (or `test`, in a build with `final-test-confirm`),
/// and given (never defaulted).
fn require_dev(split: Option<&str>) -> Result<()> {
    match split {
        Some("dev") => Ok(()),
        Some("test") if guard::test_allowed() => Ok(()),
        Some(other) => bail!("--split {other} is refused: only dev may be read in this phase"),
        None => bail!("--split dev is needed"),
    }
}

/// `compare --strict`: the two runs are equal to the byte. The same tracks; every row of
/// `plan.jsonl` is the same text (every number of it, so every column the row reports); every
/// series file (all the columns kept in `KEPT`, with `hits`, `impacts` and `notes`) has the same
/// bytes. The error names the first differences. Returns the line to print when they are equal.
fn strict_compare(base: &Path, new: &Path) -> Result<String> {
    let lines = |dir: &Path| -> Result<BTreeMap<String, String>> {
        let path = dir.join("plan.jsonl");
        let mut rows = BTreeMap::new();
        for line in fs::read_to_string(&path)
            .with_context(|| path.display().to_string())?
            .lines()
            .filter(|l| !l.trim().is_empty())
        {
            let row: Value = serde_json::from_str(line)?;
            let key = row["key"].as_str().context("a row has no key")?.to_string();
            anyhow::ensure!(
                rows.insert(key.clone(), line.to_string()).is_none(),
                "{} has the key {key} twice",
                path.display()
            );
        }
        Ok(rows)
    };
    let (b, n) = (lines(base)?, lines(new)?);
    anyhow::ensure!(
        !b.is_empty() && !n.is_empty(),
        "STRICT FAIL: a run has no rows ({} in BASE, {} in NEW): nothing was compared",
        b.len(),
        n.len()
    );
    let mut diffs: Vec<String> = Vec::new();
    for key in b.keys().chain(n.keys()).collect::<BTreeSet<_>>() {
        match (b.get(key), n.get(key)) {
            (Some(x), Some(y)) if x == y => {}
            (Some(_), Some(_)) => diffs.push(format!("{key}: the rows differ")),
            _ => diffs.push(format!("{key}: in one run only")),
        }
        // Both series files must be there and readable, with every kept column: a file missing on
        // both sides is not "equal".
        let series = |dir: &Path| fs::read(dir.join("series").join(format!("{key}.bin"))).ok();
        let (sb, sn) = (series(base), series(new));
        for (name, bytes) in [("BASE", &sb), ("NEW", &sn)] {
            let Some(bytes) = bytes else {
                diffs.push(format!("{key}: the series file is missing in {name}"));
                continue;
            };
            match series_columns(bytes) {
                Ok(have) => {
                    let lacking: Vec<&str> = KEPT
                        .iter()
                        .copied()
                        .filter(|c| !have.contains(*c))
                        .collect();
                    if !lacking.is_empty() {
                        diffs.push(format!(
                            "{key}: the series file of {name} lacks the columns {}",
                            lacking.join(", ")
                        ));
                    }
                }
                Err(e) => diffs.push(format!(
                    "{key}: the series file of {name} is unreadable: {e}"
                )),
            }
        }
        if sb != sn {
            diffs.push(format!("{key}: the series files differ"));
        }
    }
    anyhow::ensure!(
        diffs.is_empty(),
        "STRICT FAIL: {} differences, the first ones: {}",
        diffs.len(),
        diffs.iter().take(8).cloned().collect::<Vec<_>>().join("; ")
    );
    Ok(format!(
        "STRICT PASS: {} tracks, every row and every series file equal to the byte",
        b.len()
    ))
}

fn tolerances_command(args: impl IntoIterator<Item = String>) -> Result<()> {
    let (mut dirs, mut md, mut split) = (Vec::new(), None, None);
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--md" => md = Some(PathBuf::from(args.next().context("--md needs a path")?)),
            "--split" => {
                split = Some(check_split(
                    args.next().context("--split needs dev, test or excluded")?,
                )?);
            }
            other if other.starts_with("--") => bail!("unknown option {other}"),
            _ => dirs.push(PathBuf::from(arg)),
        }
    }
    let [dir] = dirs.as_slice() else {
        bail!("{USAGE}")
    };
    require_dev(split.as_deref())?;
    guard::check_identity_for_split(load_identity(dir)?.as_ref(), false, split.as_deref())
        .with_context(|| dir.display().to_string())?;
    let rows: Vec<Value> = load_run(dir)?
        .into_values()
        .filter(|r| {
            split
                .as_deref()
                .is_none_or(|s| r["split"].as_str() == Some(s))
        })
        .collect();
    anyhow::ensure!(!rows.is_empty(), "no track of the run is in that split");
    let table = tolerances_markdown(&rows);
    match md {
        Some(path) => fs::write(&path, table).with_context(|| path.display().to_string())?,
        None => print!("{table}"),
    }
    Ok(())
}

/// The summary of a large run: a table of means per cell, the flash lower bounds with the burst
/// tracks listed, and the alignment with the truth where there is some.
fn summary_markdown(setup: &Setup, seeds: u32, rows: &[Value]) -> String {
    let mut out = format!(
        "# Plan evaluation, by cell and split\n\nScene {}, effects {}, seed {} ({seeds} seeds). Means over the tracks of each cell, for all tracks and for each split. \
         `flow` and `band_*` are not measured: `plan_song` feeds `Levels::default()`. \
         Flash counts are lower bounds (see the example's doc comment); a WCAG 2.3.1 check needs rendered-frame luminance.\n\n",
        setup.scene, setup.effects, setup.seed
    );
    for subset in ["all", "dev", "test", "excluded"] {
        let mut cells: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for row in rows
            .iter()
            .filter(|r| subset == "all" || r["split"].as_str() == Some(subset))
        {
            cells
                .entry(row["cell"].as_str().unwrap_or("none").to_string())
                .or_default()
                .push(row.clone());
        }
        if cells.is_empty() {
            continue;
        }
        let n: usize = cells.values().map(Vec::len).sum();
        out += &format!("## Subset: {subset} ({n} tracks)\n\n");
        out += &summary_tables(&cells, subset == "all").replace("\n## ", "\n### ");
        out += "\n";
    }
    out
}

/// The tables of [`summary_markdown`] for the tracks of one subset, by cell.
fn summary_tables(cells: &BTreeMap<String, Vec<Value>>, list_bursts: bool) -> String {
    let mut out = String::new();
    let columns: [(&str, &[&str], usize); 14] = [
        ("hits/min", &["hits_per_min"], 1),
        ("hits max/s", &["hits_max_per_s"], 1),
        ("cuts/min", &["cuts_per_min"], 1),
        ("strong/min", &["moments_strong_per_min"], 2),
        ("effects/min", &["effects_per_min"], 2),
        ("lvl chg/min", &["level", "transitions_per_min"], 2),
        ("locked", &["locked_share"], 2),
        ("r(intensity)", &["corr_loudness", "intensity"], 2),
        ("r(drive)", &["corr_loudness", "drive"], 2),
        ("hit p50", &["hit_dist", "p50"], 2),
        ("hit p90", &["hit_dist", "p90"], 2),
        ("hit p99", &["hit_dist", "p99"], 2),
        ("tempo mean", &["tempo_dist", "mean"], 1),
        ("beat_tempo mean", &["beat_tempo_dist", "mean"], 1),
    ];
    out += &format!(
        "| cell | n | {} |\n|---|---:|{}\n",
        columns.map(|c| c.0).join(" | "),
        "---:|".repeat(columns.len())
    );
    for (cell, tracks) in cells {
        let row: Vec<String> = columns
            .iter()
            .map(|(_, path, d)| fmt(mean(tracks.iter().filter_map(|t| num(t, path))), *d))
            .collect();
        out += &format!("| {cell} | {} | {} |\n", tracks.len(), row.join(" | "));
    }
    out += "\n## Flash lower bounds (limit 3 per second)\n\n| cell | n | strict max | tracks strict > 3 | worst max | tracks worst > 3 | tracks with hits > 3/s |\n|---|---:|---:|---:|---:|---:|---:|\n";
    let mut burst: Vec<String> = Vec::new();
    for (cell, tracks) in cells {
        let max = |p: &[&str]| tracks.iter().filter_map(|t| num(t, p)).fold(0.0, f64::max);
        let over = |p: &[&str]| {
            tracks
                .iter()
                .filter(|t| num(t, p).is_some_and(|v| v > FLASH_LIMIT as f64))
                .count()
        };
        out += &format!(
            "| {cell} | {} | {} | {} | {} | {} | {} |\n",
            tracks.len(),
            max(&["flash_lower_bound", "strict_max_per_s"]),
            over(&["flash_lower_bound", "strict_max_per_s"]),
            max(&["flash_lower_bound", "worst_max_per_s"]),
            over(&["flash_lower_bound", "worst_max_per_s"]),
            over(&["hits_max_per_s"]),
        );
        for t in tracks {
            let f = &t["flash_lower_bound"];
            if f["worst_over_limit"] == json!(true) || f["strict_over_limit"] == json!(true) {
                burst.push(format!(
                    "{} ({cell}): strict {}, worst {}, {} burst cuts in the densest second, at {} s",
                    t["track"].as_str().unwrap_or("?"),
                    f["strict_max_per_s"],
                    f["worst_max_per_s"],
                    f["burst_cuts_in_worst_peak"],
                    f["worst_peak_at_s"],
                ));
            }
        }
    }
    out += &format!(
        "\n## Burst tracks ({} over the lower bound{})\n\n",
        burst.len(),
        if list_bursts {
            ""
        } else {
            ", listed under all"
        }
    );
    for line in burst.iter().filter(|_| list_bursts) {
        out += &format!("- {line}\n");
    }
    out += "\n## Share of hits, cuts and moments within tolerance of the truth (mean over the tracks that have it)\n\n| cell | n with truth | hits→beat | hits→downbeat | hits→onset | cuts→beat | cuts→onset | cuts→section | strong→section |\n|---|---:|---:|---:|---:|---:|---:|---:|---:|\n";
    for (cell, tracks) in cells {
        let with: Vec<&Value> = tracks.iter().filter(|t| !t["align"].is_null()).collect();
        if with.is_empty() {
            continue;
        }
        let a = |what: &str, to: &str| {
            fmt(
                mean(with.iter().filter_map(|t| num(t, &["align", what, to]))),
                2,
            )
        };
        out += &format!(
            "| {cell} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            with.len(),
            a("hits", "beat"),
            a("hits", "downbeat"),
            a("hits", "onset"),
            a("cuts", "beat"),
            a("cuts", "onset"),
            a("cuts", "section"),
            a("strong_moments", "section"),
        );
    }
    out += "\n## Pixel City events per minute (`Chart::events_in`)\n\n| cell | beat | low | mid | high | accent |\n|---|---:|---:|---:|---:|---:|\n";
    for (cell, tracks) in cells {
        let row: Vec<String> = ["beat", "low", "mid", "high", "accent"]
            .iter()
            .map(|k| {
                fmt(
                    mean(
                        tracks
                            .iter()
                            .filter_map(|t| num(t, &["pixel_city", "per_min", k])),
                    ),
                    1,
                )
            })
            .collect();
        out += &format!("| {cell} | {} |\n", row.join(" | "));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An analysis at 120 bpm in 4/4 with a beat every half second until `beats_until`, these
    /// sections (start, end, energy) and a loudness curve that follows each section's energy.
    fn synthetic(sections: &[(f64, f64, f64)], beats_until: f64) -> chart_analyzer::Chart {
        let end = sections.last().map_or(0.0, |s| s.1);
        let beats: Vec<String> = (0..(beats_until * 2.0) as u32)
            .map(|i| {
                format!(
                    r#"{{"t": {}, "bar": {}, "pos": {}, "strength": 1, "confidence": 0.9}}"#,
                    f64::from(i) * 0.5,
                    i / 4,
                    i % 4
                )
            })
            .collect();
        let sections_json: Vec<String> = sections
            .iter()
            .enumerate()
            .map(|(i, (start, end, energy))| {
                format!(
                    r#"{{"start": {start}, "end": {end}, "label": "{}", "energy": {energy}, "repeat": 0, "confidence": 1}}"#,
                    char::from(b'A' + i as u8)
                )
            })
            .collect();
        let loudness: Vec<String> = (0..(end / 0.5) as usize)
            .map(|i| {
                let t = i as f64 * 0.5;
                let energy = sections
                    .iter()
                    .find(|s| t >= s.0 && t < s.1)
                    .map_or(0.0, |s| s.2);
                format!("{energy}")
            })
            .collect();
        let text = format!(
            r#"{{"version": 1, "title": "t", "audio": "/a.wav", "duration": {end},
            "analysis_seconds": 1, "analyzer": "test",
            "tempo": {{"bpm": 120, "confidence": 0.9, "feel": 5.0}},
            "beats": [{}],
            "meter": {{"beats_per_bar": 4, "confidence": 0.9}},
            "sections": [{}],
            "streams": {{"low": {{"name": "x", "events": []}}, "mid": {{"name": "x", "events": []}},
                "high": {{"name": "x", "events": []}}, "harmonic": {{"name": "x", "events": []}},
                "phrase": {{"name": "x", "events": []}}}},
            "lead": [],
            "curves": {{"hop": 0.5, "loudness": [{}], "brightness": [0], "percussive": [0],
                "beat_conf": [0.9], "feel": [5]}}}}"#,
            beats.join(","),
            sections_json.join(","),
            loudness.join(",")
        );
        serde_json::from_str(&text).unwrap()
    }

    /// A quiet section, a high one and a quiet one: the director leads to the high one.
    const SECTIONS: [(f64, f64, f64); 3] =
        [(0.0, 30.0, 0.2), (30.0, 70.0, 0.9), (70.0, 100.0, 0.3)];

    fn truth_of(analysis: &chart_analyzer::Chart) -> Truth {
        Truth {
            beats: Some(analysis.beats.iter().map(|b| b.t).collect()),
            onsets: Some(Vec::new()),
            downbeats: None,
            sections: Some(analysis.sections.iter().map(|s| s.start).collect()),
        }
    }

    #[test]
    fn pearson_is_one_for_a_line_and_none_for_a_constant() {
        let x = [1.0, 2.0, 3.0, 4.0];
        assert!((pearson(&x, &[2.0, 4.0, 6.0, 8.0]).unwrap() - 1.0).abs() < 1e-12);
        assert!((pearson(&x, &[4.0, 3.0, 2.0, 1.0]).unwrap() + 1.0).abs() < 1e-12);
        assert_eq!(pearson(&x, &[5.0; 4]), None);
        assert_eq!(pearson(&[1.0], &[1.0]), None);
        // A pair with a value that is not there is left out.
        assert!(
            (pearson(&[1.0, 2.0, f64::NAN, 3.0], &[1.0, 2.0, 9.0, 3.0]).unwrap() - 1.0).abs()
                < 1e-12
        );
    }

    #[test]
    fn a_share_counts_the_times_near_a_truth_time() {
        let truth = [1.0, 2.0, 3.0];
        let times = [1.05, 2.5, 3.0, 9.0];
        assert_eq!(share_within(&times, &truth, 0.07), Some(0.5));
        assert_eq!(share_within(&times, &truth, 2.0), Some(0.75));
        assert_eq!(share_within(&times, &truth, 6.0), Some(1.0));
        assert_eq!(share_within(&[], &truth, 0.07), None);
        assert_eq!(share_within(&times, &[], 0.07), None);
    }

    #[test]
    fn the_flash_window_is_any_second_and_open_at_its_end() {
        assert_eq!(max_per_second(&[]), (0, None));
        assert_eq!(max_per_second(&[0.0, 0.3, 0.6, 0.9]).0, 4);
        // Four flashes, but never four within one second: 0.0 and 1.0 are in different windows.
        assert_eq!(max_per_second(&[0.0, 0.25, 0.5, 1.0, 1.25]).0, 3);
        assert_eq!(max_per_second(&[0.0, 1.0, 2.0, 3.0]).0, 1);
        // The window starts at any flash, not on whole seconds.
        assert_eq!(max_per_second(&[0.9, 1.2, 1.5, 1.8]), (4, Some(0.9)));
    }

    #[test]
    fn runs_skip_what_is_not_there() {
        let n = f32::NAN;
        let runs = runs(&[0.0, 0.0, n, 0.0, 1.0, 1.0, 0.0]);
        assert_eq!(runs, [(0, 0, 4), (1, 4, 2), (0, 6, 1)]);
    }

    #[test]
    fn cells_come_from_the_longest_matching_line() {
        let map = parse_cells(
            "# comment\nbuilt_* synthetic\nbuilt_Beat_* beat tape\nrock_queen_rock_you rock\n",
        );
        assert_eq!(
            cell_of(&map, "built_Gozadera_90").as_deref(),
            Some("synthetic")
        );
        assert_eq!(
            cell_of(&map, "built_Beat_Tape_82").as_deref(),
            Some("beat tape")
        );
        assert_eq!(
            cell_of(&map, "rock_queen_rock_you").as_deref(),
            Some("rock")
        );
        assert_eq!(cell_of(&map, "rock_other"), None);
    }

    #[test]
    fn a_steady_song_hits_on_every_beat_and_lifts_into_its_high_section() {
        let analysis = synthetic(&SECTIONS, 100.0);
        let truth = truth_of(&analysis);
        let track = evaluate("steady", analysis, Some(&truth), &Setup::default()).unwrap();
        // A beat every half second: 120 hits a minute, each in the bucket of its beat.
        let hits = num(&track, &["hits_per_min"]).unwrap();
        assert!((118.0..=122.0).contains(&hits), "{track}");
        assert_eq!(
            num(&track, &["align", "hits", "beat"]),
            Some(1.0),
            "{track}"
        );
        // The burst before the high section ends in a strong moment at the section's start.
        assert!(num(&track, &["moments_strong"]).unwrap() >= 1.0, "{track}");
        assert!(
            num(&track, &["align", "strong_moments", "section"]).unwrap() >= 0.99,
            "{track}"
        );
        assert!(num(&track, &["cuts_per_min"]).unwrap() > 1.0, "{track}");
        // The beat is followed from under a second in, so the song is at level A but that.
        assert!(
            num(&track, &["level", "transitions"]).unwrap() <= 1.0,
            "{track}"
        );
        assert!(
            num(&track, &["level", "share", "A"]).unwrap() > 0.95,
            "{track}"
        );
        // Pixel City sees the beats and one accent per section start.
        assert_eq!(num(&track, &["pixel_city", "events", "beat"]), Some(200.0));
        assert_eq!(num(&track, &["pixel_city", "events", "accent"]), Some(3.0));
        // The default effects play a few effects a song, never three in a second.
        assert_eq!(
            track["flash_lower_bound"]["strict_over_limit"],
            json!(false),
            "{track}"
        );
    }

    #[test]
    fn a_plan_is_the_same_each_time_for_a_seed() {
        let a = evaluate("a", synthetic(&SECTIONS, 100.0), None, &Setup::default()).unwrap();
        let b = evaluate("a", synthetic(&SECTIONS, 100.0), None, &Setup::default()).unwrap();
        assert_eq!(a, b);
        assert!(a["align"].is_null());
    }

    #[test]
    fn a_song_that_loses_its_beat_changes_level_once() {
        // Beats for the first half only: the beat is followed, then not.
        let analysis = synthetic(&[(0.0, 40.0, 0.5), (40.0, 80.0, 0.5)], 40.0);
        let track = evaluate("lost", analysis, None, &Setup::default()).unwrap();
        let changes = num(&track, &["level", "transitions"]).unwrap();
        assert!(changes >= 1.0, "{track}");
        let dwell = num(&track, &["level", "min_dwell_s"]).unwrap();
        assert!(dwell > 0.0 && dwell <= 40.0, "{track}");
        assert_eq!(track["level"]["share"]["C"], json!(0.0), "{track}");
    }

    #[test]
    fn every_moment_playing_an_effect_is_counted_as_a_flash() {
        // Sections of 4 s, lifting and falling: many moments, each with an effect when the
        // chance is 1.
        let sections: Vec<(f64, f64, f64)> = (0..10)
            .map(|i| {
                (
                    f64::from(i) * 4.0,
                    f64::from(i + 1) * 4.0,
                    if i % 2 == 0 { 0.2 } else { 0.9 },
                )
            })
            .collect();
        let setup = Setup {
            effects: "always".to_string(),
            chances: Chances::every(1.0),
            ..Setup::default()
        };
        let track = evaluate("busy", synthetic(&sections, 40.0), None, &setup).unwrap();
        let effects = num(&track, &["moments_with_effect"]).unwrap();
        assert!(effects >= 1.0, "{track}");
        assert!(num(&track, &["flash_lower_bound", "strict_total"]).unwrap() <= effects + 10.0);
        assert!(
            num(&track, &["flash_lower_bound", "worst_total"]).unwrap()
                >= num(&track, &["flash_lower_bound", "strict_total"]).unwrap()
        );
    }

    #[test]
    fn the_markdown_lists_a_cell_and_the_tracks_over_the_limit() {
        let track = evaluate(
            "steady",
            synthetic(&SECTIONS, 100.0),
            None,
            &Setup::default(),
        )
        .unwrap();
        let mut over = track.clone();
        over["flash_lower_bound"]["strict_over_limit"] = json!(true);
        over["track"] = json!("flashy");
        let mut cells = BTreeMap::new();
        cells.insert("c".to_string(), vec![track, over]);
        let md = markdown(&Setup::default(), &cells);
        assert!(
            md.contains("## Cell: c (2 tracks)") && md.contains("**mean**"),
            "{md}"
        );
        assert!(md.contains("- flashy (c)"), "{md}");
        assert!(!md.contains("- steady"), "{md}");
    }

    #[test]
    fn it_refuses_what_it_does_not_know() {
        let args = |list: &[&str]| parse_args(list.iter().map(ToString::to_string));
        assert!(args(&[]).is_err());
        assert!(args(&["a.json", "--effects", "lots"]).is_err());
        assert!(args(&["a.json", "--nope"]).is_err());
        assert!(args(&["a.json", "--seed"]).is_err());
        let options = args(&["a.json", "--seed", "7", "--effects", "more"]).unwrap();
        assert_eq!((options.setup.seed, options.charts.len()), (7, 1));
        assert!(
            evaluate(
                "x",
                synthetic(&SECTIONS, 100.0),
                None,
                &Setup {
                    scene: "Nope".into(),
                    ..Setup::default()
                }
            )
            .is_err()
        );
    }

    /// A fresh directory for a test.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("plan_eval-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn series_files_keep_every_bit() {
        let dir = scratch("series");
        let path = dir.join("a.bin");
        let series = vec![
            ("tempo", vec![120.0, f32::NAN, 121.5]),
            ("hit", vec![0.0, 0.25, 1.0]),
        ];
        write_series(&path, &series).unwrap();
        let back = read_series(&path).unwrap();
        for (name, values) in &series {
            let got = &back[*name];
            assert!(
                values
                    .iter()
                    .zip(got)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
        }
        fs::write(&path, b"nope").unwrap();
        assert!(read_series(&path).is_err());
    }

    #[test]
    fn two_series_are_the_same_or_differ_by_a_relative_amount() {
        let a = [100.0, 200.0, f32::NAN];
        assert_eq!(series_difference(&a, &a), None);
        let b = [100.0, 210.0, f32::NAN];
        let d = series_difference(&a, &b).unwrap();
        assert!((d - 10.0 / 210.0).abs() < 1e-9, "{d}");
        // A value where the other has none, and a different length, are not a small difference.
        assert_eq!(
            series_difference(&a, &[100.0, 200.0, 1.0]),
            Some(f64::INFINITY)
        );
        assert_eq!(series_difference(&a, &a[..2]), Some(f64::INFINITY));
    }

    #[test]
    fn the_ks_distance_is_0_for_the_same_values_and_1_for_apart_ones() {
        let a = [0.1, 0.2, 0.3, f32::NAN];
        assert_eq!(ks_distance(&a, &a), Some(0.0));
        assert_eq!(ks_distance(&[0.0, 0.1], &[0.9, 1.0]), Some(1.0));
        let d = ks_distance(&[0.0, 1.0], &[0.0, 0.0, 1.0, 1.0]).unwrap();
        assert!(d.abs() < 1e-12, "{d}");
        assert!(
            (ks_distance(&[1.0, 2.0, 3.0, 4.0], &[3.0, 4.0, 5.0, 6.0]).unwrap() - 0.5).abs()
                < 1e-12
        );
        assert_eq!(ks_distance(&[], &a), None);
    }

    #[test]
    fn a_distribution_has_the_quantiles_of_the_values_that_are_there() {
        let values: Vec<f32> = (0..=100).map(|i| i as f32).chain([f32::NAN]).collect();
        let d = distribution(&values);
        assert_eq!(
            (
                d["min"].as_f64(),
                d["p50"].as_f64(),
                d["p90"].as_f64(),
                d["p99"].as_f64(),
                d["mean"].as_f64()
            ),
            (Some(0.0), Some(50.0), Some(90.0), Some(99.0), Some(50.0))
        );
        assert!(distribution(&[f32::NAN])["p50"].is_null());
    }

    #[test]
    fn truth_is_read_from_the_files_of_the_datasets() {
        let beats = Truth::from_beats("# note\n0.5 2\n1.5 3\n2.5 1\n3.5\n");
        assert_eq!(beats.beats.as_deref(), Some(&[0.5, 1.5, 2.5, 3.5][..]));
        assert_eq!(beats.downbeats.as_deref(), Some(&[2.5][..]));
        // A chord (notes within 30 ms) is one onset, at its mean.
        let onsets =
            Truth::from_onsets_csv("Start;Duration;Pitch\n1.000;1;60\n1.020;1;64\n2.000;1;60\n");
        assert_eq!(onsets.onsets.as_deref(), Some(&[1.01, 2.0][..]));
        let corpus = Truth::from_corpus(
            r#"{"beats": [{"t": 1.0, "pos": 0}, {"t": 2.0, "pos": 1}], "sections": [{"start": 0}, {"start": 30.5}]}"#,
        )
        .unwrap();
        assert_eq!(corpus.downbeats.as_deref(), Some(&[1.0][..]));
        assert_eq!(corpus.sections.as_deref(), Some(&[0.0, 30.5][..]));
        // Free-rhythm piano has no beats: nothing is scored against them.
        assert!(
            Truth::from_corpus(r#"{"beats": [], "sections": []}"#)
                .unwrap()
                .beats
                .is_none()
        );
    }

    #[test]
    fn the_bootstrap_is_the_same_each_time_and_round_up_is_a_ceiling() {
        let values = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let (lo, hi) = mean_ci(&values, "k").unwrap();
        assert_eq!(mean_ci(&values, "k"), Some((lo, hi)));
        assert!(lo < 3.5 && 3.5 < hi && lo > 1.0 && hi < 6.0, "{lo} {hi}");
        assert_eq!(mean_ci(&[], "k"), None);
        assert!((round_up(0.0123, 0.005, 0.01) - 0.015).abs() < 1e-12);
        assert!((round_up(0.015, 0.005, 0.01) - 0.015).abs() < 1e-12);
        assert!((round_up(0.001, 0.005, 0.01) - 0.01).abs() < 1e-12);
    }

    #[test]
    fn a_hit_is_the_step_it_was_heard_in() {
        let chart = Chart::from_analysis(synthetic(&SECTIONS, 100.0));
        let (plan, _) = plan_builtin(&chart, "Armillary", 1, Chances::default()).unwrap();
        assert!(
            (198..=200).contains(&plan.hits.len()),
            "{}",
            plan.hits.len()
        );
        assert!(plan.hits.windows(2).all(|w| w[0] <= w[1]));
        // On the 1/60 s grid of the steps, and within a step of a beat (every 0.5 s).
        for &t in &plan.hits {
            let steps = t * 60.0;
            assert!((steps - steps.round()).abs() < 1e-6, "{t}");
            let off = (t / 0.5 - (t / 0.5).round()).abs() * 0.5;
            assert!(off < 1.5 / 60.0, "{t}");
        }
    }

    /// Run `plan_eval` over synthetic charts in a track list, as a run of the tool does.
    fn run_in(
        dir: &Path,
        out: &str,
        charts: &[(&str, chart_analyzer::Chart)],
        seeds: &str,
    ) -> PathBuf {
        let chart_dir = dir.join(format!("{out}-charts"));
        fs::create_dir_all(&chart_dir).unwrap();
        let mut tracks = String::new();
        for (audio, chart) in charts {
            let key = format!("{:016x}", fnv1a(audio.as_bytes()));
            fs::write(
                chart_dir.join(format!("{key}.json")),
                serde_json::to_string(chart).unwrap(),
            )
            .unwrap();
            tracks += &format!(
                "{}\n",
                json!({"audio": audio, "cell": "c", "dataset": "t", "split": "dev", "drums": "unknown"})
            );
        }
        let list = dir.join("tracks.jsonl");
        fs::write(&list, tracks).unwrap();
        let out = dir.join(out);
        let args = |list: &[&str]| list.iter().map(ToString::to_string).collect::<Vec<_>>();
        let mut options = parse_args(args(&[
            "--split",
            "dev",
            "--tracks",
            list.to_str().unwrap(),
            "--charts",
            chart_dir.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--seeds",
            seeds,
            "--workers",
            "2",
            "--summary-only",
        ]))
        .unwrap();
        options.test_pinned = Some(guard::Pinned::of_dev_tracks(
            &charts.iter().map(|c| c.0).collect::<Vec<_>>(),
        ));
        run(&options).unwrap();
        out
    }

    #[test]
    fn strict_compare_holds_a_run_to_the_byte_and_a_command_reads_dev_only() {
        let dir = scratch("strict");
        let charts = [("/a/steady.wav", synthetic(&SECTIONS, 100.0))];
        let base = run_in(&dir, "base", &charts, "1");
        // The kept series name the event columns of the signals.
        let key = format!("{:016x}", fnv1a(b"/a/steady.wav"));
        let kept = read_series(&base.join("series").join(format!("{key}.bin"))).unwrap();
        for name in ["hits", "impacts", "notes"] {
            assert!(kept.contains_key(name), "{name}");
        }
        // The same run again is equal to the byte.
        let again = run_in(&dir, "again", &charts, "1");
        assert!(
            strict_compare(&base, &again)
                .unwrap()
                .starts_with("STRICT PASS")
        );
        // A run with another chart is not; neither is one byte of a series file.
        let other = run_in(
            &dir,
            "other",
            &[("/a/steady.wav", synthetic(&SECTIONS, 140.0))],
            "1",
        );
        assert!(strict_compare(&base, &other).is_err());
        let file = again.join("series").join(format!("{key}.bin"));
        let mut bytes = fs::read(&file).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        fs::write(&file, bytes).unwrap();
        let e = strict_compare(&base, &again).unwrap_err().to_string();
        assert!(e.contains("series files differ"), "{e}");
        // The identity a run writes is the pinned one, never another split.
        assert!(require_dev(Some("dev")).is_ok());
        assert_eq!(require_dev(Some("test")).is_ok(), guard::test_allowed());
        for split in [None, Some("excluded"), Some("all")] {
            assert!(require_dev(split).is_err(), "{split:?}");
        }
    }

    #[test]
    fn strict_compare_refuses_empty_runs_missing_series_and_missing_columns() {
        let dir = scratch("strict-gaps");
        let charts = [("/a/steady.wav", synthetic(&SECTIONS, 100.0))];
        let base = run_in(&dir, "base", &charts, "1");
        let key = format!("{:016x}", fnv1a(b"/a/steady.wav"));
        let series = |run: &Path| run.join("series").join(format!("{key}.bin"));
        // A copy of the run is equal.
        let copy = |name: &str| {
            let to = dir.join(name);
            fs::create_dir_all(to.join("series")).unwrap();
            fs::copy(base.join("plan.jsonl"), to.join("plan.jsonl")).unwrap();
            fs::copy(series(&base), series(&to)).unwrap();
            to
        };
        let (x, y) = (copy("x"), copy("y"));
        assert!(strict_compare(&x, &y).is_ok());
        // No row on either side: nothing was compared.
        let (e1, e2) = (dir.join("e1"), dir.join("e2"));
        for d in [&e1, &e2] {
            fs::create_dir_all(d).unwrap();
            fs::write(d.join("plan.jsonl"), "").unwrap();
        }
        let e = strict_compare(&e1, &e2).unwrap_err().to_string();
        assert!(e.contains("no rows"), "{e}");
        // The series file is missing on both sides: equal by absence, and refused.
        fs::remove_file(series(&x)).unwrap();
        fs::remove_file(series(&y)).unwrap();
        let e = strict_compare(&x, &y).unwrap_err().to_string();
        assert!(e.contains("series file is missing"), "{e}");
        // Missing on one side only, and unreadable on both.
        let z = copy("z");
        assert!(strict_compare(&x, &z).is_err());
        fs::write(series(&x), b"garbage").unwrap();
        fs::write(series(&y), b"garbage").unwrap();
        let e = strict_compare(&x, &y).unwrap_err().to_string();
        assert!(e.contains("unreadable"), "{e}");
        // The same file without one of the kept columns, on both sides.
        let kept = read_series(&series(&base)).unwrap();
        let fewer: Vec<(&str, Vec<f32>)> = KEPT
            .iter()
            .filter(|c| **c != "notes")
            .map(|c| (*c, kept[*c].clone()))
            .collect();
        write_series(&series(&x), &fewer).unwrap();
        write_series(&series(&y), &fewer).unwrap();
        let e = strict_compare(&x, &y).unwrap_err().to_string();
        assert!(e.contains("lacks the columns notes"), "{e}");
    }

    #[test]
    fn a_track_list_with_a_row_of_another_split_is_an_error() {
        let dir = scratch("nondev");
        let chart_dir = dir.join("charts");
        fs::create_dir_all(&chart_dir).unwrap();
        let list = dir.join("tracks.jsonl");
        let rows = [("/a/one.wav", "dev"), ("/a/two.wav", "test")];
        let text: Vec<String> = rows
            .iter()
            .map(|(a, s)| {
                json!({"audio": a, "cell": "c", "dataset": "t", "split": s, "drums": "unknown"})
                    .to_string()
            })
            .collect();
        fs::write(&list, text.join("\n")).unwrap();
        let args = [
            "--split",
            "dev",
            "--tracks",
            list.to_str().unwrap(),
            "--charts",
            chart_dir.to_str().unwrap(),
            "--out",
            dir.join("out").to_str().unwrap(),
            "--summary-only",
        ]
        .map(String::from);
        let mut options = parse_args(args).unwrap();
        options.test_pinned = Some(guard::Pinned::of_dev_tracks(&["/a/one.wav", "/a/two.wav"]));
        let e = run(&options).unwrap_err().to_string();
        assert!(
            e.contains("/a/two.wav") && e.contains("only dev rows"),
            "{e}"
        );
    }

    #[test]
    fn compare_finds_a_changed_tempo_a_missing_track_and_nothing_in_a_run_against_itself() {
        let dir = scratch("compare");
        let steady = synthetic(&SECTIONS, 100.0);
        let lost = synthetic(&[(0.0, 40.0, 0.5), (40.0, 80.0, 0.5)], 40.0);
        let charts = [
            ("/a/steady.wav", steady.clone()),
            ("/a/lost.wav", lost.clone()),
        ];
        let base = run_in(&dir, "base", &charts, "2");
        let base_charts = dir.join("base-charts");
        for file in ["plan.jsonl", "plan.md"] {
            assert!(base.join(file).exists());
        }
        assert_eq!(fs::read_dir(base.join("series")).unwrap().count(), 2);
        // The summary has the tables of all tracks and of each split there is.
        let md = fs::read_to_string(base.join("plan.md")).unwrap();
        assert!(
            md.contains("## Subset: all (2 tracks)") && md.contains("## Subset: dev (2 tracks)"),
            "{md}"
        );
        assert!(
            !md.contains("## Subset: test") && md.contains("### Flash lower bounds"),
            "{md}"
        );
        // A row has the place of its track, the exact hit count and the numbers by seed.
        let rows = load_run(&base).unwrap();
        let row = &rows[&format!("{:016x}", fnv1a(b"/a/steady.wav"))];
        assert_eq!(
            (row["cell"].as_str(), row["split"].as_str()),
            (Some("c"), Some("dev"))
        );
        assert_eq!(row["seeds"]["n"], json!(2));
        assert_eq!(
            row["seeds"]["values"]["cuts_per_min"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert!(num(row, &["hits_max_per_s"]).unwrap() >= 2.0);

        let same = compare_runs(&base, &base, None, (&base_charts, &base_charts)).unwrap();
        assert_eq!(
            (same.missing, same.tempo_fails, same.beat_fails),
            (0, 0, 0),
            "{}",
            same.md
        );

        // Two tracks in a new run against the same charts, so the grid's bpm is unchanged. The
        // `beat_tempo` of one moved and the other's did not: the first fails the gate.
        let moved = dir.join("moved");
        fs::create_dir_all(moved.join("series")).unwrap();
        for file in ["plan.jsonl", "plan.md"] {
            fs::copy(base.join(file), moved.join(file)).unwrap();
        }
        let steady_key = format!("{:016x}", fnv1a(b"/a/steady.wav"));
        for entry in fs::read_dir(base.join("series")).unwrap() {
            let path = entry.unwrap().path();
            let mut series = read_series(&path).unwrap();
            if path.file_stem().unwrap().to_str() == Some(steady_key.as_str()) {
                series.get_mut("beat_tempo").unwrap()[40] += 1.0;
            }
            let kept: Vec<(&str, Vec<f32>)> = series
                .iter()
                .map(|(k, v)| (k.as_str(), v.clone()))
                .collect();
            write_series(&moved.join("series").join(path.file_name().unwrap()), &kept).unwrap();
        }
        let failed = compare_runs(&base, &moved, None, (&base_charts, &base_charts)).unwrap();
        assert_eq!(
            (failed.tempo_fails, failed.beat_fails),
            (0, 1),
            "{}",
            failed.md
        );
        assert!(failed.md.contains(&steady_key), "{}", failed.md);
        // The gate itself: only a grid that did not change is held to an identical series.
        assert!(beat_tempo_gate(true, None));
        assert!(!beat_tempo_gate(true, Some(0.01)));
        assert!(!beat_tempo_gate(true, Some(f64::INFINITY)));
        assert!(beat_tempo_gate(false, Some(0.2)));
        assert!(same.md.contains("| c | 2 | 2/2 | 0/0 |"), "{}", same.md);
        // The beat's tempo is told too: identical in a run against itself.
        assert!(
            same.md.contains("identical in 2 of 2 tracks with the grid beats unchanged, and in 2 of 2 tracks in all"),
            "{}",
            same.md
        );

        // A chart with a slower beat: the grid changed and the tempo is not an octave of the base's.
        let mut changed = steady.clone();
        changed.beats.iter_mut().for_each(|b| b.t *= 1.25);
        let new = run_in(
            &dir,
            "new",
            &[("/a/steady.wav", changed), ("/a/lost.wav", lost.clone())],
            "1",
        );
        let new_charts = dir.join("new-charts");
        let found = compare_runs(&base, &new, None, (&base_charts, &new_charts)).unwrap();
        assert_eq!((found.missing, found.tempo_fails), (0, 1), "{}", found.md);
        // The grid moved, so its `beat_tempo` follows it and is reported, not gated.
        assert_eq!(found.beat_fails, 0, "{}", found.md);
        assert!(
            found.md.contains("Grid beats changed: 1 tracks"),
            "{}",
            found.md
        );

        // The slow grid with the motion following it (owner 2026-12-09): the grid's tempo is half
        // the base's and `tempo` is the new `beat_tempo`. The gate holds and says why.
        let mut slow = steady.clone();
        slow.beats.iter_mut().for_each(|b| b.t *= 2.0);
        let octave = run_in(
            &dir,
            "octave",
            &[
                ("/a/steady.wav", slow.clone()),
                ("/a/lost.wav", lost.clone()),
            ],
            "1",
        );
        let octave_charts = dir.join("octave-charts");
        let held = compare_runs(&base, &octave, None, (&base_charts, &octave_charts)).unwrap();
        assert_eq!((held.tempo_fails, held.beat_fails), (0, 0), "{}", held.md);
        assert!(
            held.md
                .contains("motion follows the slow grid (owner 2026-12-09)"),
            "{}",
            held.md
        );
        // Twice the tempo is an octave of the base's too, but it is not the slow grid: the motion
        // octave was not set, and the gate fails and says it matched only at an octave.
        let mut fast = steady.clone();
        fast.beats.iter_mut().for_each(|b| b.t *= 0.5);
        let faster = run_in(
            &dir,
            "faster",
            &[("/a/steady.wav", fast), ("/a/lost.wav", lost.clone())],
            "1",
        );
        let faster_charts = dir.join("faster-charts");
        let held = compare_runs(&base, &faster, None, (&base_charts, &faster_charts)).unwrap();
        assert_eq!(held.tempo_fails, 1, "{}", held.md);
        assert!(
            held.md.contains("1 more match only at an octave"),
            "{}",
            held.md
        );
        // The slow grid with the older motion octave of 1 keeps the base's tempo: the gate holds,
        // and it is not reported as following the grid.
        slow.tempo.motion_octave = 1;
        let kept = run_in(
            &dir,
            "kept",
            &[("/a/steady.wav", slow), ("/a/lost.wav", lost.clone())],
            "1",
        );
        let kept_charts = dir.join("kept-charts");
        let held = compare_runs(&base, &kept, None, (&base_charts, &kept_charts)).unwrap();
        assert_eq!((held.tempo_fails, held.beat_fails), (0, 0), "{}", held.md);
        assert!(
            held.md
                .contains("0 track(s) in all hold because the motion follows the slow grid"),
            "{}",
            held.md
        );

        // The same grid, the base with the older motion octave of 1 and the new with 0: the motion
        // follows the grid (owner 2026-12-09), so the gate holds and the track is reported. The
        // other way round (a motion octave newly set to 1) is not, and fails.
        let mut doubled = steady.clone();
        doubled.tempo.motion_octave = 1;
        let old = run_in(
            &dir,
            "old",
            &[
                ("/a/steady.wav", doubled.clone()),
                ("/a/lost.wav", lost.clone()),
            ],
            "1",
        );
        let old_charts = dir.join("old-charts");
        let held = compare_runs(&old, &base, None, (&old_charts, &base_charts)).unwrap();
        assert_eq!((held.tempo_fails, held.beat_fails), (0, 0), "{}", held.md);
        assert!(
            held.md
                .contains("1 track(s) in all hold because the motion follows the slow grid"),
            "{}",
            held.md
        );
        let key = format!("{:016x}", fnv1a(b"/a/steady.wav"));
        assert!(
            held.md
                .contains(&format!("- {key} (c): motion follows the slow grid")),
            "{}",
            held.md
        );
        let held = compare_runs(&base, &old, None, (&base_charts, &old_charts)).unwrap();
        assert_eq!(held.tempo_fails, 1, "{}", held.md);

        // A track that is not in the new run is a failure; a split with no pair is an error.
        let only = run_in(&dir, "only", &[("/a/steady.wav", steady)], "1");
        let only_charts = dir.join("only-charts");
        let gone = compare_runs(&base, &only, None, (&base_charts, &only_charts)).unwrap();
        assert_eq!(gone.missing, 1, "{}", gone.md);
        assert!(gone.md.contains("lost"), "{}", gone.md);
        assert!(compare_runs(&base, &only, Some("test"), (&base_charts, &only_charts)).is_err());
    }

    #[test]
    fn a_split_is_dev_test_or_excluded() {
        for ok in ["dev", "test", "excluded"] {
            assert_eq!(check_split(ok.to_string()).unwrap(), ok);
        }
        assert!(check_split("tset".to_string()).is_err());
        assert!(check_split(String::new()).is_err());
        let args = |list: &[&str]| list.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert!(compare_command(args(&["a", "b", "--split", "all"])).is_err());
        assert!(tolerances_command(args(&["a", "--split", "dve"])).is_err());
        assert!(parse_args(args(&["x.json", "--split", "all"])).is_err());
    }

    #[test]
    fn a_test_read_of_a_run_without_the_test_identity_is_refused() {
        let args = |list: &[&str]| list.iter().map(ToString::to_string).collect::<Vec<_>>();
        let dir = scratch("test-identity");
        let good = json!({
            "split": "test",
            "split_sha256": guard::SPLIT_SHA256,
            "manifest_sha256": guard::MANIFEST_SHA256,
        });
        let mut dev = good.clone();
        dev["split"] = json!("dev");
        let mut wrong = good.clone();
        wrong["split_sha256"] = json!("0");
        let mut no_manifest = good.clone();
        no_manifest
            .as_object_mut()
            .unwrap()
            .remove("manifest_sha256");
        let cases = [
            ("none", None),
            ("dev", Some(dev)),
            ("wrong", Some(wrong)),
            ("no-manifest", Some(no_manifest)),
        ];
        for (name, meta) in cases {
            let run = dir.join(name);
            fs::create_dir_all(&run).unwrap();
            if let Some(meta) = meta {
                fs::write(run.join("plan.meta.json"), meta.to_string()).unwrap();
            }
            let r = run.to_str().unwrap();
            assert!(
                tolerances_command(args(&[r, "--split", "test"])).is_err(),
                "{name}"
            );
            let both = args(&[
                r,
                r,
                "--split",
                "test",
                "--base-charts",
                r,
                "--new-charts",
                r,
            ]);
            assert!(compare_command(both).is_err(), "{name}");
        }
    }

    #[test]
    fn a_tempo_within_four_percent_or_an_octave_passes() {
        let base = [100.0, 120.0, f32::NAN];
        assert_eq!(tempo_within(&base, &base), Some(false));
        assert_eq!(tempo_within(&base, &[103.0, 116.5, f32::NAN]), Some(false));
        assert_eq!(tempo_within(&base, &[50.0, 120.0, f32::NAN]), Some(true));
        assert_eq!(tempo_within(&base, &[200.0, 240.0, f32::NAN]), Some(true));
        assert_eq!(tempo_within(&base, &[110.0, 120.0, f32::NAN]), None);
        assert_eq!(tempo_within(&base, &[100.0, 120.0, 1.0]), None);
        assert_eq!(tempo_within(&base, &[0.0, 120.0, f32::NAN]), None);
    }

    #[test]
    fn a_rolled_chord_is_one_onset_at_its_mean() {
        // Whichever note came first: notes within 30 ms of the one before are one onset.
        let csv = "Start;Duration;Pitch\n0.831;1;60\n0.799;1;64\n0.827;1;67\n2.000;1;60\n";
        let onsets = Truth::from_onsets_csv(csv).onsets.unwrap();
        assert_eq!(onsets.len(), 2);
        assert!((onsets[0] - 0.819).abs() < 1e-9, "{onsets:?}");
        assert_eq!(onsets[1], 2.0);
        // Single linkage keeps a long roll whole, however far its ends are apart.
        let roll = "Start;D\n1.00;1\n1.025;1\n1.05;1\n1.075;1\n";
        assert_eq!(Truth::from_onsets_csv(roll).onsets.unwrap().len(), 1);
    }

    #[test]
    fn the_tolerances_say_a_seed_changes_nothing_here() {
        let dir = scratch("tolerance");
        let charts: Vec<(String, chart_analyzer::Chart)> = (0..4)
            .map(|i| {
                (
                    format!("/a/{i}.wav"),
                    synthetic(&SECTIONS, 100.0 - f64::from(i) * 10.0),
                )
            })
            .collect();
        let refs: Vec<(&str, chart_analyzer::Chart)> = charts
            .iter()
            .map(|(a, c)| (a.as_str(), c.clone()))
            .collect();
        let run = run_in(&dir, "run", &refs, "2");
        let table = tolerances_markdown(&load_run(&run).unwrap().into_values().collect::<Vec<_>>());
        assert!(
            table.contains("| c | 4 | cuts/min |") && table.contains("0 (the same for every seed)"),
            "{table}"
        );
    }

    fn identity(scene: &str, mode: &str, splits: &[&str]) -> Value {
        json!({"scene": scene, "prior_mode": mode, "splits": splits, "config_hash": "0"})
    }

    #[test]
    fn runs_of_another_scene_or_split_are_refused_and_a_prior_mode_may_differ() {
        let base = identity("Armillary", "none", &["dev"]);
        let line = check_identities(
            Some(&base),
            Some(&identity("Armillary", "full", &["dev"])),
            None,
        )
        .unwrap();
        assert!(line.contains("base none / new full"), "{line}");
        assert!(
            check_identities(
                Some(&base),
                Some(&identity("Aquarium", "none", &["dev"])),
                None
            )
            .is_err()
        );
        assert!(
            check_identities(
                Some(&base),
                Some(&identity("Armillary", "none", &["test"])),
                None
            )
            .is_err()
        );
        // A run with no identity (made before it was written) is compared, with a note.
        assert!(
            check_identities(None, Some(&base), None)
                .unwrap()
                .contains("not recorded")
        );
    }

    #[test]
    fn a_run_with_a_track_twice_or_two_prior_modes_has_no_identity() {
        let options = parse_args(["a.json".to_string()]).unwrap();
        let item = |key: &str, mode: &str| Item {
            key: key.into(),
            audio: String::new(),
            truth: TruthSource::None,
            name: key.into(),
            chart: PathBuf::from("a.json"),
            cell: "c".into(),
            split: "dev".into(),
            dataset: String::new(),
            drums: String::new(),
            prior_mode: mode.into(),
        };
        let ok = run_identity(&[item("a", "none"), item("b", "none")], &options).unwrap();
        assert_eq!(ok["prior_mode"], "none");
        assert_eq!(ok["splits"], json!(["dev"]));
        assert!(run_identity(&[item("a", "none"), item("a", "none")], &options).is_err());
        assert!(run_identity(&[item("a", "none"), item("b", "full")], &options).is_err());
        // Tracks with a prior and tracks of none read are one `--priors` run.
        let mixed = run_identity(&[item("a", "some"), item("b", "absent")], &options).unwrap();
        assert_eq!(mixed["priors"], "absent+some");
        assert!(run_identity(&[item("a", "none"), item("b", "some")], &options).is_err());
        assert!(run_identity(&[item("a", "absent"), item("b", "none")], &options).is_err());
    }

    #[test]
    fn a_run_with_a_key_twice_is_refused() {
        let dir = std::env::temp_dir().join(format!("plan_eval_dup_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("plan.jsonl"),
            "{\"key\":\"a\"}\n{\"key\":\"b\"}\n{\"key\":\"a\"}\n",
        )
        .unwrap();
        let err = load_run(&dir).unwrap_err().to_string();
        fs::write(dir.join("plan.jsonl"), "{\"key\":\"a\"}\n{\"key\":\"b\"}\n").unwrap();
        let ok = load_run(&dir).unwrap();
        fs::remove_dir_all(&dir).ok();
        assert!(err.contains("twice"), "{err}");
        assert_eq!(ok.len(), 2);
    }

    #[test]
    fn an_empty_missing_or_not_a_number_series_fails_the_hard_checks() {
        let song = json!({"sections": 3, "lra": 6.0});
        let plan = SongPlan::default();
        let ok = vec![0.0f32; 400];
        let dynamics = vec![0.52f32; 400];
        let check = |b: Option<&[f32]>, d: Option<&[f32]>| {
            signals_of_phase_4(&song, &plan, b, d, Some(&ok), 1.0)
        };
        let good = check(Some(&ok), Some(&dynamics));
        assert_eq!(good["build"]["in_unit"], true);
        assert_eq!(good["dynamics"]["in_unit"], true);
        // Missing and empty series fail.
        assert_eq!(check(None, Some(&dynamics))["build"]["in_unit"], false);
        assert_eq!(check(Some(&[]), Some(&dynamics))["build"]["in_unit"], false);
        let none = check(Some(&ok), None);
        assert_eq!(none["dynamics"]["in_unit"], false);
        assert_eq!(none["dynamics"]["matches_lra"], false);
        assert_eq!(none["dynamics"]["steady_after_5s"], false);
        // One sample that is not a number fails, in either series.
        let mut nan = ok.clone();
        nan[7] = f32::NAN;
        assert_eq!(
            check(Some(&nan), Some(&dynamics))["build"]["in_unit"],
            false
        );
        let mut dnan = dynamics.clone();
        dnan[300] = f32::NAN;
        assert_eq!(check(Some(&ok), Some(&dnan))["dynamics"]["in_unit"], false);
        // All of it NaN: nothing to check after 5 s on a long song.
        let all_nan = vec![f32::NAN; 400];
        let bad = check(Some(&ok), Some(&all_nan));
        assert_eq!(bad["dynamics"]["matches_lra"], false);
    }

    #[test]
    fn a_ramp_of_build_ends_where_it_falls_and_is_told_apart_by_its_cue() {
        // Buckets of 1/20 s. A ramp, a fall in two steps (counted once), the cue a bucket later.
        let mut build = vec![0.0f32; 400];
        let mut cues = vec![0.0f32; 400];
        for (k, i) in (100..130).enumerate() {
            build[i] = 0.02 * (k + 1) as f32;
        }
        build[130] = 0.3;
        let r = ramps_and_cues(&build, &cues);
        assert_eq!((r.ends.len(), r.on_cue, r.unexplained), (1, 0, 1), "{r:?}");
        assert_eq!(r.ends, [129]);
        cues[131] = 1.0;
        let r = ramps_and_cues(&build, &cues);
        assert_eq!((r.on_cue, r.gap_held, r.unexplained), (1, 0, 0), "{r:?}");
        // A cue three seconds before the end of the ramp that no cue follows: it was held back.
        cues[131] = 0.0;
        cues[129 - 60] = 1.0;
        let r = ramps_and_cues(&build, &cues);
        assert_eq!((r.on_cue, r.gap_held, r.unexplained), (0, 1, 0), "{r:?}");
        // Two ramps, the second starting where the first falls: two ends.
        let mut build = vec![0.0f32; 400];
        for (k, i) in (10..40).enumerate() {
            build[i] = 0.03 * (k + 1) as f32;
        }
        for (k, i) in (40..70).enumerate() {
            build[i] = 0.03 * (k + 1) as f32;
        }
        let r = ramps_and_cues(&build, &vec![0.0; 400]);
        assert_eq!(r.ends, [39, 69]);
        // NaN is 0, and a series with no ramp has none.
        assert!(ramps_and_cues(&[f32::NAN; 10], &[]).ends.is_empty());
        assert!(ramps_and_cues(&[], &[]).ends.is_empty());
    }

    #[test]
    fn stats_refuses_a_split_that_is_not_the_pinned_one() {
        let dir = std::env::temp_dir().join(format!("plan_eval_stats_{}", std::process::id()));
        fs::create_dir_all(dir.join("charts")).unwrap();
        let rows = ["/a/one.wav", "/a/two.wav"];
        let mut tracks = String::new();
        for (i, audio) in rows.iter().enumerate() {
            let key = format!("{:016x}", fnv1a(audio.as_bytes()));
            fs::write(
                dir.join("charts").join(format!("{key}.json")),
                format!("{{\"lra\": {}}}", 4 + 2 * i),
            )
            .unwrap();
            tracks += &format!("{{\"audio\": \"{audio}\", \"split\": \"dev\"}}\n");
        }
        fs::write(dir.join("tracks.jsonl"), tracks).unwrap();
        fs::write(
            dir.join("split.json"),
            r#"{"assignments": {"/a/one.wav": "dev", "/a/two.wav": "dev", "/a/three.wav": "test"}}"#,
        )
        .unwrap();
        let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
        let args = |extra: &[&str]| -> Vec<String> {
            let mut all: Vec<String> = [
                "--field".to_string(),
                "lra".to_string(),
                "--tracks".to_string(),
                path("tracks.jsonl"),
                "--charts".to_string(),
                path("charts"),
                "--md".to_string(),
                path("out.md"),
            ]
            .into();
            all.extend(extra.iter().map(|s| s.to_string()));
            all
        };
        let split = dir.join("split.json");
        let split = split.to_str().unwrap();
        stats_command(args(&["--split-file", split, "--expect", "2"])).unwrap();
        let out = fs::read_to_string(dir.join("out.md")).unwrap();
        assert!(out.contains("n = 2") && out.contains("median 5\n"), "{out}");
        // Another count, another set of tracks, another field: refused.
        assert!(stats_command(args(&["--expect", "864"])).is_err());
        fs::write(
            split,
            r#"{"assignments": {"/a/one.wav": "dev", "/a/two.wav": "test"}}"#,
        )
        .unwrap();
        assert!(stats_command(args(&["--split-file", split])).is_err());
        let mut field = args(&[]);
        field[1] = "bpm".to_string();
        assert!(stats_command(field).is_err());
        fs::remove_dir_all(&dir).ok();
    }
}
