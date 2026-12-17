//! `diag_measure`: stage 2.1's measurements M1 to M4 of the visualizer analysis work. It only
//! measures: no chart changes. Dev split only (a test track is never opened).
//!
//! ```text
//! diag_measure run    --out DIR [--manifest F] [--corpus D] [--subset dev] [--workers N] [--limit N] [--resume]
//! diag_measure synth  --songs DIR --out DIR     # the synthetic songs (`SYNTH_DUMP_DIR` of the test) and the made no-beat ones
//! diag_measure report --in DIR [--synth DIR] [--runtime DIR] [--notes FILE] --out DIR
//! diag_measure one FILE --mode base|front|front-cands|full    # CPU time and peak memory, one JSON line
//! ```
//!
//! Per track one JSON line in `DIR/rows.jsonl`:
//!
//! - **M1**, the harmonic onset source: the events of three candidates through the stream pipeline
//!   of the `harmonic` stream (`back::stream_odf`, `pick` with its gap): today's harmonic stream,
//!   SuperFlux on the full mix, SuperFlux on the HPSS harmonic magnitudes (`onset_diag`, the stage
//!   in `front::Hpss`). Per candidate: the number of events, how many lie within 30 ms of a kept
//!   `low` or `mid` event of the chart (all of them, and those the song's drum weight keeps under
//!   candidate B, the ramp of today's `Params`, and under candidate A, measure (i) with a step at
//!   0.0544), and where the truth has onsets, the onset F of the stream and of its union with
//!   `mid`.
//! - **M2**, per beat of today's chart: its confidence today; whether it lies within 70 ms of a
//!   truth beat; the windowed Information Gain of today's chart beats in `[i-4, i+4]` against
//!   each member's beats over the same time span, averaged over the four members (today, SuperFlux,
//!   complex domain, flux), with the members on today's period (`ag_a`) and each on its own tempo
//!   path (`ag_b`); the same with no margin on the span (`ag_a_lit`); and the pulse (band variant)
//!   of `pulse.rs` at the beat's time. Per member, its tempo class.
//!
//! `report` reads the rows and writes the tables of M1 to M3 and the M4 inventory's numbers.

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
#[path = "support/pulse.rs"]
mod pulse;
#[allow(dead_code)]
#[path = "support/runtime.rs"]
mod runtime;

use std::collections::HashSet;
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
use chart_analyzer::back::{cut, rhythm, stream_odf};
use chart_analyzer::decode::decode_with;
use chart_analyzer::drum::{drum_weight, song_measure};
use chart_analyzer::front::{BLOCK, FPS, Front, FrontBuilder, SR};
use chart_analyzer::np::{interp, median};
use chart_analyzer::onset_diag::{CandidateCurves, unit_std};
use chart_analyzer::streams::pick;
use chart_analyzer::tempo::{dp_beats, tempo_diag, tempo_window};
use chart_analyzer::{Params, analyze_file_with};
use data::{GtzanFilter, Track, Truth, assign_splits, load_corpus, load_manifest};
use fsio::FsIo;
use pulse::tempogram;
use serde_json::{Value, json};

const DEFAULT_MANIFEST: &str = "manifest.json"; // under RUNE_EVAL_DATA, see `data::eval_data`
const DEFAULT_GTZAN_LISTS: &str = "gtzan_filtered"; // under RUNE_EVAL_DATA

/// The M1 candidates.
const M1: [&str; 3] = ["today", "sf_full", "sf_harm"];
/// The beats either side of a beat the windowed agreement reads (plan-v4 §4 2d).
const WINDOW_BEATS: usize = 4;
/// The window of an event coincidence (s): the union's merge gap (`eval`'s onset merge).
const COINCIDENCE: f64 = 0.03;
/// Candidate A of the stage-1 drum weight: measure (i) (the mid stream), a step at 0.0544.
const A_STEP: f64 = 0.0544;

