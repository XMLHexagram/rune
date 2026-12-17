//! `eval`: runs the analyzer over a manifest (and the prototype corpus) and scores every track.
//!
//! ```text
//! eval --out DIR --split dev --split-file FILE --manifest FILE [--corpus DIR] [--dataset D]...
//!      [--cell C]... [--workers N] [--limit N] [--resume] [--dump-charts DIR]
//!      [--dump-bundles DIR] [--dump-diagnostics DIR] [--check-bundle] [--priors FILE]
//! eval --out DIR --from-jsonl FILE        # only the summary, from an earlier tracks.jsonl
//! eval --make-split FILE [--manifest FILE] [--corpus DIR]
//! eval compare BASE NEW [--base-charts DIR --new-charts DIR] [--subset test|dev|all]
//!                       [--out FILE] [--no-charts] [--pool]
//! eval select BASE CUR RUN... --objective NAME [...] --split dev --split-file FILE --manifest FILE
//!                       [--folds P5-FOLDS.json]
//!                       # the stage P decision rule (the three guard flags are always needed), and
//!                       # with --folds the nested selection of Phase 5 on the committed outer
//!                       # folds (the file must hash to select::FOLDS_SHA256), see support/select.rs
//! eval holm --family 4 --min-gain 0.002 --alpha 0.025 [--excluded FACTOR]... FILE...
//!                       # the Holm step-down of Wave B over the exports of `select --export-oof`
//!                       # (support/holm.rs; `P5-PARAMS.md#wave-b`)
//! eval make-folds --split-file S --manifest M --corpus DIR --out P5-FOLDS.json [--seed N]
//!                       # the generator of the committed outer folds (dev only, corpus left out)
//! ```
//!
//! Sweeps (stage P): `--sweep name=v1,v2` runs one value at a time, `--grid a=v1,v2 --grid b=w1,w2`
//! the product of the lists (a joint grid: one decision), each point in its own folder
//! `OUT/a=v1,b=w1`. `--front-cache DIR` keeps each track's `Front` (decode and the front end) in
//! DIR the first time and runs only `back()` after that; a sweep of a field `front.rs` reads is
//! refused with an error naming it (`support/front_cache.rs`). `--charts-in-run` dumps the charts
//! into `OUT/<point>/charts`, where `eval select` looks for them. `--synthetic DIR` also analyses
//! the synthetic songs dumped by `SYNTH_DUMP_DIR=DIR cargo test --test synthetic_genres` and writes
//! `synthetic.jsonl` (the beats of each against its truth's), which the `same_beat_presence`
//! constraint reads. `--drum-measure` adds `drum_measure` to each row (one analysis that also makes
//! the diagnostics; the chart is the same to the byte), which the `drum_auc` constraint reads.
//!
//! `--priors FILE` analyses with the semantic priors of the JSON lines `{"audio": KEY, "prior": {...}}`
//! (see `support/priors.rs`): each row says its `prior_mode` (`none`, `some` or `absent`) and the run
//! its `prior_mode`, `priors` and `config_hash`. A prior run must also say which split it used:
//! `--split-file FILE` (the pinned `split.json`) fails hard when the dev tracks of the code's rule
//! are not the pinned ones or the GTZAN fault-filtered lists are missing; `--allow-unpinned-split`
//! turns that off for a scratch run. `--priors` does not go with `--drum-measure`,
//! `--dump-diagnostics` (their analyses take no prior).
//!
//! It writes `DIR/tracks.jsonl` (one row per track, as each finishes), `DIR/summary.json` and
//! `DIR/summary.md` (per cell and per dev/test subset: means with bootstrap intervals). The
//! metrics are in `support/metrics.rs` (ports of `mir_eval`, with `trim_beats` off). The cells,
//! the drum tags and the dev/test split are defined here, in code, so that all can be
//! regenerated. The analysis is the public API as it is: `analyze_file`.
//!
//! `--check-bundle` makes each track's `AnalysisBundle` (`back_bundle_with`) beside its chart, and
//! puts in the row: `meters` (the meter segments' time signatures, `+` between), `meter_segments`,
//! `scaled_3_over_2`, `bundle_valid` (`validate()` is `Ok`), `bundle_chart_equal` (`to_chart()` is
//! `back_with`'s chart, byte for byte but for `analysis_seconds`), `bundle_error` for what failed,
//! and the frames `pitch_frames` (all), `pitch_passing` (not silent: they have a pitch when
//! `pitch_inband_min_share` is 0) and `pitch_share_rejected` (of those, the ones that default's
//! share test leaves without one). It builds the `Front` of the file twice, which is slow.
//!
//! `--dump-diagnostics DIR` writes `DIR/<hash>.json` per track (the same hash), the analyzer's
//! diagnostics (`chart_analyzer::diag`: the octave evidence and the band shares at the stream
//! events). It analyses a second time with `analyze_file_diag`, and a chart that is not
//! byte-identical to the normal one is an error of that track. `diag_report` reads them.
//!
//! A run takes `--split dev`, the pinned `--split-file` and the frozen `--manifest`, all three
//! (`support/guard.rs`, design §2.1): another split, a file whose SHA-256 is not the frozen one, a
//! track twice, or a resume into a folder made with other files is an error. The hashes go into
//! `run_meta.json`.
//!
//! `--dump-bundles DIR` writes each track's `AnalysisBundle` as `DIR/<hash>.json` with
//! `analysis_seconds` set to 0 (a second analysis, through `analyze_file_bundle_with_prior`);
//! every row has `bundle_fnv`. With `--dump-charts` it is what `eval compare --strict` compares.
//!
//! `--dump-charts DIR` also writes each chart as `DIR/<hash>.json` (the hash is that of
//! `library_diff`: FNV-1a 64 of the audio path, in hex) with `analysis_seconds` set to 0, so that
//! two runs of the same analyzer give the same bytes; every row has `chart_fnv`, the FNV-1a 64 of
//! those bytes. `compare` reads two `tracks.jsonl` files (and, for the beat agreement on drum
//! cells, the two chart folders) and prints Markdown tables of paired differences.
//!
//! Truth: GTZAN and Ballroom beats come from the Beat This! annotation repository
//! (`beat_this_annotations`), whose README names `superbock/ISMIR2019` as the source: human
//! annotations (Krebs et al. for Ballroom, Marchand & Peeters for GTZAN). ASAP beats are from the
//! same repository (the ASAP dataset); SMD onsets are the dataset's own csv.
//!
//! The manifest is a JSON list of `{dataset, audio, beats?, onsets_csv?, tags}`; the corpus
//! folder is the prototype's `tools/chart` (`songs/*.wav` with `*.truth.json`, and `real/`).

#[path = "support/c2_dump.rs"]
mod c2_dump;
#[path = "support/compare.rs"]
mod compare;
#[path = "support/data.rs"]
mod data;
#[path = "support/front_cache.rs"]
mod front_cache;
#[path = "support/guard.rs"]
#[allow(dead_code)]
mod guard;
#[path = "support/holm.rs"]
mod holm;
#[path = "support/metrics.rs"]
mod metrics;
#[path = "support/params_set.rs"]
mod params_set;
#[path = "support/priors.rs"]
mod priors;
#[path = "support/runtime.rs"]
mod runtime;
#[path = "support/select.rs"]
mod select;

