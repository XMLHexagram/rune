//! `diag_onset`: stage 2's onset-committee diagnostics. It only measures: no chart changes.
//!
//! ```text
//! diag_onset run    --out DIR [--manifest F] [--corpus D] [--subset dev] [--workers N] [--limit N] [--resume]
//! diag_onset synth  --songs DIR --out DIR
//! diag_onset report --in DIR [--synth DIR] [--base tracks.jsonl] [--runtime DIR] [--notes FILE] --out REPORT.md
//! diag_onset curves FILE OUT_PREFIX      # the candidate curves of one file, for the reference check
//! diag_onset one FILE --mode base|front|front-cands|full   # CPU time and peak memory, one JSON line
//! ```
//!
//! For each track it makes the five candidate onset functions of plan-v4 §4 1a (today's
//! `onset_strength` and the four of `chart_analyzer::onset_diag`), and per candidate:
//!
//! - **events**: the curve goes through the analyzer's own stream pipeline (`back::stream_odf`:
//!   Gaussian smoothing, `scale01`, the cap) and `pick` with the `harmonic` stream's gap, so that a
//!   candidate is judged by the same rules as the stream it would replace; onset F against the truth
//!   where there is one;
//! - **a beat sequence**: one Ellis DP (`tempo::dp_beats`) over the curve in units of its standard
//!   deviation, with the period today's tempo path found (the tempo is not re-estimated per
//!   candidate); no kick/snare steering, no half-beat check;
//! - **the committee**: the Information Gain (`support/metrics.rs`) of every pair of the five
//!   sequences, each member's mean agreement with the others (MMA, Zapata, Davies and Gómez 2014),
//!   and the member with the largest MMA; a member wins from today's only by more than the IG
//!   resolution `tie_epsilon`;
//! - **a simulation**: when the selected member is not today's, the chart's beat finding is run
//!   again with that curve in place of `onset_strength` (the steering, the skipped-beat and
//!   half-beat steps, the tempo from the beats, the meter and the downbeats as they are), to see
//!   what the beats would have been. Nothing of the analyzer's output changes.
//!
//! Rows are one JSON line per track in `DIR/rows.jsonl`; `report` turns them into Markdown.