/// The parameters of the measurements: today's, with the song gate open (`min_pulse = 0`) so that
/// the tracks it silences have beats to score. A diagnostic path: no chart is made from it.
fn diag_params() -> Params {
    Params {
        min_pulse: 0.0,
        ..Params::default()
    }
}

fn r4(v: f64) -> f64 {
    (v * 1e4).round() / 1e4
}

fn r3(v: f64) -> f64 {
    (v * 1e3).round() / 1e3
}

fn times(events: &[[f64; 2]]) -> Vec<f64> {
    events.iter().map(|e| e[0]).collect()
}

fn bf(a: &[f64], b: &[f64]) -> f64 {
    metrics::beat_f(a, b)
}

fn ig(a: &[f64], b: &[f64]) -> f64 {
    let v = metrics::information_gain(a, b, metrics::IG_BINS);
    if v.is_finite() { v } else { 0.0 }
}

/// For each beat `i` of `chart`, the `score` (beat F-measure or Information Gain) of the chart's
/// beats `i-4 ..= i+4` against each member's beats in the same time span, averaged over the members. The span is widened by
/// `pad` of the median beat interval of the window either side, so that a member's beat that is a
/// few milliseconds outside the chart's first or last beat of the span is not lost; 0 reads the
/// span exactly. A member with no beat in the span scores 0 in F; with fewer than two beats the
/// Information Gain is 0 (the histogram has nothing to read: `information_gain` is 0 then); a chart
/// with fewer than five beats has no window: every beat scores 0.
fn windowed(
    chart: &[f64],
    members: &[&[f64]],
    pad: f64,
    score: fn(&[f64], &[f64]) -> f64,
) -> Vec<f64> {
    let n = chart.len();
    if n < WINDOW_BEATS + 1 {
        return vec![0.0; n];
    }
    (0..n)
        .map(|i| {
            let a = &chart[i.saturating_sub(WINDOW_BEATS)..=(i + WINDOW_BEATS).min(n - 1)];
            let ibi: Vec<f64> = a.windows(2).map(|w| w[1] - w[0]).collect();
            let margin = pad * metrics::median(&ibi).unwrap_or(0.0);
            let (t0, t1) = (a[0] - margin - 1e-9, a[a.len() - 1] + margin + 1e-9);
            members
                .iter()
                .map(|m| {
                    let s = m.partition_point(|&x| x < t0);
                    let e = m.partition_point(|&x| x <= t1).max(s);
                    score(a, &m[s..e])
                })
                .sum::<f64>()
                / members.len() as f64
        })
        .collect()
}

/// The truth of a song: beats and note onsets (each may be empty).
#[derive(Default)]
struct TruthData {
    beats: Vec<f64>,
    onsets: Vec<f64>,
}

fn load_truth(t: &Track) -> Result<TruthData> {
    Ok(match &t.truth {
        Truth::None => TruthData::default(),
        Truth::BeatsFile(p) => TruthData {
            beats: data::read_beats_file(p)?.beats,
            onsets: vec![],
        },
        Truth::CorpusJson(p) => TruthData {
            beats: data::read_corpus_truth(p)?.beats,
            onsets: vec![],
        },
        Truth::OnsetsCsv(p) => TruthData {
            beats: vec![],
            onsets: data::read_onsets_csv(p)?,
        },
    })
}

fn prf_json(truth: &[f64], est: &[f64]) -> Value {
    let p = metrics::prf(truth, est, metrics::ONSET_WINDOW);
    json!({"f": p.f, "p": p.p, "r": p.r, "n": est.len()})
}

/// How many of `events` lie within [`COINCIDENCE`] of one of `others` (both sorted).
fn coincident(events: &[f64], others: &[f64]) -> usize {
    events
        .iter()
        .filter(|&&e| {
            let k = others.partition_point(|&o| o < e);
            (k > 0 && e - others[k - 1] <= COINCIDENCE)
                || (k < others.len() && others[k] - e <= COINCIDENCE)
        })
        .count()
}

