//! `aux_eval`: the analyzer on the aux corpus (Wave C C0), one row per track.
//!
//! ```text
//! aux_eval run --aux-root DIR --aux-split FILE --aux-manifest FILE --manifest FILE --out DIR
//!              [--split aux-dev] [--dataset D]... [--workers N] [--limit N] [--resume]
//! aux_eval summarize --run DIR
//! aux_eval check-annot --aux-annot FILE --split-file FILE --manifest FILE [--split aux-dev]
//! ```
//!
//! The corpus is read only through `guard.rs` (the aux half: `open_aux`, `check_aux_identity`,
//! `open_aux_annot`): the pinned aux hashes, `"corpus": "aux"`, no track of the frozen manifest, L1
//! only. `--split` is `aux-dev` (the default) and `aux-holdout` only in a build with
//! `final-test-confirm`; `--split dev` and `--split test` are refused (the frozen splits are read by
//! `eval`). Nothing here reads the 888-test split or names one of its tracks.
//!
//! A row has, where the track has the truth:
//!
//! - `beat_f` (70 ms), `acc1` and `acc2` (4 %, against 60 over the median truth beat interval);
//! - `meter_brier` and `meter_logloss`: the chart gives one meter and a confidence, read as the
//!   probability of that meter, the rest spread evenly over the other meters of 2 to 7 beats (the
//!   analyzer's range): a baseline definition, the same for every run that is compared;
//! - `drum_f_kick`, `drum_f_snare`, `drum_f_hat` (the `low`, `mid` and `high` streams, 50 ms) and
//!   `drum_f_union` (all drum classes against the three streams, onsets within 20 ms merged);
//! - `note_f_harmonic` and `note_f_union` (pitched note onsets within 30 ms merged, 50 ms window,
//!   against the `harmonic` stream and against all four streams).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use chart_analyzer::{Chart, analyze_file};
use fsio::FsIo;
use serde_json::{Map, Value, json};

#[path = "support/guard.rs"]
#[allow(dead_code)]
mod guard;
#[path = "support/metrics.rs"]
mod metrics;

/// The meters the analyzer chooses between (`MIN_LAG_BEATS` to `MAX_LAG_BEATS`).
const METERS: [u32; 6] = [2, 3, 4, 5, 6, 7];

/// What the chart says, as the scorer reads it.
#[derive(Debug, Clone, Default)]
struct Est {
    beats: Vec<f64>,
    bpm: f64,
    meter: u32,
    meter_conf: f64,
    low: Vec<f64>,
    mid: Vec<f64>,
    high: Vec<f64>,
    harmonic: Vec<f64>,
}

impl Est {
    fn of(chart: &Chart) -> Est {
        let times = |s: &chart_analyzer::chart::Stream| s.events.iter().map(|e| e[0]).collect();
        Est {
            beats: chart.beats.iter().map(|b| b.t).collect(),
            bpm: chart.tempo.bpm,
            meter: chart.meter.beats_per_bar,
            meter_conf: chart.meter.confidence,
            low: times(&chart.streams.low),
            mid: times(&chart.streams.mid),
            high: times(&chart.streams.high),
            harmonic: times(&chart.streams.harmonic),
        }
    }
}

/// The truth of a track: the beat times of its `.beats` file and its events file.
#[derive(Debug, Clone, Default)]
struct Truth {
    beats: Vec<f64>,
    events: Value,
}

fn read_beats(path: &Path) -> Result<Vec<f64>> {
    let mut beats = vec![];
    for line in fs::read_to_string(path)
        .with_context(|| path.display().to_string())?
        .lines()
    {
        if let Some(t) = line.split_whitespace().next() {
            beats.push(
                t.parse::<f64>()
                    .with_context(|| format!("{}: {line}", path.display()))?,
            );
        }
    }
    Ok(beats)
}

fn times(v: &Value) -> Vec<f64> {
    v.as_array()
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default()
}