#[allow(dead_code)]
#[path = "support/data.rs"]
mod data;
#[allow(dead_code)]
#[path = "support/guard.rs"]
mod guard;
#[path = "support/metrics.rs"]
mod metrics;
#[path = "support/params_set.rs"]
mod params_set;
#[allow(dead_code)]
#[path = "support/runtime.rs"]
mod runtime;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{BufWriter, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use chart_analyzer::back::{cut, onset_strength_with, rhythm, rhythm_with_beat_odf, stream_odf};
use chart_analyzer::decode::decode_with;
use chart_analyzer::front::{BLOCK, FPS, Front, FrontBuilder};
use chart_analyzer::onset_diag::{CANDIDATES, CandidateCurves, unit_std};
use chart_analyzer::streams::pick;
use chart_analyzer::tempo::{dp_beats, tempo_window};
use chart_analyzer::{Params, analyze_file_with};
use data::{GtzanFilter, Track, Truth, assign_splits, load_corpus, load_manifest};
use fsio::FsIo;
use serde_json::{Value, json};

const DEFAULT_MANIFEST: &str = "manifest.json"; // under RUNE_EVAL_DATA, see `data::eval_data`
const DEFAULT_GTZAN_LISTS: &str = "gtzan_filtered"; // under RUNE_EVAL_DATA
const BOOTSTRAP_REPS: usize = 1000;
/// The committee has five members.
const K: usize = CANDIDATES.len();

// ---- what is measured of one song -----------------------------------------------------------

/// The Information Gain tie resolution for a beat sequence of `n` beats: moving one beat from
/// one bin of the 41-bin error histogram to another changes the histogram's entropy by about
/// `log2(n) / n` at most, so differences in MMA below `log2(n) / (n * log2(41))` are one beat of
/// noise. A diagnostics-only constant (class C, derivation; the plan names "the IG resolution"
/// without a value).
fn tie_epsilon(n: usize) -> f64 {
    let n = n.max(2) as f64;
    n.log2() / (n * (metrics::IG_BINS as f64).log2())
}

/// The committee of one song.
struct Committee {
    /// `ig[i][j]`: the Information Gain between the beat sequences of members `i` and `j`.
    ig: [[f64; K]; K],
    mma: [f64; K],
    /// The member selected with the IG tie resolution, and with none.
    selected: usize,
    selected_strict: usize,
    epsilon: f64,
}

/// What the analysis and the committee make of one song, before any truth is read.
struct Measured {
    duration: f64,
    /// The chart's beats (times) and downbeats, tempo and drum weight, as today's analysis has them.
    today_beats: Vec<f64>,
    today_down: Vec<f64>,
    today_bpm: f64,
    drum_weight: f64,
    /// Each member's event times.
    events: [Vec<f64>; K],
    harmonic: Vec<f64>,
    mid: Vec<f64>,
    /// Each member's plain-DP beat times (empty without a committee).
    plain: [Vec<f64>; K],
    committee: Option<Committee>,
    /// Why there is no committee, when there is none.
    skipped: Option<&'static str>,
    /// The chart's beats, downbeats and tempo with the selected member in place of today's.
    sim_beats: Vec<f64>,
    sim_down: Vec<f64>,
    sim_bpm: f64,
}

fn times(events: &[[f64; 2]]) -> Vec<f64> {
    events.iter().map(|e| e[0]).collect()
}

fn ig(a: &[f64], b: &[f64]) -> f64 {
    let v = metrics::information_gain(a, b, metrics::IG_BINS);
    if v.is_finite() { v } else { 0.0 }
}

fn argmax_first(v: &[f64]) -> usize {
    v.iter()
        .enumerate()
        .fold(0, |best, (i, &x)| if x > v[best] { i } else { best })
}

/// Everything of `measure` that needs the front end's curves and the back end.
fn measure(front: &Front, curves: &CandidateCurves, params: &Params) -> Measured {
    let (samples, nf, nc) = cut(front, None);
    let duration = samples as f64 / chart_analyzer::front::SR as f64;
    let mut m = Measured {
        duration,
        today_beats: vec![],
        today_down: vec![],
        today_bpm: 0.0,
        drum_weight: 1.0,
        events: Default::default(),
        harmonic: vec![],
        mid: vec![],
        plain: Default::default(),
        committee: None,
        skipped: None,
        sim_beats: vec![],
        sim_down: vec![],
        sim_bpm: 0.0,
    };
    if nf == 0 {
        m.skipped = Some("no frames");
        return m;
    }
    let r = rhythm(front, nf, nc, params);
    m.today_beats = r.beats.iter().map(|b| b.t).collect();
    m.today_down = r.beats.iter().filter(|b| b.pos == 0).map(|b| b.t).collect();
    m.today_bpm = r.tempo.bpm;
    m.drum_weight = r.drum_weight;
    m.harmonic = times(&pick(&r.odfs.harmonic, params.pick_gaps[3], params));
    m.mid = times(&pick(&r.odfs.mid, params.pick_gaps[1], params));

    // The members' curves: today's onset strength (made again here: the same function the
    // analysis calls) and the four candidates, cut to the frames the analysis covers.
    let today = onset_strength_with(front, nf, params);
    let raws: [&[f64]; K] = [
        &today,
        &curves.superflux[..nf],
        &curves.complex_domain[..nf],
        &curves.hfc[..nf],
        &curves.flux[..nf],
    ];
    for (i, raw) in raws.iter().enumerate() {
        let odf = stream_odf(raw, params);
        m.events[i] = times(&pick(&odf, params.pick_gaps[3], params));
    }
    if nf < tempo_window(params) {
        m.skipped = Some("too short for a tempo");
        return m;
    }
    if r.song_pulse < params.min_pulse {
        m.skipped = Some("pulse below the gate (no beats today)");
        return m;
    }
    let units: Vec<Vec<f64>> = raws.iter().map(|r| unit_std(r)).collect();
    for (i, odf) in units.iter().enumerate() {
        m.plain[i] = dp_beats(odf, &r.period, params.beat_tightness)
            .iter()
            .map(|&f| f as f64 / FPS)
            .collect();
    }
    // The Information Gain is symmetric, so each pair is read in one order.
    let ig_matrix: [[f64; K]; K] = std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            if i == j {
                0.0
            } else {
                ig(&m.plain[i.min(j)], &m.plain[i.max(j)])
            }
        })
    });
    let mma: [f64; K] = std::array::from_fn(|i| {
        (0..K)
            .filter(|&j| j != i)
            .map(|j| ig_matrix[i][j])
            .sum::<f64>()
            / (K - 1) as f64
    });
    let epsilon = tie_epsilon(m.plain[0].len());
    let best = argmax_first(&mma);
    let selected = if mma[best] - mma[0] > epsilon {
        best
    } else {
        0
    };
    let selected_strict = best;
    m.committee = Some(Committee {
        ig: ig_matrix,
        mma,
        selected,
        selected_strict,
        epsilon,
    });
    if selected == 0 {
        m.sim_beats = m.today_beats.clone();
        m.sim_down = m.today_down.clone();
        m.sim_bpm = m.today_bpm;
    } else {
        let r2 = rhythm_with_beat_odf(front, nf, nc, params, Some(&units[selected]));
        m.sim_beats = r2.beats.iter().map(|b| b.t).collect();
        m.sim_down = r2
            .beats
            .iter()
            .filter(|b| b.pos == 0)
            .map(|b| b.t)
            .collect();
        m.sim_bpm = r2.tempo.bpm;
    }
    m
}