/// The song's drum weight under candidate A (measure (i), the mid stream, a step at [`A_STEP`]),
/// from the events as they are picked. Candidate B is today's `Params`: `Rhythm::drum_weight`.
fn weight_a(front: &Front, nf: usize, mid: &[[f64; 2]], params: &Params) -> f64 {
    let a = Params {
        drum_a: A_STEP,
        drum_b: A_STEP,
        drum_stream: 1,
        ..params.clone()
    };
    drum_weight(song_measure(front, nf, mid, params.pick_gaps[1]), &a)
}

/// The events a weight keeps: `strength * weight >= pick_floor` (the stage-2 design's C2 rule, with
/// the song weight only; the window weight is not made here).
fn kept(events: &[[f64; 2]], w: f64, params: &Params) -> Vec<f64> {
    events
        .iter()
        .filter(|e| (e[1] * w) as f32 >= params.pick_floor)
        .map(|e| e[0])
        .collect()
}

/// Everything of one song that the rows hold, from its front end and curves.
fn measure_front(
    front: &Front,
    curves: &CandidateCurves,
    params: &Params,
    truth: &TruthData,
    nobeat: bool,
    row: &mut serde_json::Map<String, Value>,
) {
    let (samples, nf, nc) = cut(front, None);
    let duration = samples as f64 / SR as f64;
    row.insert("duration".into(), json!(duration));
    if nf == 0 {
        row.insert("skipped".into(), json!("no frames"));
        return;
    }
    let r = rhythm(front, nf, nc, params);
    row.insert("bpm".into(), json!(r.tempo.bpm));
    row.insert("meter".into(), json!(r.meter.beats_per_bar));
    row.insert("tempo_conf".into(), json!(r.tempo.confidence));
    row.insert("song_pulse".into(), json!(r.song_pulse));

    // ---- M1 ----
    let low_ev = pick(&r.odfs.low, params.pick_gaps[0], params);
    let mid_ev = pick(&r.odfs.mid, params.pick_gaps[1], params);
    let mid_t = times(&mid_ev);
    let w_a = weight_a(front, nf, &mid_ev, params);
    let w_b = r.drum_weight;
    row.insert("w_b".into(), json!(w_b));
    row.insert("w_a".into(), json!(w_a));
    let drums_raw = merge_sorted(&times(&low_ev), &mid_t);
    let drums_b = merge_sorted(&kept(&low_ev, w_b, params), &kept(&mid_ev, w_b, params));
    let drums_a = merge_sorted(&kept(&low_ev, w_a, params), &kept(&mid_ev, w_a, params));
    row.insert(
        "drum_events".into(),
        json!({"raw": drums_raw.len(), "b": drums_b.len(), "a": drums_a.len()}),
    );
    let gap = params.pick_gaps[3];
    let raws: [&[f64]; 3] = [
        &r.odfs.harmonic,
        &curves.superflux[..nf],
        &curves.superflux_harmonic[..nf],
    ];
    let mut m1 = serde_json::Map::new();
    for (k, name) in M1.iter().enumerate() {
        // Today's stream is made already; the others go through the same smoothing and scaling.
        let odf = if k == 0 {
            r.odfs.harmonic.clone()
        } else {
            stream_odf(raws[k], params)
        };
        let ev = times(&pick(&odf, gap, params));
        let mut c = serde_json::Map::new();
        c.insert("n".into(), json!(ev.len()));
        c.insert(
            "ev_per_s".into(),
            json!(ev.len() as f64 / duration.max(1e-9)),
        );
        c.insert(
            "coincident".into(),
            json!({
                "raw": coincident(&ev, &drums_raw),
                "b": coincident(&ev, &drums_b),
                "a": coincident(&ev, &drums_a),
            }),
        );
        if !truth.onsets.is_empty() {
            let union = metrics::merge_close(&[ev.as_slice(), &mid_t].concat(), COINCIDENCE);
            c.insert("harmonic".into(), prf_json(&truth.onsets, &ev));
            c.insert("union".into(), prf_json(&truth.onsets, &union));
        }
        m1.insert((*name).into(), Value::Object(c));
    }
    row.insert("m1".into(), Value::Object(m1));

    // ---- M5: the percussive events and the drum measures ----
    let high_ev = pick(&r.odfs.high, params.pick_gaps[2], params);
    let sh_low = chart_analyzer::drum::window_shares(front, nf, 1, &low_ev, params.pick_gaps[0]);
    let sh_mid = chart_analyzer::drum::window_shares(front, nf, 1, &mid_ev, params.pick_gaps[1]);
    let med = |v: &[f64]| if v.is_empty() { 0.0 } else { median(v) };
    row.insert("m_iii".into(), json!(med(&sh_low)));
    row.insert("m_i".into(), json!(med(&sh_mid)));
    let ev = |e: &[[f64; 2]]| e.iter().map(|x| json!([x[0], x[1]])).collect::<Vec<_>>();
    row.insert("ev_low".into(), json!(ev(&low_ev)));
    row.insert("ev_mid".into(), json!(ev(&mid_ev)));
    row.insert("ev_high".into(), json!(ev(&high_ev)));
    row.insert("sh_low".into(), json!(sh_low));
    row.insert("sh_mid".into(), json!(sh_mid));

    // ---- M2 ----
    if nf < tempo_window(params) {
        row.insert("skipped".into(), json!("too short for a tempo"));
        return;
    }
    if r.beats.is_empty() {
        row.insert("skipped".into(), json!("no beats"));
        return;
    }
    let chart: Vec<f64> = r.beats.iter().map(|b| b.t).collect();
    let units: Vec<Vec<f64>> = vec![
        unit_std(&r.odf),
        unit_std(&curves.superflux[..nf]),
        unit_std(&curves.complex_domain[..nf]),
        unit_std(&curves.flux[..nf]),
    ];
    let beats_of = |odf: &[f64], period: &[f64]| -> Vec<f64> {
        dp_beats(odf, period, params.beat_tightness)
            .iter()
            .map(|&f| f as f64 / FPS)
            .collect()
    };
    // The members on today's period.
    let plain: Vec<Vec<f64>> = units.iter().map(|u| beats_of(u, &r.period)).collect();
    // Each member on the period of its own tempo path.
    let mut own: Vec<Vec<f64>> = vec![];
    let mut own_bpm = vec![];
    for (k, u) in units.iter().enumerate() {
        let (t, _) = tempo_diag(u, r.song_feel, r.drum_weight, params);
        let periods: Vec<f64> = t.periods.iter().map(|&p| p as f64).collect();
        let period: Vec<f64> = (0..nf)
            .map(|i| interp(i as f64 / FPS, &t.centers, &periods))
            .collect();
        if k == 0 {
            row.insert("own_today_same".into(), json!(period == r.period));
        }
        own_bpm.push(60.0 * FPS / median(&periods));
        own.push(beats_of(u, &period));
    }
    let (pa, pb_) = (&plain, &own);
    fn refs(v: &[Vec<f64>]) -> Vec<&[f64]> {
        v.iter().map(Vec::as_slice).collect()
    }
    let f_a = windowed(&chart, &refs(pa), 0.5, bf);
    let f_b = windowed(&chart, &refs(pb_), 0.5, bf);
    let f_a_lit = windowed(&chart, &refs(pa), 0.0, bf);
    let ig_a = windowed(&chart, &refs(pa), 0.5, ig);
    let ig_b = windowed(&chart, &refs(pb_), 0.5, ig);
    let pulse = tempogram(&r.odf, params).pulse(params);
    let pb: Vec<f64> = chart
        .iter()
        .map(|&t| {
            if pulse.times.is_empty() {
                return 0.0;
            }
            let k = pulse.times.partition_point(|&x| x < t);
            let k = if k == 0 {
                0
            } else if k >= pulse.times.len()
                || (t - pulse.times[k - 1]).abs() <= (pulse.times[k] - t).abs()
            {
                (k - 1).min(pulse.times.len() - 1)
            } else {
                k
            };
            pulse.pulse_band[k]
        })
        .collect();
    let mut refs_t = truth.beats.clone();
    refs_t.sort_by(f64::total_cmp);
    let ok: Value = if nobeat {
        json!(vec![0u8; chart.len()])
    } else if refs_t.len() >= 2 {
        json!(
            chart
                .iter()
                .map(|&t| {
                    let k = refs_t.partition_point(|&x| x < t);
                    let near = |i: usize| (refs_t[i] - t).abs() <= metrics::BEAT_WINDOW;
                    u8::from((k > 0 && near(k - 1)) || (k < refs_t.len() && near(k)))
                })
                .collect::<Vec<_>>()
        )
    } else {
        Value::Null
    };
    let round = |v: &[f64]| -> Vec<f64> { v.iter().map(|&x| r4(x)).collect() };
    let mut b = serde_json::Map::new();
    b.insert(
        "t".into(),
        json!(chart.iter().map(|&x| r3(x)).collect::<Vec<_>>()),
    );
    b.insert(
        "conf".into(),
        json!(round(
            &r.beats.iter().map(|x| x.confidence).collect::<Vec<_>>()
        )),
    );
    b.insert("ok".into(), ok);
    b.insert("f_a".into(), json!(round(&f_a)));
    b.insert("f_b".into(), json!(round(&f_b)));
    b.insert("f_a_lit".into(), json!(round(&f_a_lit)));
    b.insert("ig_a".into(), json!(round(&ig_a)));
    b.insert("ig_b".into(), json!(round(&ig_b)));
    b.insert("pb".into(), json!(round(&pb)));
    b.insert("short".into(), json!(chart.len() <= WINDOW_BEATS));
    row.insert("beats".into(), Value::Object(b));
    if !nobeat && refs_t.len() >= 2 {
        row.insert(
            "truth".into(),
            json!(refs_t.iter().map(|&x| r3(x)).collect::<Vec<_>>()),
        );
    }
    // The tempo classes: the chart's, and each member's, on today's period and on its own.
    if let Some(bpm) = metrics::truth_tempo(&refs_t).filter(|_| !nobeat) {
        let class = |est: f64| metrics::tempo_class(est, bpm).name();
        let today_period_bpm = 60.0 * FPS / median(&r.period);
        row.insert(
            "tempo".into(),
            json!({
                "truth_bpm": bpm,
                "chart": class(r.tempo.bpm),
                "period_today": class(today_period_bpm),
                "own": own_bpm.iter().map(|&b| class(b)).collect::<Vec<_>>(),
                "own_bpm": own_bpm.iter().map(|&b| r3(b)).collect::<Vec<_>>(),
            }),
        );
    }
}