use data::{
    GtzanFilter, Track, Truth, assign_splits, load_corpus, load_manifest, read_beats_file,
    read_corpus_truth, read_onsets_csv, write_split,
};
use priors::PriorTable;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{BufWriter, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use chart_analyzer::chart::Chart;
use chart_analyzer::front::{BLOCK, Front, FrontBuilder};
use chart_analyzer::{
    Params, SemanticPrior, analyze_file_diag, analyze_file_with_prior, analyze_with, back, decode,
};
use front_cache::FrontCache;
use fsio::FsIo;
use metrics::{Bin, ECE_BINS, TempoClass};
use serde_json::{Value, json};

const DEFAULT_MANIFEST: &str = "manifest.json"; // under RUNE_EVAL_DATA, see `data::eval_data`
const DEFAULT_GTZAN_LISTS: &str = "gtzan_filtered"; // under RUNE_EVAL_DATA
const BOOTSTRAP_REPS: usize = 1000;

// ---- one track ------------------------------------------------------------------------------

fn times(events: &[[f64; 2]]) -> Vec<f64> {
    events.iter().map(|e| e[0]).collect()
}

fn opt(v: Option<f64>) -> Value {
    v.filter(|x| x.is_finite())
        .map_or(Value::Null, |x| json!(x))
}

/// `--aux` (Phase 5c): the extra row fields of groups G6, G9 and G11, read from the `Front` cache:
/// `feel` and `song_feel`, `pulse`, `slow_taken`, `feel_fast_fired`, `usable_grid` (the fixed label of
/// G9: the beats that `min_pulse = 0` forces, at the run's other values, reach beat F >= 0.5) and
/// `meter_ece_bins` (the meter confidence read as P(the Ballroom style's meter)).
static AUX: AtomicBool = AtomicBool::new(false);

/// `--beat-features DIR` (Phase 5c, G10): for each beat-annotated track, write `DIR/<hash>.json` with the
/// beats the analysis found, the four z-scored beat features that `back::meter_and_downbeats` scores
/// the downbeat phase with (harmony change, kick, snare, loudness rise) and, per beat, whether a truth
/// downbeat lies within [`BEAT_WINDOW`]: the table `downbeat_weights` is fitted on.
static BEAT_FEATURES: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// `--c2-dump DIR` (Wave C C2): the offline feature tables of `support/c2_dump.rs`, one decode more
/// per track.
static C2_DUMP: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// The tables of [`C2_DUMP`] for one dev track.
fn c2_dump_track(fsio: &FsIo, t: &Track, params: &Params, dir: &Path) -> Result<()> {
    let mut truth = c2_dump::DumpTruth::default();
    match &t.truth {
        Truth::BeatsFile(p) | Truth::CorpusJson(p) => {
            let b = if matches!(t.truth, Truth::BeatsFile(_)) {
                read_beats_file(p)?
            } else {
                read_corpus_truth(p)?
            };
            truth.bpm = metrics::truth_tempo(&{
                let mut v = b.beats.clone();
                v.sort_by(f64::total_cmp);
                v
            });
            // The meter: the median number of beats between two truth downbeats.
            let mut counts: Vec<f64> = b
                .downbeats
                .windows(2)
                .map(|w| {
                    b.beats
                        .iter()
                        .filter(|&&x| x >= w[0] - 1e-6 && x < w[1] - 1e-6)
                        .count() as f64
                })
                .collect();
            if !counts.is_empty() {
                counts.sort_by(f64::total_cmp);
                truth.meter = Some(counts[counts.len() / 2] as u32);
            }
            truth.beats = b.beats;
            truth.downbeats = b.downbeats;
        }
        Truth::OnsetsCsv(p) => truth.notes = read_onsets_csv(p)?,
        Truth::None => {}
    }
    let front = front_of_file(fsio, &t.audio, params)?;
    let key = t.audio.display().to_string();
    c2_dump::dump(&front, params, &key, &t.dataset, &t.group, &truth, dir)
}

/// The tolerance of a beat to a truth downbeat (the beat F window of `metrics`: 70 ms).
const BEAT_WINDOW: f64 = 0.07;

/// The table of [`BEAT_FEATURES`] for one track: the features are those of `back::meter_and_downbeats`,
/// computed again from the same `Rhythm` (the fit checks them by reproducing the chart's meter).
fn dump_beat_features(
    front: &Front,
    params: &Params,
    t: &Track,
    dir: &Path,
    name: &str,
) -> Result<()> {
    use chart_analyzer::np::{mean, searchsorted, std};
    let truth = match &t.truth {
        Truth::BeatsFile(p) => read_beats_file(p)?,
        _ => return Ok(()),
    };
    let (_, nf, nc) = back::cut(front, None);
    let r = back::rhythm(front, nf, nc, params);
    let beats = &r.beats_t;
    if beats.len() <= params.meter_min_beats {
        return Ok(());
    }
    let ctimes = &r.ctimes;
    let bi: Vec<usize> = beats
        .iter()
        .map(|&t| searchsorted(ctimes, t).min(ctimes.len() - 1))
        .collect();
    let chroma = &front.chroma[..nc];
    let mut bchroma: Vec<[f64; 12]> = Vec::with_capacity(bi.len());
    for (i, &a) in bi.iter().enumerate() {
        let c = bi.get(i + 1).copied().unwrap_or(ctimes.len());
        let frames = &chroma[a..c.max(a + 1)];
        let mut v = [0.0; 12];
        for fr in frames {
            v.iter_mut().zip(fr).for_each(|(x, y)| *x += y);
        }
        v.iter_mut().for_each(|x| *x /= frames.len() as f64);
        let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt() + chart_analyzer::front::EPS;
        bchroma.push(v.map(|x| x / norm));
    }
    let n = bi.len();
    let change: Vec<f64> = (0..n)
        .map(|i| {
            if i == 0 {
                0.0
            } else {
                1.0 - bchroma[i]
                    .iter()
                    .zip(&bchroma[i - 1])
                    .map(|(a, b)| a * b)
                    .sum::<f64>()
            }
        })
        .collect();
    let fi: Vec<usize> = beats
        .iter()
        .map(|&t| (t * chart_analyzer::front::FPS) as usize)
        .collect();
    let kick = chart_analyzer::tempo::near_max(&r.odfs.low, &fi, params.near_frames);
    let snare = chart_analyzer::tempo::near_max(&r.odfs.mid, &fi, params.near_frames);
    let bl: Vec<f64> = bi.iter().map(|&i| r.loud01[i]).collect();
    let rise: Vec<f64> = (0..n)
        .map(|i| {
            if i == 0 {
                0.0
            } else {
                (bl[i] - bl[i - 1]).max(0.0)
            }
        })
        .collect();
    let z = |c: &Vec<f64>| -> Vec<f64> {
        let (m, s) = (mean(c), std(c) + chart_analyzer::front::EPS);
        c.iter().map(|v| (v - m) / s).collect()
    };
    let feats: Vec<Vec<f64>> = [change, kick, snare, rise].iter().map(z).collect();
    let y: Vec<f64> = beats
        .iter()
        .map(|&b| {
            f64::from(
                truth
                    .downbeats
                    .iter()
                    .any(|&d| (d - b).abs() <= BEAT_WINDOW),
            )
        })
        .collect();
    fs::write(
        dir.join(format!("{name}.json")),
        serde_json::to_vec(
            &json!({"audio": t.audio.display().to_string(), "t": beats, "f": feats, "y": y,
            "meter": r.meter.beats_per_bar, "n_truth_downbeats": truth.downbeats.len()}),
        )?,
    )?;
    Ok(())
}

/// The beat F that makes a forced grid "usable" (design 5.2, G9).
const USABLE_GRID_F: f64 = 0.5;

fn score(t: &Track, chart: &Chart, row: &mut serde_json::Map<String, Value>) -> Result<()> {
    let est_beats: Vec<f64> = chart.beats.iter().map(|b| b.t).collect();
    if !metrics::is_sorted(&est_beats) {
        bail!("the estimated beats are not in time order");
    }
    let dur = chart.duration.max(1e-9);
    let rate = |s: &[[f64; 2]]| s.len() as f64 / dur;
    let s = &chart.streams;
    row.insert("duration".into(), json!(chart.duration));
    row.insert("bpm".into(), json!(chart.tempo.bpm));
    row.insert("tempo_conf".into(), json!(chart.tempo.confidence));
    row.insert("meter".into(), json!(chart.meter.beats_per_bar));
    row.insert("meter_conf".into(), json!(chart.meter.confidence));
    if AUX.load(Ordering::Relaxed) {
        row.insert("pulse".into(), json!(chart.tempo.confidence));
        row.insert("feel".into(), json!(chart.tempo.feel));
    }
    row.insert("n_beats".into(), json!(chart.beats.len()));
    row.insert(
        "beats_conf_ge_half".into(),
        json!(chart.beats.iter().filter(|b| b.confidence >= 0.5).count()),
    );
    row.insert("drum_weight".into(), json!(chart.drum_weight));
    row.insert("rate_low".into(), json!(rate(&s.low.events)));
    row.insert("rate_mid".into(), json!(rate(&s.mid.events)));
    row.insert("rate_high".into(), json!(rate(&s.high.events)));
    row.insert("rate_harmonic".into(), json!(rate(&s.harmonic.events)));
    let lead: Vec<Option<&str>> = chart.lead.iter().map(|l| l.stream.as_deref()).collect();
    row.insert(
        "lead_switches_per_min".into(),
        json!(metrics::lead_switches_per_minute(&lead, chart.duration)),
    );
    if !chart.beats.is_empty() {
        let low = chart.beats.iter().filter(|b| b.confidence < 0.5).count();
        row.insert(
            "low_conf_share".into(),
            json!(low as f64 / chart.beats.len() as f64),
        );
    }
    match &t.truth {
        Truth::None => {}
        Truth::BeatsFile(_) | Truth::CorpusJson(_) => {
            let truth = match &t.truth {
                Truth::BeatsFile(p) => read_beats_file(p)?,
                Truth::CorpusJson(p) => read_corpus_truth(p)?,
                _ => unreachable!(),
            };
            row.insert("n_beats_truth".into(), json!(truth.beats.len()));
            // Before the early return: a rubato piece has true sections and no beats to score.
            let est_starts: Vec<f64> = chart.sections.iter().map(|x| x.start).collect();
            if let Some((p, r)) =
                metrics::section_scores(&est_starts, &truth.sections, chart.duration)
            {
                row.insert("section_p".into(), json!(p));
                row.insert("section_r".into(), json!(r));
            }
            if truth.beats.len() < 2 {
                return Ok(());
            }
            let mut refs = truth.beats.clone();
            refs.sort_by(f64::total_cmp);
            if let Some(Value::Array(forced)) = row.remove("__forced_beats") {
                let forced: Vec<f64> = forced.iter().filter_map(Value::as_f64).collect();
                row.insert(
                    "usable_grid".into(),
                    json!(f64::from(metrics::beat_f(&refs, &forced) >= USABLE_GRID_F)),
                );
            }
            if AUX.load(Ordering::Relaxed)
                && let Some(want) = t.cell.strip_prefix("ballroom/").map(|style| {
                    if style == "Waltz" || style == "VienneseWaltz" {
                        3
                    } else {
                        4
                    }
                })
            {
                let bins = metrics::reliability_bins(
                    &[chart.meter.confidence],
                    &[chart.meter.beats_per_bar == want],
                );
                row.insert(
                    "meter_ece_bins".into(),
                    Value::Array(bins.iter().map(|b| json!([b.n, b.conf, b.hit])).collect()),
                );
            }
            let c = metrics::continuity(&refs, &est_beats);
            row.insert("beat_f".into(), json!(metrics::beat_f(&refs, &est_beats)));
            row.insert("cmlc".into(), json!(c.cml_c));
            row.insert("cmlt".into(), json!(c.cml_t));
            row.insert("amlc".into(), json!(c.aml_c));
            row.insert("amlt".into(), json!(c.aml_t));
            row.insert(
                "info_gain".into(),
                json!(metrics::information_gain(
                    &refs,
                    &est_beats,
                    metrics::IG_BINS
                )),
            );
            if let Some(skew) = metrics::ibi_skew(&refs) {
                // The truth tempo is the median interval; when the mean one is more than 4 % away
                // (rubato), Acc1 and Acc2 mean little on this track.
                row.insert("truth_ibi_skew".into(), json!(skew));
                row.insert(
                    "ibi_skew_flag".into(),
                    json!(f64::from(skew > metrics::TEMPO_TOL)),
                );
            }
            if let Some(truth_bpm) = metrics::truth_tempo(&refs) {
                let class = metrics::tempo_class(chart.tempo.bpm, truth_bpm);
                row.insert("truth_bpm".into(), json!(truth_bpm));
                row.insert(
                    "tempo_acc1".into(),
                    json!(f64::from(metrics::tempo_acc1(chart.tempo.bpm, truth_bpm))),
                );
                row.insert(
                    "tempo_acc2".into(),
                    json!(f64::from(metrics::tempo_acc2(chart.tempo.bpm, truth_bpm))),
                );
                row.insert("tempo_class".into(), json!(class.name()));
            }
            if !truth.downbeats.is_empty() {
                let est_down: Vec<f64> = chart
                    .beats
                    .iter()
                    .filter(|b| b.pos == 0)
                    .map(|b| b.t)
                    .collect();
                row.insert(
                    "down_f".into(),
                    json!(metrics::beat_f(&truth.downbeats, &est_down)),
                );
            }
            let hits = metrics::beat_hits(&refs, &est_beats);
            let conf: Vec<f64> = chart.beats.iter().map(|b| b.confidence).collect();
            let bins = metrics::reliability_bins(&conf, &hits);
            row.insert(
                "ece_bins".into(),
                Value::Array(bins.iter().map(|b| json!([b.n, b.conf, b.hit])).collect()),
            );
        }
        Truth::OnsetsCsv(p) => {
            let truth = read_onsets_csv(p)?;
            row.insert("n_onsets_truth".into(), json!(truth.len()));
            let harmonic = times(&s.harmonic.events);
            let mid = times(&s.mid.events);
            // The analyzer's onsets: the union of the harmonic and mid streams, those closer than
            // 30 ms merged (the same rule as for the truth).
            let union = metrics::merge_close(&[harmonic.as_slice(), mid.as_slice()].concat(), 0.03);
            for (name, est) in [("union", &union), ("harmonic", &harmonic), ("mid", &mid)] {
                let (prf, off) = metrics::onset_f(&truth, est, metrics::ONSET_WINDOW);
                row.insert(format!("onset_f_{name}"), json!(prf.f));
                row.insert(format!("onset_p_{name}"), json!(prf.p));
                row.insert(format!("onset_r_{name}"), json!(prf.r));
                row.insert(
                    format!("onset_offset_ms_{name}"),
                    opt(off.map(|o| o * 1000.0)),
                );
            }
        }
    }
    Ok(())
}

/// The hash of `library_diff`: FNV-1a 64 of the path text, in hex.
fn hash_of(path: &str) -> String {
    format!("{:016x}", metrics::fnv1a(path.as_bytes()))
}

/// The `Front` of the audio file at `path`, as `analyze_file_with` makes it before its back end.
fn front_of_file(fsio: &FsIo, path: &Path, params: &Params) -> Result<Front> {
    let mut builder = FrontBuilder::with_params(BLOCK, params);
    decode::decode_with(fsio, path, &AtomicBool::new(false), &mut |s| {
        builder.push(s)
    })?;
    Ok(builder.finish())
}

/// The chart of a track through the `Front` cache: the cached `Front` if it is there (made and kept
/// if not), then `back()`. The chart is `analyze_file_with`'s, to the byte but for `analysis_seconds`
/// (`tests` in `support/front_cache.rs` and the identity run of stage P).
fn chart_through_cache(
    fsio: &FsIo,
    t: &Track,
    cache: &FrontCache,
    params: &Params,
    row: &mut serde_json::Map<String, Value>,
    measure: bool,
    prior: Option<&SemanticPrior>,
) -> Result<Chart> {
    let name = hash_of(&t.audio.display().to_string());
    let front = match cache.load(&name)? {
        Some(f) => {
            row.insert("front_cache".into(), json!("hit"));
            f
        }
        None => {
            let f = front_of_file(fsio, &t.audio, params)?;
            cache.store(&name, &f)?;
            row.insert("front_cache".into(), json!("built"));
            f
        }
    };
    let mut chart = if measure || AUX.load(Ordering::Relaxed) {
        let (chart, diag) = back::back_with_diag(&front, None, params);
        if measure {
            record_measure(row, &diag, params);
        }
        if let Some(dir) = BEAT_FEATURES.get() {
            dump_beat_features(&front, params, t, dir, &name)?;
        }
        if AUX.load(Ordering::Relaxed) {
            if let Some(o) = &diag.octave {
                row.insert("slow_taken".into(), json!(f64::from(o.slow_taken)));
                row.insert(
                    "feel_fast_fired".into(),
                    json!(f64::from(o.feel_fast_fired)),
                );
                row.insert("song_feel".into(), json!(o.song_feel));
            }
            // The fixed label of G9: the grid that `min_pulse = 0` forces, at the run's other values.
            let forced = Params {
                min_pulse: 0.0,
                ..params.clone()
            };
            let beats: Vec<f64> = back::back_with(&front, None, &forced)
                .beats
                .iter()
                .map(|b| b.t)
                .collect();
            row.insert("__forced_beats".into(), json!(beats));
        }
        chart
    } else {
        back::back_with_prior(&front, None, prior, params)
    };
    chart.title = t
        .audio
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    chart.audio = t.audio.display().to_string();
    Ok(chart)
}

/// `drum_measure` of the row: the song's drum measure the drum weight is made from (the diagnostics'
/// `drum_measures` entry of `Params::drum_stream`), for the AUC of drum against drumless cells.
fn record_measure(
    row: &mut serde_json::Map<String, Value>,
    diag: &chart_analyzer::diag::Diagnostics,
    params: &Params,
) {
    row.insert(
        "drum_measure".into(),
        json!(diag.drum_measures[params.drum_stream.min(1)]),
    );
}

/// The bundle of the track against its chart (see `--check-bundle` at the top of this file).
fn check_bundle_row(
    fsio: &FsIo,
    t: &Track,
    params: &Params,
    row: &mut serde_json::Map<String, Value>,
    prior: Option<&SemanticPrior>,
) -> Result<()> {
    let front = front_of_file(fsio, &t.audio, params)?;
    let mut bundle = back::back_bundle_with_prior(&front, None, prior, params);
    let mut chart = back::back_with_prior(&front, None, prior, params);
    let valid = bundle.validate();
    // What the meter search (`Params::enable_odd_meter`) made of the track: its meters in order, and
    // whether it moved the tempo by 3/2.
    let meters: Vec<String> = bundle
        .motion
        .meter_segments
        .iter()
        .map(|s| format!("{}/{}", s.numerator, s.denominator))
        .collect();
    row.insert("meters".into(), json!(meters.join("+")));
    row.insert("meter_segments".into(), json!(meters.len()));
    row.insert(
        "scaled_3_over_2".into(),
        json!(bundle.tempo.adjustments.scaled_3_over_2),
    );
    row.insert("bundle_valid".into(), json!(valid.is_ok()));
    if let Err(e) = &valid {
        row.insert("bundle_error".into(), json!(e));
    }
    bundle.analysis_seconds = 0.0;
    chart.analysis_seconds = 0.0;
    let mut made = bundle.to_chart();
    made.analysis_seconds = 0.0;
    row.insert(
        "bundle_chart_equal".into(),
        json!(serde_json::to_vec(&made)? == serde_json::to_vec(&chart)?),
    );
    // The frames the pitch gate on loudness leaves, against the ones the share test then drops.
    let open = Params {
        pitch_inband_min_share: 0.0,
        ..params.clone()
    };
    let loose = front_of_file(fsio, &t.audio, &open)?;
    let frames = front.dominant_pitch.len();
    let has = |p: &u8| *p != chart_analyzer::front::NO_PITCH;
    let passing = loose.dominant_pitch.iter().filter(|p| has(p)).count();
    let rejected = loose
        .dominant_pitch
        .iter()
        .zip(&front.dominant_pitch)
        .filter(|&(l, k)| has(l) && !has(k))
        .count();
    row.insert("pitch_frames".into(), json!(frames));
    row.insert("pitch_passing".into(), json!(passing));
    row.insert("pitch_share_rejected".into(), json!(rejected));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_track(
    fsio: &FsIo,
    t: &Track,
    dump: Dumps,
    params: &Params,
    cache: Option<&FrontCache>,
    measure: bool,
    check_bundle: bool,
    priors: Option<&PriorTable>,
) -> Value {
    let mut row = serde_json::Map::new();
    let prior = priors.and_then(|p| p.get(t, &hash_of(&t.audio.display().to_string())));
    row.insert("prior_mode".into(), json!(priors::mode(priors, prior)));
    row.insert("dataset".into(), json!(t.dataset));
    row.insert("cell".into(), json!(t.cell));
    row.insert("sub_cell".into(), json!(t.sub));
    row.insert("split".into(), json!(t.split));
    row.insert("audio".into(), json!(t.audio.display().to_string()));
    row.insert("drums".into(), json!(t.drums.name()));
    let (cpu0, wall0) = (runtime::thread_cpu_seconds(), Instant::now());
    // The analysis and the scoring both run under `catch_unwind`: a panic in either is one failed
    // track (an `error` in its row), never the end of the run.
    let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<()> {
        let chart = match (cache, measure) {
            (None, false) => {
                analyze_file_with_prior(fsio, &t.audio, &AtomicBool::new(false), prior, params)?
            }
            // One analysis that also gives the diagnostics: its chart is the normal one to the byte.
            (None, true) => {
                let (chart, diag) =
                    analyze_file_diag(fsio, &t.audio, &AtomicBool::new(false), params)?;
                record_measure(&mut row, &diag, params);
                chart
            }
            (Some(c), _) => chart_through_cache(fsio, t, c, params, &mut row, measure, prior)?,
        };
        let (cpu, wall) = (
            runtime::thread_cpu_seconds() - cpu0,
            wall0.elapsed().as_secs_f64(),
        );
        // `analysis_seconds`: the user and system CPU of this thread over decoding and analysis.
        row.insert("analysis_seconds".into(), json!(cpu));
        row.insert("wall_seconds".into(), json!(wall));
        if chart.duration > 0.0 {
            row.insert("cpu_per_minute".into(), json!(cpu / chart.duration * 60.0));
        }
        // The chart without the wall time it took, as bytes: the same analyzer gives the same ones.
        let mut stable = chart.clone();
        stable.analysis_seconds = 0.0;
        let bytes = serde_json::to_vec(&stable)?;
        row.insert(
            "chart_fnv".into(),
            json!(format!("{:016x}", metrics::fnv1a(&bytes))),
        );
        let name = hash_of(&t.audio.display().to_string());
        if let Some(dir) = C2_DUMP.get() {
            c2_dump_track(fsio, t, params, dir)?;
        }
        if let Some(dir) = dump.charts {
            fs::write(dir.join(format!("{name}.json")), &bytes)?;
        }
        if let Some(dir) = dump.bundles {
            // The bundle of the file, as the player's own entry point makes it, without its
            // timing. Its `to_chart()` is the chart above but for `analysis_seconds`.
            let mut bundle = chart_analyzer::analyze_file_bundle_with_prior(
                fsio,
                &t.audio,
                &AtomicBool::new(false),
                prior,
                params,
            )?;
            bundle.analysis_seconds = 0.0;
            let bytes = serde_json::to_vec(&bundle)?;
            row.insert(
                "bundle_fnv".into(),
                json!(format!("{:016x}", metrics::fnv1a(&bytes))),
            );
            fs::write(dir.join(format!("{name}.json")), &bytes)?;
        }
        if let Some(dir) = dump.diagnostics {
            // The diagnostics' own analysis: its chart must be the normal one, byte for byte.
            let (mut again, diag) =
                analyze_file_diag(fsio, &t.audio, &AtomicBool::new(false), params)?;
            again.analysis_seconds = 0.0;
            if serde_json::to_vec(&again)? != bytes {
                bail!("the chart of the diagnostics' analysis differs from the normal one");
            }
            fs::write(dir.join(format!("{name}.json")), serde_json::to_vec(&diag)?)?;
        }
        if check_bundle {
            check_bundle_row(fsio, t, params, &mut row, prior)?;
        }
        score(t, &chart, &mut row)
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

/// Where `run_track` writes the charts and the diagnostics, when asked to.
#[derive(Clone, Copy)]
struct Dumps<'a> {
    charts: Option<&'a Path>,
    bundles: Option<&'a Path>,
    diagnostics: Option<&'a Path>,
}

// ---- the summary ----------------------------------------------------------------------------

/// `(key in the summary, field in the row, only on cells tagged without drums)`.
const METRICS: &[(&str, &str, bool)] = &[
    ("tempo_acc1", "tempo_acc1", false),
    ("tempo_acc2", "tempo_acc2", false),
    ("beat_f", "beat_f", false),
    ("cmlc", "cmlc", false),
    ("cmlt", "cmlt", false),
    ("amlc", "amlc", false),
    ("amlt", "amlt", false),
    ("info_gain", "info_gain", false),
    ("down_f", "down_f", false),
    ("onset_f_union", "onset_f_union", false),
    ("onset_f_harmonic", "onset_f_harmonic", false),
    ("onset_f_mid", "onset_f_mid", false),
    ("onset_offset_ms_union", "onset_offset_ms_union", false),
    ("phantom_low", "rate_low", true),
    ("phantom_mid", "rate_mid", true),
    ("phantom_high", "rate_high", true),
    ("low_conf_share", "low_conf_share", false),
    ("beats_conf_ge_half", "beats_conf_ge_half", false),
    ("n_beats", "n_beats", false),
    ("section_p", "section_p", false),
    ("section_r", "section_r", false),
    ("lead_switches_per_min", "lead_switches_per_min", false),
    ("ibi_skew_flag", "ibi_skew_flag", false),
    ("analysis_seconds", "analysis_seconds", false),
    ("cpu_per_minute", "cpu_per_minute", false),
];

fn field(row: &Value, k: &str) -> Option<f64> {
    row.get(k).and_then(Value::as_f64)
}

/// The drum tag of a row: the tag recorded in it, unless the owner ruled on the track by listening
/// (`data::owner_drums`), so that rows of earlier runs read as the ruling says.
fn drums_of(row: &Value) -> &str {
    data::recorded_drums(str_field(row, "audio"), str_field(row, "drums"))
}

fn str_field<'a>(row: &'a Value, k: &str) -> &'a str {
    row.get(k).and_then(Value::as_str).unwrap_or("")
}

fn row_bins(row: &Value) -> Option<[Bin; ECE_BINS]> {
    let a = row.get("ece_bins")?.as_array()?;
    let mut bins = [Bin::default(); ECE_BINS];
    for (b, v) in bins.iter_mut().zip(a) {
        let v: Vec<f64> = v.as_array()?.iter().filter_map(Value::as_f64).collect();
        *b = Bin {
            n: *v.first()?,
            conf: *v.get(1)?,
            hit: *v.get(2)?,
        };
    }
    Some(bins)
}

fn sum_bins(rows: &[&[Bin; ECE_BINS]]) -> [Bin; ECE_BINS] {
    let mut out = [Bin::default(); ECE_BINS];
    for r in rows {
        for (o, b) in out.iter_mut().zip(r.iter()) {
            o.n += b.n;
            o.conf += b.conf;
            o.hit += b.hit;
        }
    }
    out
}

/// The summary of a group of rows: counts, the mean of each metric with its bootstrap 95 %
/// interval over tracks, the tempo classes, and the ECE (beats pooled) with an interval from
/// resampling tracks.
fn summarise(key: &str, rows: &[&Value]) -> Value {
    let ok: Vec<&Value> = rows
        .iter()
        .copied()
        .filter(|r| r.get("error").is_none())
        .collect();
    let mut m = serde_json::Map::new();
    for &(name, f, nodrum_only) in METRICS {
        let vals: Vec<f64> = ok
            .iter()
            .filter(|r| !nodrum_only || drums_of(r) == "no")
            .filter_map(|r| field(r, f))
            .collect();
        let Some(mean) = metrics::mean(&vals) else {
            continue;
        };
        let seed = metrics::fnv1a(format!("{key}/{name}").as_bytes());
        let ci = metrics::mean_ci(&vals, BOOTSTRAP_REPS, seed);
        m.insert(
            name.into(),
            json!({"n": vals.len(), "mean": mean, "lo": ci.map(|c| c.0), "hi": ci.map(|c| c.1)}),
        );
    }
    let mut classes = serde_json::Map::new();
    for c in TempoClass::ALL {
        let n = ok
            .iter()
            .filter(|r| str_field(r, "tempo_class") == c.name())
            .count();
        classes.insert(c.name().into(), json!(n));
    }
    let tracks_bins: Vec<[Bin; ECE_BINS]> = ok.iter().filter_map(|r| row_bins(r)).collect();
    let ece = {
        let all: Vec<&[Bin; ECE_BINS]> = tracks_bins.iter().collect();
        metrics::ece(&sum_bins(&all)).map(|value| {
            let seed = metrics::fnv1a(format!("{key}/ece").as_bytes());
            let ci = metrics::bootstrap_ci(&tracks_bins, BOOTSTRAP_REPS, seed, |s| {
                metrics::ece(&sum_bins(s))
            });
            json!({
                "value": value,
                "lo": ci.map(|c| c.0),
                "hi": ci.map(|c| c.1),
                "beats": all.iter().flat_map(|b| b.iter()).map(|b| b.n).sum::<f64>(),
                "tracks": tracks_bins.len(),
            })
        })
    };
    json!({
        "n": rows.len(),
        "failed": rows.len() - ok.len(),
        "tempo_classes": classes,
        "metrics": m,
        "ece": ece,
    })
}

/// The groups of the summary: each cell, then each dataset (`*dataset`) and everything (`*all`).
fn group_keys(row: &Value) -> Vec<String> {
    let mut keys = vec![
        str_field(row, "cell").to_string(),
        format!("*{}", str_field(row, "dataset")),
        "*all".to_string(),
    ];
    // An information-only sub-cell (the ASAP composer).
    if let Some(sub) = row.get("sub_cell").and_then(Value::as_str) {
        keys.push(sub.to_string());
    }
    keys
}

fn summarise_all(rows: &[Value]) -> Value {
    let mut groups: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
    for r in rows {
        for k in group_keys(r) {
            groups.entry(k).or_default().push(r);
        }
    }
    let mut cells = serde_json::Map::new();
    for (key, rs) in &groups {
        let mut subsets = serde_json::Map::new();
        for subset in ["all", "dev", "test"] {
            let sel: Vec<&Value> = rs
                .iter()
                .copied()
                .filter(|r| subset == "all" || str_field(r, "split") == subset)
                .collect();
            if !sel.is_empty() {
                subsets.insert(subset.into(), summarise(&format!("{key}/{subset}"), &sel));
            }
        }
        cells.insert(key.clone(), Value::Object(subsets));
    }
    Value::Object(cells)
}

fn cellv(s: &Value, name: &str) -> String {
    match s
        .pointer(&format!("/metrics/{name}/mean"))
        .and_then(Value::as_f64)
    {
        Some(v) => format!("{v:.3}"),
        None => "–".into(),
    }
}

fn cellv1(s: &Value, name: &str) -> String {
    match s
        .pointer(&format!("/metrics/{name}/mean"))
        .and_then(Value::as_f64)
    {
        Some(v) => format!("{v:.1}"),
        None => "–".into(),
    }
}

fn markdown(cells: &Value, run: &Value) -> String {
    let mut out = String::from("# eval summary\n\n");
    out.push_str(&format!("run: {run}\n\n"));
    out.push_str(
        "Means over tracks (bootstrap intervals are in `summary.json`). Tempo classes ok/double/\
         half/other/none. skew: share of tracks whose mean inter-beat interval is more than 4 % from the \
         median one (the truth tempo is the median, so Acc1/Acc2 are doubtful there). Phantom: events per second of the low/mid/high streams on cells tagged \
         without drums. ECE: beats pooled, with the 95 % bootstrap interval over tracks.\n",
    );
    for subset in ["all", "dev", "test"] {
        out.push_str(&format!("\n## subset: {subset}\n\n"));
        out.push_str(
            "| cell | n | fail | Acc1 | Acc2 | classes | beat F | CMLt | AMLt | IG | down F | \
             onset F u/h/m | offset ms | phantom l/m/h | low-conf | beats / conf>=.5 | section P/R | lead/min | skew | ECE | cpu s |\n\
             |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
        );
        let Some(map) = cells.as_object() else {
            continue;
        };
        for (cell, subsets) in map {
            let Some(s) = subsets.get(subset) else {
                continue;
            };
            let cls = TempoClass::ALL
                .iter()
                .map(|c| {
                    s.pointer(&format!("/tempo_classes/{}", c.name()))
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        .to_string()
                })
                .collect::<Vec<_>>()
                .join("/");
            let ece = match s.get("ece").filter(|e| !e.is_null()) {
                Some(e) => format!(
                    "{:.3} [{:.3}, {:.3}]",
                    e["value"].as_f64().unwrap_or(f64::NAN),
                    e["lo"].as_f64().unwrap_or(f64::NAN),
                    e["hi"].as_f64().unwrap_or(f64::NAN)
                ),
                None => "–".into(),
            };
            out.push_str(&format!(
                "| {cell} | {} | {} | {} | {} | {cls} | {} | {} | {} | {} | {} | {}/{}/{} | {} | {}/{}/{} | {} | {} / {} | {}/{} | {} | {} | {ece} | {} |\n",
                s["n"], s["failed"],
                cellv(s, "tempo_acc1"), cellv(s, "tempo_acc2"), cellv(s, "beat_f"),
                cellv(s, "cmlt"), cellv(s, "amlt"), cellv(s, "info_gain"), cellv(s, "down_f"),
                cellv(s, "onset_f_union"), cellv(s, "onset_f_harmonic"), cellv(s, "onset_f_mid"),
                cellv(s, "onset_offset_ms_union"),
                cellv(s, "phantom_low"), cellv(s, "phantom_mid"), cellv(s, "phantom_high"),
                cellv(s, "low_conf_share"),
                cellv1(s, "n_beats"), cellv1(s, "beats_conf_ge_half"),
                cellv(s, "section_p"), cellv(s, "section_r"), cellv(s, "lead_switches_per_min"),
                cellv(s, "ibi_skew_flag"), cellv(s, "analysis_seconds"),
            ));
        }
    }
    out
}

/// `(metric, step, floor)` of the tolerance table: the tolerance is the half-width of the
/// 95 % bootstrap interval of the cell mean, rounded up to `step`, and at least `floor`.
const TOLERANCES: &[(&str, f64, f64)] = &[
    ("tempo_acc1", 0.005, 0.01),
    ("tempo_acc2", 0.005, 0.01),
    ("beat_f", 0.005, 0.01),
    ("cmlt", 0.005, 0.01),
    ("amlt", 0.005, 0.01),
    ("info_gain", 0.005, 0.01),
    ("down_f", 0.005, 0.01),
    ("onset_f_union", 0.005, 0.01),
    ("onset_f_harmonic", 0.005, 0.01),
    ("section_p", 0.005, 0.01),
    ("section_r", 0.005, 0.01),
    ("phantom_low", 0.05, 0.1),
    ("phantom_mid", 0.05, 0.1),
    ("phantom_high", 0.05, 0.1),
    ("low_conf_share", 0.005, 0.01),
];

/// The tolerance table for later stages: per cell (subset `all`) the mean of each metric and the
/// tolerance by the rule above. A cell of fewer than 4 tracks has no tolerance (its interval says
/// nothing); the runtime ceiling is 1.5 times the baseline CPU per minute of audio (plan, section 3).
fn tolerance_markdown(cells: &Value) -> String {
    let mut out = String::from("| cell | n |");
    for (m, _, _) in TOLERANCES {
        out.push_str(&format!(" {m} |"));
    }
    out.push_str(" ECE | cpu s/min (ceiling x1.5) |\n|---|---|");
    out.push_str(&"---|".repeat(TOLERANCES.len() + 2));
    out.push('\n');
    let Some(map) = cells.as_object() else {
        return out;
    };
    for (cell, subsets) in map {
        let Some(s) = subsets.get("all") else {
            continue;
        };
        let n = s["n"].as_u64().unwrap_or(0);
        out.push_str(&format!("| {cell} | {n} |"));
        for &(m, step, floor) in TOLERANCES {
            let e = s.pointer(&format!("/metrics/{m}"));
            let mean = e.and_then(|e| e["mean"].as_f64());
            let (lo, hi) = (
                e.and_then(|e| e["lo"].as_f64()),
                e.and_then(|e| e["hi"].as_f64()),
            );
            match (mean, lo, hi) {
                (Some(mean), Some(lo), Some(hi)) if n >= 4 => {
                    let tol = (((hi - lo) / 2.0 / step).ceil() * step).max(floor);
                    out.push_str(&format!(" {mean:.3} ±{tol:.3} |"));
                }
                (Some(mean), ..) => out.push_str(&format!(" {mean:.3} (n<4) |")),
                _ => out.push_str(" – |"),
            }
        }
        match s.get("ece").filter(|e| !e.is_null()) {
            Some(e) if n >= 4 => {
                let (v, lo, hi) = (e["value"].as_f64(), e["lo"].as_f64(), e["hi"].as_f64());
                match (v, lo, hi) {
                    (Some(v), Some(lo), Some(hi)) => {
                        let tol = (((hi - lo) / 2.0 / 0.005).ceil() * 0.005).max(0.01);
                        out.push_str(&format!(" {v:.3} ±{tol:.3} |"));
                    }
                    _ => out.push_str(" – |"),
                }
            }
            _ => out.push_str(" – |"),
        }
        match s
            .pointer("/metrics/cpu_per_minute/mean")
            .and_then(Value::as_f64)
        {
            Some(c) => out.push_str(&format!(" {c:.2} ({:.2}) |\n", c * 1.5)),
            None => out.push_str(" – |\n"),
        }
    }
    out
}

fn write_summary(out_dir: &Path, rows: &[Value], run: Value) -> Result<()> {
    let cells = summarise_all(rows);
    let md = markdown(&cells, &run);
    fs::write(out_dir.join("tolerances.md"), tolerance_markdown(&cells))?;
    fs::write(
        out_dir.join("summary.json"),
        serde_json::to_vec_pretty(&json!({"run": run, "cells": cells}))?,
    )?;
    fs::write(out_dir.join("summary.md"), md)?;
    Ok(())
}

/// The identity of a run, `OUT/run_meta.json`: what its rows depend on besides the tracks. A run
/// that resumes into a folder with another identity (a no-prior folder given `--priors`, another
/// split or `Params`) is refused.
fn run_meta(a: &Args, params: &Params) -> Result<Value> {
    let priors_sha = match &a.priors {
        Some(path) => {
            use sha2::{Digest, Sha256};
            let bytes = fs::read(path).with_context(|| path.display().to_string())?;
            Some(format!("{:x}", Sha256::digest(&bytes)))
        }
        None => None,
    };
    Ok(json!({
        "prior_mode": if a.priors.is_some() { "priors" } else { "none" },
        "priors_sha256": priors_sha,
        "split_file": a.split_file.as_ref().map(|p| p.display().to_string()),
        "split": a.split,
        "split_sha256": a.pinned.as_ref().map(|_| guard::SPLIT_SHA256),
        "manifest_sha256": a.pinned.as_ref().map(|_| guard::MANIFEST_SHA256),
        "subset": a.subset,
        "datasets": a.datasets,
        "cells": a.cells,
        "config_hash": format!("{:016x}", metrics::fnv1a(format!("{params:?}").as_bytes())),
    }))
}

/// Whether a run with identity `new` may write into a folder whose `existing` identity is given
/// (`None`: no `run_meta.json`) and that `has_rows`. A fresh run (not `resume`) starts the rows
/// again and may take any folder; a resume must match, the identity of the folder must be the
/// pinned one (`guard::check_identity`), and a folder with rows and no identity is refused (nothing
/// says what split, manifest or prior its rows were made with).
fn reconcile_meta(
    existing: Option<&Value>,
    new: &Value,
    resume: bool,
    has_rows: bool,
) -> Result<()> {
    if !resume {
        return Ok(());
    }
    if let Some(old) = existing {
        guard::check_identity(Some(old), true)
            .context("--resume into a folder of another identity")?;
    }
    match existing {
        Some(old) if old == new => Ok(()),
        Some(old) => {
            let keys: Vec<&str> = new
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(k, v)| old.get(k.as_str()) != Some(v))
                .map(|(k, _)| k.as_str())
                .collect();
            bail!(
                "--resume into a folder of another run: {} differ(s) (folder: {}, this run: {})",
                keys.join(", "),
                old,
                new
            )
        }
        None if has_rows => {
            bail!(
                "--resume into a folder with rows and no run_meta.json: nothing says which split, manifest or prior its rows were made with"
            )
        }
        None => Ok(()),
    }
}