// ---- scoring against truth -------------------------------------------------------------------

/// The truth of a song: beats, downbeats and note onsets (each may be empty).
#[derive(Default)]
struct TruthData {
    beats: Vec<f64>,
    downbeats: Vec<f64>,
    onsets: Vec<f64>,
}

fn load_truth(t: &Track) -> Result<TruthData> {
    Ok(match &t.truth {
        Truth::None => TruthData::default(),
        Truth::BeatsFile(p) => {
            let b = data::read_beats_file(p)?;
            TruthData {
                beats: b.beats,
                downbeats: b.downbeats,
                onsets: vec![],
            }
        }
        Truth::CorpusJson(p) => {
            let b = data::read_corpus_truth(p)?;
            TruthData {
                beats: b.beats,
                downbeats: b.downbeats,
                onsets: vec![],
            }
        }
        Truth::OnsetsCsv(p) => TruthData {
            onsets: data::read_onsets_csv(p)?,
            ..TruthData::default()
        },
    })
}

fn prf_json(truth: &[f64], est: &[f64]) -> Value {
    let p = metrics::prf(truth, est, metrics::ONSET_WINDOW);
    json!({"f": p.f, "p": p.p, "r": p.r, "n": est.len()})
}

/// The beat scores of a sequence against the truth beats.
fn beat_json(truth: &[f64], est: &[f64]) -> Value {
    let c = metrics::continuity(truth, est);
    json!({"f": metrics::beat_f(truth, est), "amlt": c.aml_t, "n": est.len()})
}