/// Two sorted lists, merged.
fn merge_sorted(a: &[f64], b: &[f64]) -> Vec<f64> {
    let mut v = [a, b].concat();
    v.sort_by(f64::total_cmp);
    v
}

// ---- running the tracks -----------------------------------------------------------------------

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
    row.insert("group".into(), json!(t.group));
    row
}

/// The rubato piano of the prototype corpus has no beats; the cell is the known no-beat one.
fn is_nobeat_cell(cell: &str) -> bool {
    cell == "corpus/rubato"
}

fn run_track(fsio: &FsIo, t: &Track, params: &Params) -> Value {
    let mut row = base_row(t);
    let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<()> {
        let truth = load_truth(t)?;
        let (cpu0, wall0) = (runtime::thread_cpu_seconds(), Instant::now());
        let (front, curves) = front_of_file(fsio, &t.audio, params, true)?;
        let curves = curves.context("the candidate curves are missing")?;
        measure_front(
            &front,
            &curves,
            params,
            &truth,
            is_nobeat_cell(&t.cell),
            &mut row,
        );
        row.insert(
            "cpu_seconds".into(),
            json!(runtime::thread_cpu_seconds() - cpu0),
        );
        row.insert("wall_seconds".into(), json!(wall0.elapsed().as_secs_f64()));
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
            "--runtime" => a.runtime = Some(val("a directory")?.into()),
            "--notes" => a.notes = Some(val("a file")?.into()),
            "--mode" => a.mode = Some(val("a mode")?),
            other => bail!("unknown argument {other}; see the top of diag_measure.rs"),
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
    // Dev only: a test track is never opened.
    if a.subset.as_deref() != Some("dev") {
        bail!("--subset dev is required: the measurements read the dev split only");
    }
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
    let params = diag_params();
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

// ---- synthetic songs ----------------------------------------------------------------------

/// A deterministic generator for the made no-beat songs (SplitMix64 of `metrics`).
struct Rng(metrics::SplitMix);

impl Rng {
    fn unit(&mut self) -> f64 {
        (self.0.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The no-beat songs this tool makes (M4): sound with no pulse at all. 40 s each, 22050 Hz.
/// They are made to be negatives, so how hard they are is the author's: a drone, a drone with a
/// slow filter sweep, slow swells, notes at random (Poisson) times, bells at random times, and
/// pink-ish noise with a slow level change.
fn nobeat_songs() -> Vec<(&'static str, Vec<f32>)> {
    use std::f64::consts::TAU;
    let sr = SR as f64;
    let n = 40 * SR;
    let mut out = vec![];
    // A drone: three partials of a low chord, a slow vibrato.
    let drone = |sweep: bool| -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f64 / sr;
                let vib = 1.0 + 0.002 * (TAU * 0.3 * t).sin();
                let mut v = 0.0;
                for (k, f) in [110.0, 164.8, 220.0].iter().enumerate() {
                    let tilt = if sweep {
                        0.5 + 0.5 * (TAU * 0.05 * t + k as f64).sin()
                    } else {
                        1.0
                    };
                    for h in 1..=4 {
                        v += tilt * (TAU * f * vib * h as f64 * t).sin() / (h * h) as f64;
                    }
                }
                (0.12 * v) as f32
            })
            .collect()
    };
    out.push(("drone_chord", drone(false)));
    out.push(("drone_sweep", drone(true)));
    // Slow swells: tones whose level rises and falls over 6 to 12 s, no attack.
    let swells: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f64 / sr;
            let mut v = 0.0;
            for (k, (f, p)) in [(196.0, 9.0), (293.7, 7.0), (392.0, 11.0), (523.3, 13.0)]
                .iter()
                .enumerate()
            {
                let env = 0.5 - 0.5 * (TAU * t / p + k as f64).cos();
                v += env * (TAU * f * t).sin();
            }
            (0.1 * v) as f32
        })
        .collect();
    out.push(("swell_pad", swells));
    // Notes at Poisson times (mean 1.4 s): decaying harmonics, random pitches; no meter.
    let notes = |seed: u64, mean: f64, decay: f64, base: f64| -> Vec<f32> {
        let mut rng = Rng(metrics::SplitMix(seed));
        let mut x = vec![0.0f32; n];
        let mut t = 0.5;
        while t < 38.0 {
            let midi = base + (rng.unit() * 24.0).floor();
            let f0 = 440.0 * 2f64.powf((midi - 69.0) / 12.0);
            let start = (t * sr) as usize;
            for (j, slot) in x
                .iter_mut()
                .enumerate()
                .take((start + 3 * SR).min(n))
                .skip(start)
            {
                let dt = (j - start) as f64 / sr;
                let env = (-dt * decay).exp();
                let mut v = 0.0;
                for h in 1..=5 {
                    v += (TAU * f0 * h as f64 * dt).sin() / h as f64;
                }
                *slot += (0.15 * env * v) as f32;
            }
            t += -mean * (1.0 - rng.unit()).ln();
        }
        x
    };
    out.push(("poisson_piano", notes(11, 1.4, 2.2, 48.0)));
    out.push(("poisson_bells", notes(23, 0.9, 1.2, 72.0)));
    // Noise with a slow level change: a one-pole low-passed white noise (a few hundred Hz to kHz).
    let mut rng = Rng(metrics::SplitMix(5));
    let mut lp = 0.0;
    let wind: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f64 / sr;
            lp += 0.1 * ((rng.unit() - 0.5) - lp);
            (0.6 * lp * (0.6 + 0.4 * (TAU * 0.07 * t).sin())) as f32
        })
        .collect();
    out.push(("wind_noise", wind));
    out
}