/// The meter distribution of a chart (design: a baseline): `conf` on the chosen meter, the rest
/// even over the other meters of [`METERS`]. `None` when the chosen meter is not one of them.
fn meter_distribution(meter: u32, conf: f64) -> Option<[f64; 6]> {
    let at = METERS.iter().position(|&m| m == meter)?;
    let conf = conf.clamp(0.0, 1.0);
    let rest = (1.0 - conf) / (METERS.len() - 1) as f64;
    let mut p = [rest; 6];
    p[at] = conf;
    Some(p)
}

/// Brier score and log-loss of that distribution against the true meter (`None` when the true
/// meter is not one of [`METERS`], or the chart's is not).
fn meter_scores(est_meter: u32, conf: f64, truth_meter: u32) -> Option<(f64, f64)> {
    let p = meter_distribution(est_meter, conf)?;
    let at = METERS.iter().position(|&m| m == truth_meter)?;
    let brier = p
        .iter()
        .enumerate()
        .map(|(i, &q)| (q - f64::from(u8::from(i == at))).powi(2))
        .sum();
    Some((brier, -p[at].max(1e-6).ln()))
}

fn union(parts: &[&[f64]]) -> Vec<f64> {
    let mut all: Vec<f64> = parts.iter().flat_map(|p| p.iter().copied()).collect();
    all.sort_by(f64::total_cmp);
    all
}

/// The row of one track.
fn score_track(est: &Est, truth: &Truth) -> Map<String, Value> {
    let mut row = Map::new();
    row.insert("bpm".into(), json!(est.bpm));
    row.insert("meter".into(), json!(est.meter));
    row.insert("n_beats".into(), json!(est.beats.len()));
    if truth.beats.len() >= 2 {
        let mut refs = truth.beats.clone();
        refs.sort_by(f64::total_cmp);
        row.insert("n_beats_truth".into(), json!(refs.len()));
        row.insert("beat_f".into(), json!(metrics::beat_f(&refs, &est.beats)));
        if let Some(tempo) = metrics::truth_tempo(&refs) {
            row.insert("truth_bpm".into(), json!(tempo));
            row.insert(
                "acc1".into(),
                json!(f64::from(u8::from(metrics::tempo_acc1(est.bpm, tempo)))),
            );
            row.insert(
                "acc2".into(),
                json!(f64::from(u8::from(metrics::tempo_acc2(est.bpm, tempo)))),
            );
        }
    }
    if let Some(m) = truth.events.get("meter").and_then(Value::as_u64)
        && let Some((brier, logloss)) = meter_scores(est.meter, est.meter_conf, m as u32)
    {
        row.insert("truth_meter".into(), json!(m));
        row.insert("meter_brier".into(), json!(brier));
        row.insert("meter_logloss".into(), json!(logloss));
        row.insert(
            "meter_ok".into(),
            json!(f64::from(u8::from(est.meter == m as u32))),
        );
    }
    if let Some(drums) = truth.events.get("drum_onsets") {
        let f = |reference: &[f64], estimated: &[f64]| {
            metrics::onset_f(reference, estimated, metrics::ONSET_WINDOW)
                .0
                .f
        };
        let class = |name: &str| times(&drums[name]);
        let (kick, snare, hat) = (class("kick"), class("snare"), class("hat"));
        let mut all_truth: Vec<f64> =
            union(&[&kick, &snare, &hat, &class("tom"), &class("cymbal")]);
        all_truth = metrics::merge_close(&all_truth, 0.02);
        for (name, reference, stream) in [
            ("kick", &kick, &est.low),
            ("snare", &snare, &est.mid),
            ("hat", &hat, &est.high),
        ] {
            if !reference.is_empty() {
                row.insert(format!("n_drum_{name}"), json!(reference.len()));
                row.insert(format!("drum_f_{name}"), json!(f(reference, stream)));
            }
        }
        if !all_truth.is_empty() {
            let est_all = metrics::merge_close(&union(&[&est.low, &est.mid, &est.high]), 0.02);
            row.insert("n_drum_truth".into(), json!(all_truth.len()));
            row.insert("drum_f_union".into(), json!(f(&all_truth, &est_all)));
        }
    }
    let notes = times(&truth.events["note_onsets"]);
    if !notes.is_empty() {
        let reference = metrics::merge_close(&notes, 0.03);
        let f = |estimated: &[f64]| {
            metrics::onset_f(&reference, estimated, metrics::ONSET_WINDOW)
                .0
                .f
        };
        row.insert("n_notes_truth".into(), json!(reference.len()));
        row.insert("note_f_harmonic".into(), json!(f(&est.harmonic)));
        row.insert(
            "note_f_union".into(),
            json!(f(&union(&[&est.low, &est.mid, &est.high, &est.harmonic]))),
        );
    }
    row
}