fn score(m: &Measured, truth: &TruthData, row: &mut serde_json::Map<String, Value>) {
    let dur = m.duration.max(1e-9);
    row.insert("duration".into(), json!(m.duration));
    row.insert("drum_weight".into(), json!(m.drum_weight));
    row.insert(
        "ev_per_s".into(),
        json!(
            m.events
                .iter()
                .map(|e| e.len() as f64 / dur)
                .collect::<Vec<_>>()
        ),
    );
    if let Some(why) = m.skipped {
        row.insert("skipped".into(), json!(why));
    }
    // Onsets.
    if !truth.onsets.is_empty() {
        let union = |a: &[f64], b: &[f64]| metrics::merge_close(&[a, b].concat(), 0.03);
        let mut o = serde_json::Map::new();
        o.insert("n_truth".into(), json!(truth.onsets.len()));
        o.insert("harmonic".into(), prf_json(&truth.onsets, &m.harmonic));
        o.insert("mid".into(), prf_json(&truth.onsets, &m.mid));
        o.insert(
            "union".into(),
            prf_json(&truth.onsets, &union(&m.harmonic, &m.mid)),
        );
        for (i, name) in CANDIDATES.iter().enumerate() {
            o.insert((*name).into(), prf_json(&truth.onsets, &m.events[i]));
            o.insert(
                format!("{name}+mid"),
                prf_json(&truth.onsets, &union(&m.events[i], &m.mid)),
            );
        }
        row.insert("onset".into(), Value::Object(o));
    }
    // The committee.
    if let Some(c) = &m.committee {
        row.insert(
            "committee".into(),
            json!({
                "ig": c.ig, "mma": c.mma, "selected": c.selected,
                "selected_strict": c.selected_strict, "epsilon": c.epsilon,
                "changed": c.selected != 0,
                "beats_differ": m.sim_beats != m.today_beats,
                "agree_f": metrics::beat_f(&m.today_beats, &m.sim_beats),
                "agree_ig": ig(&m.today_beats, &m.sim_beats),
            }),
        );
    }
    // Beats.
    if truth.beats.len() >= 2 {
        let mut refs = truth.beats.clone();
        refs.sort_by(f64::total_cmp);
        let mut b = serde_json::Map::new();
        b.insert("today".into(), beat_json(&refs, &m.today_beats));
        if m.committee.is_some() {
            b.insert("sim".into(), beat_json(&refs, &m.sim_beats));
            let plain: Vec<Value> = m.plain.iter().map(|p| beat_json(&refs, p)).collect();
            b.insert("plain".into(), Value::Array(plain));
        }
        if !truth.downbeats.is_empty() {
            let down = |est: &[f64]| metrics::beat_f(&truth.downbeats, est);
            b.insert("down_today".into(), json!(down(&m.today_down)));
            if m.committee.is_some() {
                b.insert("down_sim".into(), json!(down(&m.sim_down)));
            }
        }
        if let Some(bpm) = metrics::truth_tempo(&refs) {
            let class = |est: f64| metrics::tempo_class(est, bpm).name();
            b.insert("truth_bpm".into(), json!(bpm));
            b.insert("class_today".into(), json!(class(m.today_bpm)));
            b.insert(
                "acc1_today".into(),
                json!(f64::from(metrics::tempo_acc1(m.today_bpm, bpm))),
            );
            if m.committee.is_some() {
                b.insert("class_sim".into(), json!(class(m.sim_bpm)));
                b.insert(
                    "acc1_sim".into(),
                    json!(f64::from(metrics::tempo_acc1(m.sim_bpm, bpm))),
                );
            }
        }
        row.insert("beat".into(), Value::Object(b));
    }
}

// ---- running the tracks -------------------------------------------------------------------

/// The front end of a file with the candidate curves, the file decoded as `analyze_file` does.
fn front_of_file(
    fsio: &FsIo,
    path: &Path,
    params: &Params,
    candidates: bool,
) -> Result<(Front, Option<CandidateCurves>)> {
    let mut b = if candidates {
        FrontBuilder::with_candidates(BLOCK, params)
    } else {
        FrontBuilder::with_params(BLOCK, params)
    };
    decode_with(fsio, path, &AtomicBool::new(false), &mut |s| b.push(s))?;
    Ok(b.finish_with_candidates())
}

fn base_row(t: &Track) -> serde_json::Map<String, Value> {
    let mut row = serde_json::Map::new();
    row.insert("dataset".into(), json!(t.dataset));
    row.insert("cell".into(), json!(t.cell));
    row.insert("split".into(), json!(t.split));
    row.insert("audio".into(), json!(t.audio.display().to_string()));
    row.insert("drums".into(), json!(t.drums.name()));
    row
}