/// `synth --songs DIR --out DIR`: the songs `tests/synthetic_genres.rs` dumps with
/// `SYNTH_DUMP_DIR` (`NAME.f32` and `NAME.truth.json` with `beats` and `onsets`), and the made
/// no-beat songs; all dev, rows in `DIR/rows.jsonl`.
fn cmd_synth(a: &Args) -> Result<()> {
    let dir = a.songs.clone().context("--songs is needed")?;
    let out = a.out.clone().context("--out is needed")?;
    fs::create_dir_all(&out)?;
    let params = diag_params();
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
    let mut songs: Vec<(String, Vec<f32>, TruthData, &'static str)> = vec![];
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
            onsets: list("onsets"),
        };
        let drums = if ["drums_and_piano", "drums_only", "mixed", "piano_then_drums"]
            .contains(&name.as_str())
        {
            "yes"
        } else {
            "no"
        };
        songs.push((name, samples, truth, drums));
    }
    for (name, samples) in nobeat_songs() {
        songs.push((name.to_string(), samples, TruthData::default(), "no"));
    }
    let mut w = BufWriter::new(fs::File::create(out.join("rows.jsonl"))?);
    for (name, samples, truth, drums) in songs {
        let nobeat = name == "pad" || NOBEAT_MADE.contains(&name.as_str());
        let mut b = FrontBuilder::with_candidates(BLOCK, &params);
        b.push(&samples);
        let (front, curves) = b.finish_with_candidates();
        let curves = curves.context("the candidate curves are missing")?;
        let mut row = serde_json::Map::new();
        row.insert("dataset".into(), json!("synthetic"));
        row.insert("cell".into(), json!(format!("synthetic/{name}")));
        row.insert("split".into(), json!("dev"));
        row.insert("audio".into(), json!(name));
        row.insert("drums".into(), json!(drums));
        row.insert("nobeat".into(), json!(nobeat));
        row.insert("group".into(), json!(format!("synthetic:{name}")));
        measure_front(&front, &curves, &params, &truth, nobeat, &mut row);
        writeln!(w, "{}", Value::Object(row))?;
    }
    eprintln!("synthetic songs written to {}", out.display());
    Ok(())
}