// ---- The run ----

struct RunArgs {
    aux_root: PathBuf,
    split: Option<String>,
    aux_split: PathBuf,
    aux_manifest: PathBuf,
    manifest: PathBuf,
    out: PathBuf,
    datasets: Vec<String>,
    workers: usize,
    limit: Option<usize>,
    resume: bool,
}

fn flag<'a>(args: &'a [String], name: &str) -> Vec<&'a str> {
    args.windows(2)
        .filter(|w| w[0] == name)
        .map(|w| w[1].as_str())
        .collect()
}

fn one<'a>(args: &'a [String], name: &str) -> Result<&'a str> {
    flag(args, name)
        .first()
        .copied()
        .with_context(|| format!("{name} is needed"))
}

fn parse_run(args: &[String]) -> Result<RunArgs> {
    Ok(RunArgs {
        aux_root: one(args, "--aux-root")?.into(),
        split: flag(args, "--split").first().map(|s| s.to_string()),
        aux_split: one(args, "--aux-split")?.into(),
        aux_manifest: one(args, "--aux-manifest")?.into(),
        manifest: one(args, "--manifest")?.into(),
        out: one(args, "--out")?.into(),
        datasets: flag(args, "--dataset")
            .iter()
            .map(|s| s.to_string())
            .collect(),
        workers: flag(args, "--workers")
            .first()
            .map_or(Ok(4), |s| s.parse())
            .context("--workers N")?,
        limit: flag(args, "--limit")
            .first()
            .map(|s| s.parse())
            .transpose()
            .context("--limit N")?,
        resume: args.iter().any(|a| a == "--resume"),
    })
}

fn analyze_row(root: &Path, row: &guard::AuxRow, fsio: &FsIo) -> Result<Map<String, Value>> {
    let t0 = Instant::now();
    let cancel = AtomicBool::new(false);
    let chart = analyze_file(fsio, &root.join(&row.audio), &cancel)
        .with_context(|| format!("{}: analysis", row.key))?;
    let est = Est::of(&chart);
    let mut truth = Truth::default();
    if let Some(b) = row.truth.get("beats") {
        truth.beats = read_beats(&root.join(b))?;
    }
    if let Some(e) = row.truth.get("events") {
        truth.events = serde_json::from_slice(&fs::read(root.join(e))?)?;
    }
    let mut out = score_track(&est, &truth);
    out.insert("key".into(), json!(row.key));
    out.insert("dataset".into(), json!(row.dataset));
    out.insert("group".into(), json!(row.group));
    out.insert("duration".into(), json!(chart.duration));
    out.insert("seconds".into(), json!(t0.elapsed().as_secs_f64()));
    Ok(out)
}

