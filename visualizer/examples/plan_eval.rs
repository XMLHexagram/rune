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
//! - flashes per second against the limit of WCAG 2.3.1 (see [`flash_events`] for what counts);
//! - the events Pixel City reads from `Chart::events_in` over the song.
//!
//! Options:
//!
//! - `--seed N`: the seed every plan is made with (default 1). The app seeds each song by a hash
//!   of its path; one seed for all makes a run the same each time.
//! - `--scene NAME`: the built-in scene to plan in (default `Armillary`, which lists every
//!   effect, so it is the one that flashes most).
//! - `--effects default|more|always`: the chance a moment plays an effect: the user's default
//!   (40 % strong, 15 % medium), the "more" setting, or every moment.
//! - `--cells FILE`: lines `NAME CELL`; `NAME` is a file stem, or a stem prefix ending in `*`
//!   (the longest match wins). A chart without a line is in the cell of its folder's name.
//! - `--truth-dir DIR`: `DIR/STEM.json` holds `{"beats": [s...], "onsets": [s...], "sections":
//!   [s...]}`, each list optional.
//! - `--jsonl PATH`: one JSON object per track. `--md PATH`: the summary per cell (default:
//!   standard output).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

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
            onsets: list("onsets"),
            sections: list("sections"),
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
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            scene: "Armillary".to_string(),
            seed: 1,
            effects: "default".to_string(),
            chances: EffectLevel::Default.chances(),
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