/// The names of the made no-beat songs.
const NOBEAT_MADE: [&str; 6] = [
    "drone_chord",
    "drone_sweep",
    "swell_pad",
    "poisson_piano",
    "poisson_bells",
    "wind_noise",
];

/// `one FILE --mode`: CPU time and peak memory of one file in this process.
fn cmd_one(a: &Args) -> Result<()> {
    let file = a
        .positional
        .first()
        .context("usage: diag_measure one FILE --mode M")?;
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
            f.samples as f64 / SR as f64
        }
        "front-cands" => {
            let (f, _) = front_of_file(&fsio, Path::new(file), &params, true)?;
            f.samples as f64 / SR as f64
        }
        "full" => {
            let (f, c) = front_of_file(&fsio, Path::new(file), &params, true)?;
            let c = c.context("the candidate curves are missing")?;
            let mut row = serde_json::Map::new();
            measure_front(&f, &c, &params, &TruthData::default(), false, &mut row);
            f.samples as f64 / SR as f64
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

include!("support/measure_report.rs");

fn main() -> Result<()> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = argv.first().cloned() else {
        bail!("usage: diag_measure run|synth|report|one ...; see the top of diag_measure.rs");
    };
    let a = parse_args(&argv[1..])?;
    match cmd.as_str() {
        "run" => cmd_run(&a),
        "synth" => cmd_synth(&a),
        "report" => cmd_report(&a),
        "one" => cmd_one(&a),
        other => bail!("unknown command {other}"),
    }
}