/// The rows a `--resume` keeps must be dev tracks of the pinned split, each once.
fn check_resumed_rows(pinned: &guard::Pinned, rows: &[Value]) -> Result<()> {
    pinned
        .check_rows(rows.iter().map(|r| str_field(r, "audio")), false)
        .context("--resume: the rows already in the folder are not a dev run")
}

fn write_run_meta(a: &Args, params: &Params, out: &Path) -> Result<()> {
    let new = run_meta(a, params)?;
    let path = out.join("run_meta.json");
    let existing: Option<Value> = fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    reconcile_meta(
        existing.as_ref(),
        &new,
        a.resume,
        out.join("tracks.jsonl").exists(),
    )?;
    fs::write(&path, serde_json::to_vec_pretty(&new)?)?;
    Ok(())
}

fn read_rows(path: &Path) -> Result<Vec<Value>> {
    let text = fs::read_to_string(path)?;
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| Ok(serde_json::from_str(l)?))
        .collect()
}

// ---- main -----------------------------------------------------------------------------------

#[derive(Default)]
struct Args {
    out: Option<PathBuf>,
    manifest: Option<PathBuf>,
    corpus: Option<PathBuf>,
    gtzan_lists: Option<PathBuf>,
    datasets: Vec<String>,
    cells: Vec<String>,
    subset: Option<String>,
    workers: usize,
    limit: Option<usize>,
    resume: bool,
    from_jsonl: Option<PathBuf>,
    make_split: Option<PathBuf>,
    dump_charts: Option<PathBuf>,
    dump_diagnostics: Option<PathBuf>,
    /// `--set name=value`, repeatable.
    sets: Vec<String>,
    /// `--sweep name=v1,v2,...`: one run, in its own folder, per value.
    sweep: Option<String>,
    /// `--grid name=v1,v2,...`, repeatable: one run per point of the product, in its own folder.
    grid: Vec<String>,
    /// `--front-cache DIR`: keep each track's `Front` in DIR and run `back()` from it.
    front_cache: Option<PathBuf>,
    /// `--synthetic DIR`: also analyse the synthetic songs in DIR.
    synthetic: Option<PathBuf>,
    /// `--charts-in-run`: dump the charts into `OUT/<point>/charts`.
    charts_in_run: bool,
    /// `--drum-measure`: put the song's drum measure in each row (`drum_measure`), for the AUC.
    drum_measure: bool,
    /// `--check-bundle`: make, validate and compare the bundle of each track.
    check_bundle: bool,
    /// `--priors FILE`: the semantic priors of the tracks (JSON lines).
    priors: Option<PathBuf>,
    /// `--split-file FILE`: the pinned split the run must use.
    split_file: Option<PathBuf>,
    /// `--allow-unpinned-split`: a priors run without `--split-file`.
    allow_unpinned: bool,
    /// `--split dev`: the only split a run may read.
    split: Option<String>,
    /// `--dump-bundles DIR`: each track's bundle, with its timing zeroed.
    dump_bundles: Option<PathBuf>,
    /// The pinned split, once opened (every run of the analysis opens it).
    pinned: Option<guard::Pinned>,
}