/// The times of the events of a count column: each bucket's events at the middle of the bucket,
/// which is within half a bucket (25 ms) of when they happened.
fn event_times(counts: &[f32]) -> Vec<f64> {
    let rate = f64::from(LAB_RATE);
    counts
        .iter()
        .enumerate()
        .flat_map(|(bucket, &count)| {
            let n = if count.is_finite() && count > 0.0 {
                count.round() as usize
            } else {
                0
            };
            std::iter::repeat_n((bucket as f64 + 0.5) / rate, n)
        })
        .collect()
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

/// Every metric of one song, as the JSON the track's line is made of.
fn evaluate(
    name: &str,
    analysis: chart_analyzer::Chart,
    truth: Option<&Truth>,
    setup: &Setup,
) -> Result<Value> {
    let (loudness, hop) = (analysis.curves.loudness.clone(), analysis.curves.hop);
    let chart = Chart::from_analysis(analysis);
    let (plan, columns) = plan_builtin(&chart, &setup.scene, setup.seed, setup.chances)?;
    let series = plan.series.as_ref().context("the plan has no series")?;
    let minutes = plan.length / 60.0;
    let per_minute = |n: usize| (minutes > 0.0).then(|| n as f64 / minutes);
    let col = |id: &str| column(series, &columns, id);

    // Hits come from the series: the plan keeps no time of its own for them.
    let hit_times = col("hits").map(event_times).unwrap_or_default();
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

    let (strict, worst) = flash_events(&plan);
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

    Ok(json!({
        "track": name,
        "scene": plan.scene,
        "seed": setup.seed,
        "effects": setup.effects,
        "length_s": round(plan.length),
        "hits": hit_times.len(),
        "hits_per_min": opt(per_minute(hit_times.len())),
        "cuts": cut_times.len(),
        "cuts_per_min": opt(per_minute(cut_times.len())),
        "moments_strong": strong_times.len(),
        "moments_strong_per_min": opt(per_minute(strong_times.len())),
        "moments_medium_per_min": opt(per_minute(moment_times.len() - strong_times.len())),
        "moments_with_effect": plan.moments.iter().filter(|m| m.effect.is_some()).count(),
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
        "flashes": {
            "limit": FLASH_LIMIT,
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
    }))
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
        "# Plan evaluation\n\nScene {}, seed {}, effects {}. Flash limit {FLASH_LIMIT} per second (WCAG 2.3.1): \
         `strict` counts the effects that may flash, `worst` adds every hard cut.\n\n",
        setup.scene, setup.seed, setup.effects
    );
    let columns: [(&str, &[&str], usize); 11] = [
        ("hits/min", &["hits_per_min"], 1),
        ("cuts/min", &["cuts_per_min"], 1),
        ("strong/min", &["moments_strong_per_min"], 2),
        ("lvl chg/min", &["level", "transitions_per_min"], 2),
        ("min dwell s", &["level", "min_dwell_s"], 2),
        ("interior", &["level", "min_dwell_interior_s"], 2),
        ("cuts≤1s of chg", &["level", "cuts_within_1s_of_change"], 0),
        ("flash strict", &["flashes", "strict_max_per_s"], 0),
        ("flash worst", &["flashes", "worst_max_per_s"], 0),
        ("r(intensity)", &["corr_loudness", "intensity"], 2),
        ("r(drive)", &["corr_loudness", "drive"], 2),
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
            if track["flashes"]["strict_over_limit"] == json!(true)
                || track["flashes"]["worst_over_limit"] == json!(true)
            {
                over.push(format!(
                    "{name} ({cell}): strict {}, worst {}",
                    track["flashes"]["strict_max_per_s"], track["flashes"]["worst_max_per_s"]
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

struct Options {
    charts: Vec<PathBuf>,
    setup: Setup,
    cells: Vec<(String, String)>,
    truth_dir: Option<PathBuf>,
    jsonl: Option<PathBuf>,
    md: Option<PathBuf>,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Options> {
    let mut options = Options {
        charts: Vec::new(),
        setup: Setup::default(),
        cells: Vec::new(),
        truth_dir: None,
        jsonl: None,
        md: None,
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = |what: &str| args.next().with_context(|| format!("{arg} needs {what}"));
        match arg.as_str() {
            "--seed" => options.setup.seed = value("a number")?.parse().context("--seed")?,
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
            "--jsonl" => options.jsonl = Some(value("a path")?.into()),
            "--md" => options.md = Some(value("a path")?.into()),
            other if other.starts_with("--") => bail!("unknown option {other}"),
            _ => options.charts.push(arg.into()),
        }
    }
    if options.charts.is_empty() {
        bail!(
            "usage: plan_eval [--seed N] [--scene NAME] [--effects default|more|always] [--cells FILE] [--truth-dir DIR] [--jsonl PATH] [--md PATH] CHART.json..."
        );
    }
    Ok(options)
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

fn main() -> Result<()> {
    let options = parse_args(std::env::args().skip(1))?;
    let mut cells: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut lines = String::new();
    for path in &options.charts {
        let name = stem(path);
        let text = fs::read_to_string(path).with_context(|| path.display().to_string())?;
        let analysis: chart_analyzer::Chart = serde_json::from_str(&text)
            .with_context(|| format!("{}: not a chart", path.display()))?;
        let truth = match &options.truth_dir {
            Some(dir) => {
                let file = dir.join(format!("{name}.json"));
                match fs::read_to_string(&file) {
                    Ok(text) => {
                        Some(Truth::parse(&text).with_context(|| file.display().to_string())?)
                    }
                    Err(_) => None,
                }
            }
            None => None,
        };
        let cell = cell_of(&options.cells, &name).unwrap_or_else(|| {
            path.parent()
                .and_then(Path::file_name)
                .map_or_else(|| "none".to_string(), |s| s.to_string_lossy().into_owned())
        });
        let mut track = evaluate(&name, analysis, truth.as_ref(), &options.setup)
            .with_context(|| path.display().to_string())?;
        track["cell"] = json!(cell);
        lines += &format!("{track}\n");
        cells.entry(cell).or_default().push(track);
    }
    if let Some(path) = &options.jsonl {
        fs::write(path, lines).with_context(|| path.display().to_string())?;
    }
    let md = markdown(&options.setup, &cells);
    match &options.md {
        Some(path) => fs::write(path, md).with_context(|| path.display().to_string())?,
        None => print!("{md}"),
    }
    Ok(())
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
    fn events_sit_in_the_middle_of_their_bucket() {
        let times = event_times(&[0.0, 2.0, f32::NAN, 1.0]);
        assert_eq!(times, [0.075, 0.075, 0.175]);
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
            track["flashes"]["strict_over_limit"],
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
        assert!(num(&track, &["flashes", "strict_total"]).unwrap() <= effects + 10.0);
        assert!(
            num(&track, &["flashes", "worst_total"]).unwrap()
                >= num(&track, &["flashes", "strict_total"]).unwrap()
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
        over["flashes"]["strict_over_limit"] = json!(true);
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
}