fn run(a: &RunArgs) -> Result<()> {
    let pinned = guard::open_aux(
        a.split.as_deref().or(Some("aux-dev")),
        Some(&a.aux_split),
        Some(&a.aux_manifest),
        Some(&a.manifest),
    )?;
    fs::create_dir_all(&a.out)?;
    let jsonl = a.out.join("tracks.jsonl");
    let mut done: Vec<String> = vec![];
    if a.resume && jsonl.exists() {
        for line in fs::read_to_string(&jsonl)?.lines() {
            let v: Value = serde_json::from_str(line)?;
            if let Some(k) = v["key"].as_str() {
                done.push(k.to_string());
            }
        }
    } else if jsonl.exists() {
        bail!("{} exists: --resume, or another --out", jsonl.display());
    }
    let mut todo: Vec<&guard::AuxRow> = pinned
        .rows()
        .iter()
        .filter(|r| a.datasets.is_empty() || a.datasets.contains(&r.dataset))
        .filter(|r| !done.contains(&r.key))
        .collect();
    if let Some(n) = a.limit {
        // A stride over the tracks, so that a limit samples every dataset and group.
        let stride = (todo.len() / n.max(1)).max(1);
        todo = todo.into_iter().step_by(stride).take(n).collect();
    }
    fs::write(
        a.out.join("run_meta.json"),
        serde_json::to_vec_pretty(&json!({
            "identity": pinned.identity(),
            "corpus": "aux",
            "split": pinned.split(),
            "aux_split_sha256": guard::AUX_SPLIT_SHA256,
            "aux_manifest_sha256": guard::AUX_MANIFEST_SHA256,
            "params": "Params::default()",
            "commit": std::env::var("AUX_EVAL_COMMIT").unwrap_or_default(),
            "datasets": a.datasets,
            "resume": a.resume,
        }))?,
    )?;
    let next = AtomicUsize::new(0);
    let out = Mutex::new(
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&jsonl)?,
    );
    let failures = Mutex::new(vec![]);
    let total = todo.len();
    std::thread::scope(|scope| {
        for _ in 0..a.workers.max(1) {
            scope.spawn(|| {
                let fsio = FsIo::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(row) = todo.get(i) else { return };
                    match analyze_row(&a.aux_root, row, &fsio) {
                        Ok(r) => {
                            use std::io::Write;
                            let mut f = out.lock().unwrap();
                            let _ = writeln!(f, "{}", Value::Object(r));
                            if (i + 1).is_multiple_of(25) || i + 1 == total {
                                eprintln!("{} of {total}", i + 1);
                            }
                        }
                        Err(e) => failures.lock().unwrap().push(format!("{e:#}")),
                    }
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    for f in &failures {
        eprintln!("failed: {f}");
    }
    summarize_dir(&a.out)?;
    if !failures.is_empty() {
        bail!("{} tracks failed", failures.len());
    }
    Ok(())
}

const FIELDS: [&str; 17] = [
    "beat_f",
    "acc1",
    "acc2",
    "meter_ok",
    "meter_brier",
    "meter_logloss",
    "drum_f_kick",
    "drum_f_snare",
    "drum_f_hat",
    "drum_f_union",
    "note_f_harmonic",
    "note_f_union",
    "bpm",
    "n_beats",
    "duration",
    "seconds",
    "n_drum_truth",
];

/// Per-dataset means (over the tracks that have the field) of a run's rows.
fn summary(rows: &[Value]) -> Value {
    let mut by: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
    for r in rows {
        by.entry(r["dataset"].as_str().unwrap_or("").to_string())
            .or_default()
            .push(r);
    }
    let mut out = Map::new();
    for (ds, rs) in by {
        let mut m = Map::new();
        m.insert("tracks".into(), json!(rs.len()));
        for f in FIELDS {
            let v: Vec<f64> = rs.iter().filter_map(|r| r[f].as_f64()).collect();
            if let Some(mean) = metrics::mean(&v) {
                m.insert(format!("mean_{f}"), json!(mean));
                m.insert(format!("n_{f}"), json!(v.len()));
            }
        }
        out.insert(ds, Value::Object(m));
    }
    Value::Object(out)
}

fn read_rows(dir: &Path) -> Result<Vec<Value>> {
    guard::check_aux_identity(
        guard::meta_beside(dir)
            .as_ref()
            .and_then(|m| m.get("identity")),
        true,
    )
    .with_context(|| format!("{}: not an aux run of this guard", dir.display()))?;
    let mut rows = vec![];
    for line in fs::read_to_string(dir.join("tracks.jsonl"))?.lines() {
        rows.push(serde_json::from_str(line)?);
    }
    rows.sort_by(|a: &Value, b: &Value| a["key"].as_str().cmp(&b["key"].as_str()));
    Ok(rows)
}

fn summarize_dir(dir: &Path) -> Result<()> {
    let rows = read_rows(dir)?;
    let s = summary(&rows);
    fs::write(dir.join("summary.json"), serde_json::to_vec_pretty(&s)?)?;
    for (ds, m) in s.as_object().into_iter().flatten() {
        let g = |k: &str| m[k].as_f64().map_or("-".to_string(), |v| format!("{v:.3}"));
        println!(
            "{ds}: {} tracks; beat_f {} acc1 {} acc2 {} meter_ok {} brier {} logloss {}; drum_f kick {} snare {} hat {} union {}; note_f harmonic {} union {}",
            m["tracks"],
            g("mean_beat_f"),
            g("mean_acc1"),
            g("mean_acc2"),
            g("mean_meter_ok"),
            g("mean_meter_brier"),
            g("mean_meter_logloss"),
            g("mean_drum_f_kick"),
            g("mean_drum_f_snare"),
            g("mean_drum_f_hat"),
            g("mean_drum_f_union"),
            g("mean_note_f_harmonic"),
            g("mean_note_f_union"),
        );
    }
    Ok(())
}

fn check_annot(args: &[String]) -> Result<()> {
    let a = guard::open_aux_annot(
        flag(args, "--split").first().copied().or(Some("aux-dev")),
        Some(Path::new(one(args, "--aux-annot")?)),
        Some(Path::new(one(args, "--split-file")?)),
        Some(Path::new(one(args, "--manifest")?)),
    )?;
    let mut by: BTreeMap<&str, usize> = BTreeMap::new();
    for e in a.entries() {
        *by.entry(e.dataset.as_str()).or_default() += 1;
    }
    println!(
        "aux-annot {}: {} entries {:?}",
        a.split(),
        a.entries().len(),
        by
    );
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("run") => run(&parse_run(&args[1..])?),
        Some("summarize") => summarize_dir(Path::new(one(&args[1..], "--run")?)),
        Some("check-annot") => check_annot(&args[1..]),
        _ => bail!(
            "usage: aux_eval run|summarize|check-annot ... (see the head of examples/aux_eval.rs)"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn est() -> Est {
        Est {
            beats: vec![0.0, 0.5, 1.0, 1.5, 2.0],
            bpm: 120.0,
            meter: 4,
            meter_conf: 0.8,
            low: vec![0.0, 1.0],
            mid: vec![0.5, 1.5],
            high: vec![0.25, 0.75],
            harmonic: vec![0.0, 1.0, 2.0],
        }
    }

    #[test]
    fn meter_scores_are_a_brier_and_a_log_loss_of_the_confidence() {
        let p = meter_distribution(4, 0.8).unwrap();
        assert!((p.iter().sum::<f64>() - 1.0).abs() < 1e-12 && (p[2] - 0.8).abs() < 1e-12);
        // Right at 0.8: (0.2)^2 + 5 (0.04)^2; wrong (truth 3): p[1] = 0.04.
        let (b, l) = meter_scores(4, 0.8, 4).unwrap();
        assert!((b - (0.04 + 5.0 * 0.0016)).abs() < 1e-12 && (l + 0.8f64.ln()).abs() < 1e-12);
        let (b, l) = meter_scores(4, 0.8, 3).unwrap();
        assert!((b - ((0.04f64 - 1.0).powi(2) + 0.64 + 4.0 * 0.0016)).abs() < 1e-12);
        assert!((l + 0.04f64.ln()).abs() < 1e-12);
        // A meter outside 2 to 7 is no score; full confidence in the wrong meter is a finite loss.
        assert!(meter_scores(4, 0.8, 9).is_none() && meter_scores(9, 0.8, 4).is_none());
        assert!(meter_scores(4, 1.0, 3).unwrap().1.is_finite());
    }

    #[test]
    fn a_perfect_estimate_scores_one_on_every_task() {
        let truth = Truth {
            beats: vec![0.0, 0.5, 1.0, 1.5, 2.0],
            events: json!({
                "meter": 4,
                "drum_onsets": {"kick": [0.0, 1.0], "snare": [0.5, 1.5], "hat": [0.25, 0.75], "tom": [], "cymbal": [], "other": []},
                "note_onsets": [0.0, 1.0, 2.0],
            }),
        };
        let r = score_track(&est(), &truth);
        for f in [
            "beat_f",
            "acc1",
            "acc2",
            "meter_ok",
            "drum_f_kick",
            "drum_f_snare",
            "drum_f_hat",
            "drum_f_union",
            "note_f_harmonic",
        ] {
            assert_eq!(r[f].as_f64(), Some(1.0), "{f}");
        }
        // The union of all four streams has the extra events of the other streams: a recall of 1, a
        // precision under it.
        let union_f = r["note_f_union"].as_f64().unwrap();
        assert!(union_f > 0.0 && union_f < 1.0, "{union_f}");
        assert_eq!(r["truth_meter"], 4);
        assert!(r["meter_brier"].as_f64().unwrap() < 0.1);
    }

    #[test]
    fn a_missing_stream_scores_zero_and_missing_truth_leaves_the_field_out() {
        let truth = Truth {
            beats: vec![0.0, 1.0],
            events: json!({"drum_onsets": {"kick": [0.0], "snare": [], "hat": []}}),
        };
        let mut e = est();
        e.low.clear();
        e.bpm = 0.0;
        let r = score_track(&e, &truth);
        assert_eq!(r["drum_f_kick"].as_f64(), Some(0.0));
        assert_eq!(r["acc1"].as_f64(), Some(0.0));
        assert!(r.get("drum_f_snare").is_none() && r.get("note_f_union").is_none());
        assert!(r.get("meter_brier").is_none());
        // No truth at all: only what the chart says.
        let r = score_track(&est(), &Truth::default());
        assert!(r.get("beat_f").is_none() && r["n_beats"] == 5);
    }

    #[test]
    fn the_summary_is_a_mean_per_dataset_over_the_tracks_that_have_the_field() {
        let rows = vec![
            json!({"dataset": "a", "key": "a:1", "beat_f": 0.5}),
            json!({"dataset": "a", "key": "a:2", "beat_f": 1.0, "acc1": 1.0}),
            json!({"dataset": "b", "key": "b:1"}),
        ];
        let s = summary(&rows);
        assert_eq!(s["a"]["tracks"], 2);
        assert_eq!(s["a"]["mean_beat_f"].as_f64(), Some(0.75));
        assert_eq!(s["a"]["n_acc1"], 1);
        assert!(s["b"].get("mean_beat_f").is_none());
    }

    #[test]
    fn the_runner_refuses_the_frozen_splits_and_the_default_build_the_holdout() {
        let args = |split: &str| {
            [
                "--aux-root",
                "/x",
                "--aux-split",
                "/nonexistent",
                "--aux-manifest",
                "/nonexistent",
                "--manifest",
                "/nonexistent",
                "--out",
                "/nonexistent-out",
                "--split",
                split,
            ]
            .map(String::from)
            .to_vec()
        };
        for split in ["dev", "test", "all"] {
            let e = run(&parse_run(&args(split)).unwrap())
                .unwrap_err()
                .to_string();
            assert!(e.contains("refused"), "{split}: {e}");
        }
        if !guard::test_allowed() {
            let e = run(&parse_run(&args("aux-holdout")).unwrap())
                .unwrap_err()
                .to_string();
            assert!(
                e.contains("refused") && e.contains("final-test-confirm"),
                "{e}"
            );
        }
        assert!(parse_run(&["--aux-root".to_string(), "/x".to_string()]).is_err());
    }
}