fn run_track(fsio: &FsIo, t: &Track, params: &Params) -> Value {
    let mut row = base_row(t);
    let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<()> {
        let truth = load_truth(t)?;
        let (cpu0, wall0) = (runtime::thread_cpu_seconds(), Instant::now());
        let (front, curves) = front_of_file(fsio, &t.audio, params, true)?;
        let curves = curves.context("the candidate curves are missing")?;
        let m = measure(&front, &curves, params);
        row.insert(
            "cpu_seconds".into(),
            json!(runtime::thread_cpu_seconds() - cpu0),
        );
        row.insert("wall_seconds".into(), json!(wall0.elapsed().as_secs_f64()));
        score(&m, &truth, &mut row);
        Ok(())
    }));
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            row.insert("error".into(), json!(format!("{e:#}")));
        }
        Err(_) => {
            row.insert(
                "error".into(),
                json!("the analysis or the scoring panicked"),
            );
        }
    }
    Value::Object(row)
}

fn str_field<'a>(row: &'a Value, k: &str) -> &'a str {
    row.get(k).and_then(Value::as_str).unwrap_or("")
}

fn read_rows(path: &Path) -> Result<Vec<Value>> {
    fs::read_to_string(path)
        .with_context(|| path.display().to_string())?
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| Ok(serde_json::from_str(l)?))
        .collect()
}

#[derive(Default)]
struct Args {
    out: Option<PathBuf>,
    manifest: Option<PathBuf>,
    corpus: Option<PathBuf>,
    subset: Option<String>,
    workers: usize,
    limit: Option<usize>,
    resume: bool,
    songs: Option<PathBuf>,
    input: Option<PathBuf>,
    synth: Option<PathBuf>,
    base: Option<PathBuf>,
    runtime: Option<PathBuf>,
    notes: Option<PathBuf>,
    mode: Option<String>,
    positional: Vec<String>,
}

fn parse_args(argv: &[String]) -> Result<Args> {
    let mut a = Args {
        workers: 1,
        ..Args::default()
    };
    let mut it = argv.iter().cloned();
    while let Some(k) = it.next() {
        if !k.starts_with("--") {
            a.positional.push(k);
            continue;
        }
        let mut val = |what: &str| it.next().with_context(|| format!("{k} needs {what}"));
        match k.as_str() {
            "--out" => a.out = Some(val("a path")?.into()),
            "--manifest" => a.manifest = Some(val("a file")?.into()),
            "--corpus" => a.corpus = Some(val("a directory")?.into()),
            "--subset" => a.subset = Some(val("dev, test or all")?),
            "--workers" => a.workers = val("a number")?.parse()?,
            "--limit" => a.limit = Some(val("a number")?.parse()?),
            "--resume" => a.resume = true,
            "--songs" => a.songs = Some(val("a directory")?.into()),
            "--in" => a.input = Some(val("a directory")?.into()),
            "--synth" => a.synth = Some(val("a directory")?.into()),
            "--base" => a.base = Some(val("a file")?.into()),
            "--runtime" => a.runtime = Some(val("a directory")?.into()),
            "--notes" => a.notes = Some(val("a file")?.into()),
            "--mode" => a.mode = Some(val("a mode")?),
            other => bail!("unknown argument {other}; see the top of diag_onset.rs"),
        }
    }
    Ok(a)
}

fn load_tracks(a: &Args) -> Result<Vec<Track>> {
    let manifest = a
        .manifest
        .clone()
        .unwrap_or_else(|| data::eval_data(DEFAULT_MANIFEST));
    let mut tracks = load_manifest(&manifest)?;
    if let Some(c) = &a.corpus {
        tracks.extend(load_corpus(c)?);
    }
    let lists = data::eval_data(DEFAULT_GTZAN_LISTS);
    let filter = if lists.join("train_filtered.txt").exists() {
        Some(GtzanFilter::load(&lists)?)
    } else {
        None
    };
    assign_splits(&mut tracks, filter.as_ref());
    Ok(tracks)
}