fn parse_args(argv: &[String]) -> Result<Args> {
    let mut a = Args {
        workers: 1,
        ..Args::default()
    };
    let mut it = argv.iter().cloned();
    while let Some(k) = it.next() {
        let mut val = |what: &str| it.next().with_context(|| format!("{k} needs {what}"));
        match k.as_str() {
            "--out" => a.out = Some(val("a directory")?.into()),
            "--manifest" => a.manifest = Some(val("a file")?.into()),
            "--corpus" => a.corpus = Some(val("a directory")?.into()),
            "--gtzan-filtered" => a.gtzan_lists = Some(val("a directory")?.into()),
            "--dataset" => a.datasets.push(val("a name")?),
            "--cell" => a.cells.push(val("a cell")?),
            "--subset" => a.subset = Some(val("dev, test or all")?),
            "--workers" => a.workers = val("a number")?.parse()?,
            "--limit" => a.limit = Some(val("a number")?.parse()?),
            "--resume" => a.resume = true,
            "--from-jsonl" => a.from_jsonl = Some(val("a file")?.into()),
            "--dump-charts" => a.dump_charts = Some(val("a directory")?.into()),
            "--dump-diagnostics" => a.dump_diagnostics = Some(val("a directory")?.into()),
            "--make-split" => a.make_split = Some(val("a file")?.into()),
            "--set" => a.sets.push(val("name=value")?),
            "--sweep" => a.sweep = Some(val("name=v1,v2,...")?),
            "--grid" => a.grid.push(val("name=v1,v2,...")?),
            "--front-cache" => a.front_cache = Some(val("a directory")?.into()),
            "--synthetic" => a.synthetic = Some(val("a directory")?.into()),
            "--charts-in-run" => a.charts_in_run = true,
            "--drum-measure" => a.drum_measure = true,
            "--aux" => AUX.store(true, Ordering::Relaxed),
            "--beat-features" => {
                let dir: PathBuf = val("a directory")?.into();
                fs::create_dir_all(&dir)?;
                BEAT_FEATURES.set(dir).ok();
            }
            "--c2-dump" => {
                let dir: PathBuf = val("a directory")?.into();
                fs::create_dir_all(&dir)?;
                C2_DUMP.set(dir).ok();
            }
            "--check-bundle" => a.check_bundle = true,
            "--priors" => a.priors = Some(val("a file")?.into()),
            "--split-file" => a.split_file = Some(val("a file")?.into()),
            "--allow-unpinned-split" => a.allow_unpinned = true,
            "--split" => a.split = Some(val("dev")?),
            "--dump-bundles" => a.dump_bundles = Some(val("a directory")?.into()),
            other => bail!("unknown argument {other}; see the top of eval.rs"),
        }
    }
    Ok(a)
}

/// The tracks of the manifest and the corpus with their splits (over all of them, before any
/// filter), and whether the GTZAN lists were used.
fn load_tracks(a: &Args) -> Result<(Vec<Track>, bool)> {
    let manifest = a
        .manifest
        .clone()
        .unwrap_or_else(|| data::eval_data(DEFAULT_MANIFEST));
    let mut tracks = load_manifest(&manifest)?;
    if let Some(c) = &a.corpus {
        tracks.extend(load_corpus(c)?);
    }
    let lists = a
        .gtzan_lists
        .clone()
        .unwrap_or_else(|| data::eval_data(DEFAULT_GTZAN_LISTS));
    let filter = if lists.join("train_filtered.txt").exists() {
        Some(GtzanFilter::load(&lists)?)
    } else if a.gtzan_lists.is_some() {
        bail!("no train_filtered.txt in {}", lists.display());
    } else {
        None
    };
    assign_splits(&mut tracks, filter.as_ref());
    Ok((tracks, filter.is_some()))
}

/// The synthetic songs of `dir` (`NAME.f32`, little-endian samples at 22050 Hz, with `NAME.truth.json`
/// as the tests of `synthetic_genres` write them) analysed with `params`: `out/synthetic.jsonl` has a
/// row `{name, truth_beats, n_beats, bpm}` per song.
fn run_synthetic(dir: &Path, params: &Params, out: &Path) -> Result<()> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .with_context(|| dir.display().to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "f32"))
        .collect();
    files.sort();
    let mut text = String::new();
    for f in files {
        let bytes = fs::read(&f)?;
        let samples: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect();
        let truth: Value = serde_json::from_slice(&fs::read(f.with_extension("truth.json"))?)?;
        let chart = analyze_with(&samples, params)?;
        let name = f
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let row = json!({
            "name": name,
            "truth_beats": truth["beats"].as_array().map_or(0, Vec::len),
            "n_beats": chart.beats.len(),
            "bpm": chart.tempo.bpm,
        });
        text.push_str(&format!("{row}\n"));
    }
    fs::write(out.join("synthetic.jsonl"), text)?;
    Ok(())
}