fn cmd_run(a: &Args) -> Result<()> {
    let out = a.out.clone().context("--out is needed")?;
    fs::create_dir_all(&out)?;
    let mut tracks: Vec<Track> = load_tracks(a)?
        .into_iter()
        .filter(|t| {
            a.subset
                .as_deref()
                .is_none_or(|s| s == "all" || s == t.split)
        })
        .collect();
    if let Some(n) = a.limit {
        tracks.truncate(n);
    }
    let path = out.join("rows.jsonl");
    let mut rows = vec![];
    if a.resume && path.exists() {
        rows = read_rows(&path)?;
        let done: HashSet<String> = rows
            .iter()
            .map(|r| str_field(r, "audio").to_string())
            .collect();
        tracks.retain(|t| !done.contains(&t.audio.display().to_string()));
        eprintln!(
            "resuming: {} rows kept, {} tracks to do",
            rows.len(),
            tracks.len()
        );
    }
    tracks.sort_by_key(|t| std::cmp::Reverse(fs::metadata(&t.audio).map_or(0, |m| m.len())));
    let total = tracks.len();
    let params = Params::default();
    let t_start = Instant::now();
    let mut writer = BufWriter::new(
        fs::OpenOptions::new()
            .create(true)
            .append(a.resume)
            .write(true)
            .truncate(!a.resume)
            .open(&path)?,
    );
    let next = AtomicUsize::new(0);
    let (tx, rx) = mpsc::channel::<Value>();
    thread::scope(|scope| {
        for _ in 0..a.workers.max(1) {
            let tx = tx.clone();
            let (tracks, next, params) = (&tracks, &next, &params);
            scope.spawn(move || {
                let fsio = FsIo::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(t) = tracks.get(i) else { break };
                    if tx.send(run_track(&fsio, t, params)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        let mut done = 0usize;
        for row in rx {
            done += 1;
            if let Err(e) = writeln!(writer, "{row}").and_then(|()| writer.flush()) {
                eprintln!("cannot write the row: {e}");
            }
            if done.is_multiple_of(25) || done == total {
                eprintln!(
                    "{done}/{total} tracks, {:.0} s",
                    t_start.elapsed().as_secs_f64()
                );
            }
            if let Some(e) = row.get("error") {
                eprintln!("failed: {}: {e}", str_field(&row, "audio"));
            }
            rows.push(row);
        }
    });
    eprintln!("done: {} rows in {}", rows.len(), path.display());
    Ok(())
}

/// The synthetic songs `tests/synthetic_genres.rs` dumps with `SYNTH_DUMP_DIR`: `NAME.f32`
/// (little-endian samples at 22050 Hz) and `NAME.truth.json` (`beats`, `onsets`).
fn cmd_synth(a: &Args) -> Result<()> {
    let dir = a.songs.clone().context("--songs is needed")?;
    let out = a.out.clone().context("--out is needed")?;
    fs::create_dir_all(&out)?;
    let params = Params::default();
    let mut rows = vec![];
    let mut names: Vec<String> = fs::read_dir(&dir)?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            e.file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(".f32"))
                .map(String::from)
        })
        .collect();
    names.sort();
    for name in names {
        let bytes = fs::read(dir.join(format!("{name}.f32")))?;
        let samples: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect();
        let meta: Value =
            serde_json::from_slice(&fs::read(dir.join(format!("{name}.truth.json")))?)?;
        let list = |k: &str| -> Vec<f64> {
            meta[k]
                .as_array()
                .map(|a| a.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_default()
        };
        let truth = TruthData {
            beats: list("beats"),
            downbeats: vec![],
            onsets: list("onsets"),
        };
        let mut b = FrontBuilder::with_candidates(BLOCK, &params);
        b.push(&samples);
        let (front, curves) = b.finish_with_candidates();
        let curves = curves.context("the candidate curves are missing")?;
        let m = measure(&front, &curves, &params);
        let mut row = serde_json::Map::new();
        row.insert("dataset".into(), json!("synthetic"));
        row.insert("cell".into(), json!(format!("synthetic/{name}")));
        row.insert("split".into(), json!("dev"));
        row.insert("audio".into(), json!(name));
        let drums = if ["drums_and_piano", "drums_only", "mixed", "piano_then_drums"]
            .contains(&name.as_str())
        {
            "yes"
        } else {
            "no"
        };
        row.insert("drums".into(), json!(drums));
        score(&m, &truth, &mut row);
        rows.push(Value::Object(row));
    }
    let mut w = BufWriter::new(fs::File::create(out.join("rows.jsonl"))?);
    for r in &rows {
        writeln!(w, "{r}")?;
    }
    eprintln!("{} synthetic songs in {}", rows.len(), out.display());
    Ok(())
}

/// `curves FILE PREFIX`: the decoded samples (`PREFIX.f32`) and every curve of the song
/// (`PREFIX.json`), for `ref/check_onsets.py`.
fn cmd_curves(a: &Args) -> Result<()> {
    let [file, prefix] = a.positional.as_slice() else {
        bail!("usage: diag_onset curves FILE OUT_PREFIX");
    };
    let params = Params::default();
    let mut all: Vec<f32> = vec![];
    let mut b = FrontBuilder::with_candidates(BLOCK, &params);
    decode_with(
        &FsIo::new(),
        Path::new(file),
        &AtomicBool::new(false),
        &mut |s| {
            all.extend_from_slice(s);
            b.push(s);
        },
    )?;
    let (front, curves) = b.finish_with_candidates();
    let curves = curves.context("the candidate curves are missing")?;
    let (_, nf, _) = cut(&front, None);
    let today = onset_strength_with(&front, nf, &params);
    let bytes: Vec<u8> = all.iter().flat_map(|v| v.to_le_bytes()).collect();
    fs::write(format!("{prefix}.f32"), bytes)?;
    fs::write(
        format!("{prefix}.json"),
        serde_json::to_vec(&json!({
            "frames": nf, "samples": all.len(),
            "superflux": curves.superflux, "complex": curves.complex_domain,
            "hfc": curves.hfc, "flux": curves.flux, "flux_front": front.flux,
            "today": today,
        }))?,
    )?;
    Ok(())
}

/// `one FILE --mode`: CPU time and peak memory of one file in this process.
fn cmd_one(a: &Args) -> Result<()> {
    let file = a
        .positional
        .first()
        .context("usage: diag_onset one FILE --mode M")?;
    let mode = a.mode.clone().unwrap_or_else(|| "full".into());
    let params = Params::default();
    let fsio = FsIo::new();
    let (cpu0, wall0) = (runtime::thread_cpu_seconds(), Instant::now());
    let duration = match mode.as_str() {
        "base" => {
            analyze_file_with(&fsio, Path::new(file), &AtomicBool::new(false), &params)?.duration
        }
        "front" => {
            let (f, _) = front_of_file(&fsio, Path::new(file), &params, false)?;
            f.samples as f64 / chart_analyzer::front::SR as f64
        }
        "front-cands" => {
            let (f, _) = front_of_file(&fsio, Path::new(file), &params, true)?;
            f.samples as f64 / chart_analyzer::front::SR as f64
        }
        "full" => {
            let (f, c) = front_of_file(&fsio, Path::new(file), &params, true)?;
            let c = c.context("the candidate curves are missing")?;
            measure(&f, &c, &params).duration
        }
        other => bail!("unknown mode {other}"),
    };
    println!(
        "{}",
        json!({
            "audio": file, "mode": mode, "duration": duration,
            "cpu_seconds": runtime::thread_cpu_seconds() - cpu0,
            "wall_seconds": wall0.elapsed().as_secs_f64(),
            "max_rss_mib": runtime::peak_rss_mib(),
        })
    );
    Ok(())
}

include!("support/onset_report.rs");

fn main() -> Result<()> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = argv.first().cloned() else {
        bail!("usage: diag_onset run|synth|report|curves|one ...; see the top of diag_onset.rs");
    };
    let a = parse_args(&argv[1..])?;
    match cmd.as_str() {
        "run" => cmd_run(&a),
        "synth" => cmd_synth(&a),
        "report" => cmd_report(&a),
        "curves" => cmd_curves(&a),
        "one" => cmd_one(&a),
        other => bail!("unknown command {other}"),
    }
}