/// One run over `tracks` with `params`, into `out`.
#[allow(clippy::too_many_arguments)]
fn run_once(
    a: &Args,
    tracks: &[Track],
    params: &Params,
    sets: &[String],
    out: &Path,
    dump: Dumps,
    cache: Option<&FrontCache>,
    priors: Option<&PriorTable>,
) -> Result<()> {
    let t_start = Instant::now();
    fs::create_dir_all(out)?;
    write_run_meta(a, params, out)?;
    let in_run = out.join("charts");
    let dump = if a.charts_in_run && dump.charts.is_none() {
        Dumps {
            charts: Some(&in_run),
            ..dump
        }
    } else {
        dump
    };
    for d in [dump.charts, dump.bundles, dump.diagnostics]
        .into_iter()
        .flatten()
    {
        fs::create_dir_all(d)?;
    }
    let mut tracks: Vec<Track> = tracks
        .iter()
        .filter(|t| {
            (a.datasets.is_empty() || a.datasets.contains(&t.dataset))
                && (a.cells.is_empty() || a.cells.contains(&t.cell))
                && a.subset
                    .as_deref()
                    .is_none_or(|s| s == "all" || s == t.split)
        })
        .cloned()
        .collect();
    if let Some(n) = a.limit {
        tracks.truncate(n);
    }
    // The rows to be made: dev tracks of the pinned split, each once; a run with no filter covers
    // the whole of dev.
    if let Some(pinned) = &a.pinned {
        let whole = a.datasets.is_empty()
            && a.cells.is_empty()
            && a.limit.is_none()
            && !a.resume
            && a.corpus.is_some();
        pinned.check_rows(tracks.iter().filter_map(|t| t.audio.to_str()), whole)?;
    }
    let jsonl_path = out.join("tracks.jsonl");
    let mut rows = vec![];
    if a.resume && jsonl_path.exists() {
        rows = read_rows(&jsonl_path)?;
        if let Some(pinned) = &a.pinned {
            check_resumed_rows(pinned, &rows)?;
        }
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
    // The biggest files first, so that the last workers do not each wait on a long track.
    tracks.sort_by_key(|t| std::cmp::Reverse(fs::metadata(&t.audio).map_or(0, |m| m.len())));
    let total = tracks.len();
    let mut writer = BufWriter::new(
        fs::OpenOptions::new()
            .create(true)
            .append(a.resume)
            .write(true)
            .truncate(!a.resume)
            .open(&jsonl_path)?,
    );
    let next = AtomicUsize::new(0);
    let (tx, rx) = mpsc::channel::<Value>();
    let workers = a.workers.max(1);
    thread::scope(|scope| {
        for _ in 0..workers {
            let tx = tx.clone();
            let (tracks, next) = (&tracks, &next);
            scope.spawn(move || {
                let fsio = FsIo::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(t) = tracks.get(i) else { break };
                    if tx
                        .send(run_track(
                            &fsio,
                            t,
                            dump,
                            params,
                            cache,
                            a.drum_measure,
                            a.check_bundle,
                            priors,
                        ))
                        .is_err()
                    {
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
    let cells: BTreeSet<&str> = rows.iter().map(|r| str_field(r, "cell")).collect();
    let run = json!({
        "tracks": rows.len(),
        "cells": cells.len(),
        "workers": workers,
        "set": sets,
        "front_cache": cache.is_some(),
        "prior_mode": if priors.is_some() { "priors" } else { "none" },
        "priors": a.priors.as_ref().map(|p| p.display().to_string()),
        "split_file": a.split_file.as_ref().map(|p| p.display().to_string()),
        "config_hash": format!("{:016x}", metrics::fnv1a(format!("{params:?}").as_bytes())),
        "wall_seconds": t_start.elapsed().as_secs_f64(),
        "peak_rss_mib": runtime::peak_rss_mib(),
        "analysis_cpu_seconds": rows.iter().filter_map(|r| field(r, "analysis_seconds")).sum::<f64>(),
    });
    write_summary(out, &rows, run)?;
    if let Some(dir) = &a.synthetic {
        run_synthetic(dir, params, out)?;
    }
    eprintln!("done: {} rows in {}", rows.len(), out.display());
    Ok(())
}

/// `eval make-folds --split-file S --manifest M --corpus DIR --out FILE [--seed N]`: writes the outer
/// folds of Phase 5 (`select::folds_document`) for the 864 dev tracks of the pinned split. The tracks
/// are made by the code's rule and must be the pinned split's dev tracks, group for group.
fn make_folds_command(argv: &[String]) -> Result<()> {
    let mut a = Args::default();
    let (mut out, mut seed) = (None::<PathBuf>, select::DEFAULT_FOLDS_SEED);
    let mut it = argv.iter().cloned();
    while let Some(k) = it.next() {
        let mut val = |what: &str| it.next().with_context(|| format!("{k} needs {what}"));
        match k.as_str() {
            "--split-file" => a.split_file = Some(val("a file")?.into()),
            "--manifest" => a.manifest = Some(val("a file")?.into()),
            "--corpus" => a.corpus = Some(val("a directory")?.into()),
            "--gtzan-filtered" => a.gtzan_lists = Some(val("a directory")?.into()),
            "--out" => out = Some(val("a file")?.into()),
            "--seed" => seed = val("a number")?.parse()?,
            other => bail!(
                "unknown argument {other}; eval make-folds --split-file S --manifest M --corpus DIR --out FILE [--seed N]"
            ),
        }
    }
    let pinned = guard::open(Some("dev"), a.split_file.as_deref(), a.manifest.as_deref())?;
    let out = out.context("--out FILE is needed")?;
    if a.corpus.is_none() {
        bail!("--corpus DIR is needed: the corpus cell is left out of the folds and listed");
    }
    let (tracks, _) = load_tracks(&a)?;
    let dev: Vec<Track> = tracks.into_iter().filter(|t| t.split == "dev").collect();
    pinned.check_rows(dev.iter().filter_map(|t| t.audio.to_str()), true)?;
    for t in &dev {
        let audio = t.audio.display().to_string();
        if pinned.group_of(&audio) != Some(t.group.as_str()) {
            bail!("{audio}: the group of the code's rule differs from the split file's");
        }
    }
    let doc = select::folds_document(&dev, seed);
    fs::write(&out, serde_json::to_vec_pretty(&doc)?)?;
    println!(
        "{}: hash {}, folds {}",
        out.display(),
        doc["hash"].as_str().unwrap_or(""),
        doc["counts"]["fold"]
    );
    Ok(())
}

fn main() -> Result<()> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match argv.first().map(String::as_str) {
        Some("compare") => {
            if !compare::run(&argv[1..])? {
                std::process::exit(1);
            }
            return Ok(());
        }
        Some("one") => return runtime::one(&argv[1..]),
        Some("ab") => return runtime::ab(&argv[1..]),
        Some("holm") => return holm::run(&argv[1..]),
        Some("make-folds") => return make_folds_command(&argv[1..]),
        Some("select") => {
            if !select::run(&argv[1..])? {
                std::process::exit(1);
            }
            return Ok(());
        }
        _ => {}
    }
    let mut a = parse_args(&argv)?;
    if let Some(jsonl) = &a.from_jsonl {
        let out = a.out.clone().context("--out is needed")?;
        fs::create_dir_all(&out)?;
        let rows = read_rows(jsonl)?;
        write_summary(&out, &rows, json!({"from": jsonl.display().to_string()}))?;
        return Ok(());
    }
    // Names are checked before anything runs: an unknown one is an error, not a silent default.
    let base = params_set::with_sets(&a.sets)?;
    base.validate().context("--set gives an invalid Params")?;
    let points = sweep_points(a.sweep.as_deref(), &a.grid)?;
    for point in &points {
        let mut params = base.clone();
        for (name, v) in point {
            params_set::set(&mut params, name, v)?;
        }
        params
            .validate()
            .with_context(|| format!("{} gives an invalid Params", point_name(point)))?;
    }
    // Validating a point set the literals it names: a run starts from the defaults again.
    params_set::reset_literals(&a.sets)?;
    check_aux_modes(
        AUX.load(Ordering::Relaxed),
        BEAT_FEATURES.get().is_some(),
        a.front_cache.is_some(),
        a.priors.is_some(),
        a.drum_measure,
    )?;
    // A cached Front cannot serve a sweep of a field the front end reads: refused before anything runs.
    let cache = match &a.front_cache {
        None => None,
        Some(dir) => {
            front_cache::refuse_front_fields(
                points.iter().flatten().map(|(name, _)| name.as_str()),
            )?;
            Some(FrontCache::open(dir, &base)?)
        }
    };
    // Every analysis run is on the pinned dev split and nothing else (`support/guard.rs`).
    if a.make_split.is_none() {
        a.pinned = Some(guard::open(
            a.split.as_deref(),
            a.split_file.as_deref(),
            a.manifest.as_deref(),
        )?);
        let split = a.pinned.as_ref().map_or("dev", |p| p.split()).to_string();
        match a.subset.as_deref() {
            None => a.subset = Some(split),
            Some(s) if s == split => {}
            Some(other) => bail!("--subset {other} is refused: a {split} run reads {split} only"),
        }
        if a.dump_bundles.is_some() && (a.front_cache.is_some() || a.synthetic.is_some()) {
            bail!("--dump-bundles does not go with --front-cache or --synthetic");
        }
    } else if a.split.is_some() || a.dump_bundles.is_some() {
        bail!("--make-split takes neither --split nor --dump-bundles");
    }
    let (tracks, gtzan_lists) = load_tracks(&a)?;
    if a.priors.is_some() && (a.drum_measure || a.dump_diagnostics.is_some()) {
        bail!("--priors does not go with --drum-measure or --dump-diagnostics");
    }
    if let Some(split_file) = &a.split_file {
        priors::check_pinned_split(split_file, &tracks, gtzan_lists)
            .context("the split is not the pinned one")?;
    } else if a.priors.is_some() && !a.allow_unpinned && a.make_split.is_none() {
        bail!(
            "a --priors run needs --split-file (the pinned split.json) or --allow-unpinned-split"
        );
    }
    let prior_table = match &a.priors {
        Some(path) => {
            let table = PriorTable::load(path)?;
            table.check_against(&tracks, hash_of)?;
            eprintln!("{} priors from {}", table.len(), path.display());
            Some(table)
        }
        None => None,
    };
    if let Some(path) = &a.make_split {
        write_split(path, &tracks, gtzan_lists)?;
        println!(
            "split written to {}: {} tracks",
            path.display(),
            tracks.len()
        );
        return Ok(());
    }
    let out = a.out.clone().context("--out is needed")?;
    if points.is_empty() {
        return run_once(
            &a,
            &tracks,
            &base,
            &a.sets,
            &out,
            Dumps {
                charts: a.dump_charts.as_deref(),
                bundles: a.dump_bundles.as_deref(),
                diagnostics: a.dump_diagnostics.as_deref(),
            },
            cache.as_ref(),
            prior_table.as_ref(),
        );
    }
    for point in points {
        params_set::reset_literals(&a.sets)?;
        let mut params = base.clone();
        let mut sets = a.sets.clone();
        for (name, v) in &point {
            params_set::set(&mut params, name, v)?;
            sets.push(format!("{name}={v}"));
        }
        let folder = point_name(&point);
        let charts = a.dump_charts.as_ref().map(|d| d.join(&folder));
        let bundles = a.dump_bundles.as_ref().map(|d| d.join(&folder));
        let diagnostics = a.dump_diagnostics.as_ref().map(|d| d.join(&folder));
        run_once(
            &a,
            &tracks,
            &params,
            &sets,
            &out.join(&folder),
            Dumps {
                charts: charts.as_deref(),
                bundles: bundles.as_deref(),
                diagnostics: diagnostics.as_deref(),
            },
            cache.as_ref(),
            prior_table.as_ref(),
        )?;
    }
    Ok(())
}

/// One point of a sweep or a grid: the `(name, value)` of each parameter it sets.
type Point = Vec<(String, String)>;

/// The folder name of a point: `a=v1,b=w1` (a `:` in a value is a `_`).
fn point_name(point: &Point) -> String {
    point
        .iter()
        .map(|(n, v)| params_set::folder_name(n, v))
        .collect::<Vec<_>>()
        .join(",")
}

/// The points of `--sweep name=v1,v2` (one per value) or of the `--grid name=v1,v2` lists (their
/// product, the first list varying slowest); none when neither is given. A grid is one decision,
/// so its points belong in one folder. Both flags together, or a name twice, is an error.
fn sweep_points(sweep: Option<&str>, grid: &[String]) -> Result<Vec<Point>> {
    if sweep.is_some() && !grid.is_empty() {
        bail!("give --sweep or --grid, not both (a grid of one list is a sweep)");
    }
    let lists: Vec<(String, Vec<String>)> = sweep
        .into_iter()
        .chain(grid.iter().map(String::as_str))
        .map(|s| {
            let (name, values) = params_set::split_assignment(s)?;
            let values: Vec<String> = values.split(',').map(str::to_string).collect();
            if values.iter().any(String::is_empty) {
                bail!("{s:?} has an empty value");
            }
            Ok((name.to_string(), values))
        })
        .collect::<Result<_>>()?;
    let mut seen = BTreeSet::new();
    for (name, _) in &lists {
        if !seen.insert(name.as_str()) {
            bail!("--grid names {name} twice");
        }
    }
    let mut points: Vec<Point> = vec![];
    for (i, (name, values)) in lists.iter().enumerate() {
        points = if i == 0 {
            values
                .iter()
                .map(|v| vec![(name.clone(), v.clone())])
                .collect()
        } else {
            points
                .iter()
                .flat_map(|p| {
                    values.iter().map(move |v| {
                        let mut q = p.clone();
                        q.push((name.clone(), v.clone()));
                        q
                    })
                })
                .collect()
        };
    }
    Ok(points)
}

/// The combinations of `--aux` and `--beat-features` that would run without doing what they say: both
/// read the cached Front and go through `back_with_diag`, which takes no prior (a prior run would
/// write `prior_mode` and ignore the prior), and the beat table is written only on that path.
fn check_aux_modes(
    aux: bool,
    beat_features: bool,
    front_cache: bool,
    priors: bool,
    drum_measure: bool,
) -> Result<()> {
    if (aux || beat_features) && !front_cache {
        bail!("--aux and --beat-features read the Front cache: give --front-cache DIR");
    }
    if (aux || beat_features) && priors {
        bail!(
            "--aux and --beat-features do not go with --priors: the diagnostic back end takes no prior"
        );
    }
    if beat_features && !(aux || drum_measure) {
        bail!(
            "--beat-features is written on the diagnostic path: give --aux or --drum-measure with it"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aux_and_beat_features_refuse_the_runs_that_would_ignore_them() {
        // aux, beat_features, front_cache, priors, drum_measure
        assert!(check_aux_modes(false, false, false, true, false).is_ok());
        assert!(check_aux_modes(true, false, true, false, false).is_ok());
        assert!(check_aux_modes(false, true, true, false, true).is_ok());
        assert!(check_aux_modes(true, true, true, false, false).is_ok());
        let e = |r: Result<()>| r.unwrap_err().to_string();
        assert!(e(check_aux_modes(true, false, false, false, false)).contains("--front-cache"));
        assert!(e(check_aux_modes(true, false, true, true, false)).contains("--priors"));
        assert!(e(check_aux_modes(false, true, true, true, true)).contains("--priors"));
        assert!(
            e(check_aux_modes(false, true, true, false, false)).contains("--aux or --drum-measure")
        );
        assert!(e(check_aux_modes(false, true, false, false, true)).contains("--front-cache"));
    }

    #[test]
    fn a_resume_must_match_the_folders_identity() {
        let meta = |mode: &str, sha: Option<&str>| json!({"prior_mode": mode, "priors_sha256": sha, "config_hash": "a", "split": "dev", "split_sha256": guard::SPLIT_SHA256, "manifest_sha256": guard::MANIFEST_SHA256});
        let none = meta("none", None);
        let some = meta("priors", Some("abc"));
        // A fresh run takes any folder; a resume of the same run is fine.
        assert!(reconcile_meta(Some(&none), &some, false, true).is_ok());
        assert!(reconcile_meta(Some(&some), &some, true, true).is_ok());
        // A no-prior folder is never reused by a priors run, nor the other way, nor another file.
        let e = reconcile_meta(Some(&none), &some, true, true)
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("prior_mode") && e.contains("priors_sha256"),
            "{e}"
        );
        assert!(reconcile_meta(Some(&some), &none, true, true).is_err());
        assert!(reconcile_meta(Some(&some), &meta("priors", Some("def")), true, true).is_err());
        let mut other = none.clone();
        other["config_hash"] = json!("b");
        assert!(reconcile_meta(Some(&none), &other, true, true).is_err());
        // A folder that has rows and no identity is refused, with a prior or without.
        assert!(reconcile_meta(None, &some, true, true).is_err());
        assert!(reconcile_meta(None, &some, true, false).is_ok());
        assert!(reconcile_meta(None, &none, true, true).is_err());
        assert!(reconcile_meta(None, &none, true, false).is_ok());
    }

    #[test]
    fn a_resume_refuses_a_folder_of_another_split_or_manifest() {
        let ok = json!({"prior_mode": "none", "priors_sha256": null, "config_hash": "a", "split": "dev", "split_sha256": guard::SPLIT_SHA256, "manifest_sha256": guard::MANIFEST_SHA256});
        assert!(reconcile_meta(Some(&ok), &ok, true, true).is_ok());
        // The folder and this run agree, and neither is the pinned identity.
        for (key, value) in [
            ("split_sha256", json!("0")),
            ("manifest_sha256", json!("0")),
            (
                "split",
                json!(if guard::test_allowed() {
                    "excluded"
                } else {
                    "test"
                }),
            ),
            ("split_sha256", Value::Null),
        ] {
            let mut other = ok.clone();
            other[key] = value;
            let e = reconcile_meta(Some(&other), &other, true, true)
                .unwrap_err()
                .to_string();
            assert!(e.contains("another identity"), "{key}: {e}");
        }
        // A fresh run starts the rows again and may take any folder.
        let mut other = ok.clone();
        other["split_sha256"] = json!("0");
        assert!(reconcile_meta(Some(&other), &ok, false, true).is_ok());
    }

    #[test]
    fn a_resume_keeps_only_dev_rows_each_once() {
        let pinned = guard::Pinned::of_dev_tracks(&["a.wav", "b.wav"]);
        let row = |audio: &str| json!({"audio": audio, "split": "dev"});
        assert!(check_resumed_rows(&pinned, &[row("a.wav"), row("b.wav")]).is_ok());
        assert!(check_resumed_rows(&pinned, &[]).is_ok());
        // Two rows of a track, and a track that is not in the split.
        let e = check_resumed_rows(&pinned, &[row("a.wav"), row("a.wav")]);
        assert!(format!("{:#}", e.unwrap_err()).contains("two rows"));
        let e = check_resumed_rows(&pinned, &[row("a.wav"), row("z.wav")]);
        assert!(format!("{:#}", e.unwrap_err()).contains("not in the pinned split"));
    }

    #[test]
    fn a_grid_is_the_product_of_its_lists_and_a_sweep_is_one_list() {
        let g = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let pts = sweep_points(None, &g(&["a=1,2", "b=x,y,z"])).unwrap();
        assert_eq!(pts.len(), 6);
        assert_eq!(point_name(&pts[0]), "a=1,b=x");
        assert_eq!(point_name(&pts[1]), "a=1,b=y");
        assert_eq!(point_name(&pts[5]), "a=2,b=z");
        let one = sweep_points(Some("median_size=21,41"), &[]).unwrap();
        assert_eq!(one.len(), 2);
        assert_eq!(point_name(&one[1]), "median_size=41");
        assert!(sweep_points(None, &[]).unwrap().is_empty());
        assert!(sweep_points(Some("a=1"), &g(&["b=2"])).is_err());
        assert!(sweep_points(None, &g(&["a=1", "a=2"])).is_err());
        assert!(sweep_points(None, &g(&["a=1,"])).is_err());
        // A pair-valued parameter keeps its colons in the value and gets a safe folder name.
        let pts = sweep_points(None, &g(&["meters=3:1:4:1,3:1:4:2"])).unwrap();
        assert_eq!(point_name(&pts[1]), "meters=3_1_4_2");
    }
}
