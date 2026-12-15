//! Semantic Tone native-Rust analysis, Migration 38 provenance persistence, DSL querying,
//! and calibrated `64-D` L2-normalized k-NN recommendations.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Once};

use analysis::analysis::{NormalizedAnalysisResult, analyze_audio, normalize_analysis_result};
use anyhow::{Context, Result, ensure};
use chart_analyzer::{PriorValue, SemanticPrior, compat_v1, decode, front};
use chrono::Utc;
use fsio::FsIo;
use rayon::prelude::*;
use sea_orm::sea_query::{Alias, Condition, Expr, Func, OnConflict, Query};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, ExprTrait, JoinType,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, QueryTrait, RelationTrait,
    TransactionTrait,
};
use semantic_tone::{
    CURRENT_ANALYSIS_VERSION, CalibratedKnn, ChartFeatureInputs, ChartFeatureInputsV2,
    SEMANTIC_TONE_CHANNELS, SemanticToneStudentModel, SemanticToneVocab, StudentPrediction,
    TrackContext, assemble_semantic_tone_285, default_model, default_vocab,
    estimate_key_from_chroma, evaluate_dsl, is_finite_285, pack_f32_blob, parse_dsl,
    unpack_f32_blob,
};
use tokio_util::sync::CancellationToken;

use crate::actions::analysis::{AggregatedAnalysisResult, current_analysis_condition};
use crate::connection::MainDbConnection;
use crate::entities::{media_analysis, media_analysis_semantic_tone, media_files};

const TONE_NAMES: [&str; 6] = [
    "valence",
    "arousal",
    "energy",
    "danceability",
    "acousticness",
    "instrumentalness",
];

const TAG_PERSIST_THRESHOLD: f64 = 0.05;

static DEFAULT_MODEL_UNAVAILABLE_WARNED: Once = Once::new();

pub(crate) fn resolve_default_model() -> Option<&'static SemanticToneStudentModel> {
    match default_model() {
        Ok(model) => Some(model),
        Err(err) => {
            DEFAULT_MODEL_UNAVAILABLE_WARNED.call_once(|| {
                log::warn!(
                    "Skipping Semantic Tone inference because the embedded default model is unavailable: {err}"
                );
            });
            None
        }
    }
}

fn sigmoid_f64(x: f32) -> f64 {
    let xc = (x as f64).clamp(-60.0, 60.0);
    1.0 / (1.0 + (-xc).exp())
}

/// Which feature extraction made a persisted Semantic Tone row. It is recorded, never guessed:
/// a 5 s clip of the full extraction has a tempo of 0 as the 61-D fallback has, and a custom
/// 187-D run has a tempo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExtractionMode {
    /// The deployed 285-D features (`compat_v1` and the 61-D summary), decoded from the audio.
    Full285d,
    /// The 61-D `media_analysis` summary alone, no audio decoded.
    Fallback61d,
    /// A custom model that reads the first 187 features.
    Custom187d,
    /// A row written before the mode was recorded.
    Unknown,
}

impl ExtractionMode {
    pub const FULL_285D: &'static str = "full_285d";
    pub const FALLBACK_61D: &'static str = "fallback_61d";
    pub const CUSTOM_187D: &'static str = "custom_187d";
    pub const UNKNOWN: &'static str = "unknown";

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Full285d => Self::FULL_285D,
            Self::Fallback61d => Self::FALLBACK_61D,
            Self::Custom187d => Self::CUSTOM_187D,
            Self::Unknown => Self::UNKNOWN,
        }
    }

    /// The mode a column holds; anything not known is `Unknown`.
    pub fn parse(s: &str) -> Self {
        match s {
            Self::FULL_285D => Self::Full285d,
            Self::FALLBACK_61D => Self::Fallback61d,
            Self::CUSTOM_187D => Self::Custom187d,
            _ => Self::Unknown,
        }
    }

    /// The mode of a decode-based run of `model`.
    pub fn of_model(model: &SemanticToneStudentModel) -> Self {
        if model.input_dim == 187 {
            Self::Custom187d
        } else {
            Self::Full285d
        }
    }
}

/// A fingerprint of a vocabulary: the hash of its tag names (channels, moods, genres, instruments
/// in order) and of the tone axes, in order. It is what `vocab_version` records, so that a
/// vocabulary that differs in one name or in order (a sidecar beside a custom model) is another
/// version, and its rows are neither "current" for the default vocabulary nor read as its prior.
pub fn vocab_fingerprint(vocab: &SemanticToneVocab) -> String {
    let mut hasher = blake3::Hasher::new();
    let mut part = |label: &str, names: &mut dyn Iterator<Item = &str>| {
        hasher.update(label.as_bytes());
        hasher.update(&[0x1f]);
        for name in names {
            hasher.update(name.as_bytes());
            hasher.update(&[0x1e]);
        }
        hasher.update(&[0x1d]);
    };
    part("channels", &mut vocab.channels.iter().map(String::as_str));
    part("moods", &mut vocab.moods.iter().map(String::as_str));
    part("genres", &mut vocab.genres.iter().map(String::as_str));
    part(
        "instruments",
        &mut vocab.instruments.iter().map(String::as_str),
    );
    part("tones", &mut TONE_NAMES.iter().copied());
    let hex = hasher.finalize().to_hex();
    format!("v1-{}", &hex.as_str()[..16])
}

/// The fingerprint of the embedded default vocabulary, which the 61-D scan paths record.
pub fn default_vocab_fingerprint() -> &'static str {
    static FINGERPRINT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    FINGERPRINT.get_or_init(|| vocab_fingerprint(default_vocab()))
}
/// The model the calibration of `semantic_prior_from_probs` was fitted on (phase 3b): the SHA-256 of
/// `semantic_tone_285d_fp16.bin`, the same as the embedded default in `semantic-tone`. A row made by
/// another model with the same vocabulary does not carry the meaning the coefficients assume.
pub const CALIBRATED_MODEL_SHA256: &str =
    "5bd74a8b3148c5cb6f4cfb1a7e203f8fb65d7e07a705dc3fff80fa073061cdd0";
/// The version of the calibration of `semantic_prior_from_probs` (in the prior key).
pub const PRIOR_CALIBRATION_VERSION: &str = "p3b-solo-1";

/// Verified, Migration 38 content-identity-checked Semantic Tone record loaded from SQLite.
#[derive(Debug, Clone)]
pub struct LoadedSemanticToneRecord {
    pub file_id: i32,
    pub model_sha256: String,
    pub bpm: f64,
    pub bpm_confidence: f64,
    pub feel_hz: f64,
    pub key_id: i32,
    pub tones: HashMap<String, f64>,
    pub channels: HashMap<String, f64>,
    pub tags: HashMap<String, f64>,
    pub embedding: Vec<f32>,
    /// How the row was extracted (`unknown` for a row written before it was recorded).
    pub extraction_mode: ExtractionMode,
    pub vocab_version: String,
    /// Whether `tones_json` and `tags_json` both parsed. The maps above are empty when they did
    /// not, which is not the same as a song with no tags: a prior is made of nothing then.
    pub json_ok: bool,
}

impl LoadedSemanticToneRecord {
    /// Convert this persisted record into a `semantic_tone::TrackContext` for DSL evaluation.
    pub fn to_track_context(&self) -> TrackContext {
        let mut tones = self.tones.clone();
        tones.insert("bpm".to_owned(), self.bpm);
        tones.insert("bpm_confidence".to_owned(), self.bpm_confidence);
        tones.insert("feel_hz".to_owned(), self.feel_hz);
        TrackContext {
            tones,
            tags: self.tags.clone(),
            channel_scores: self.channels.clone(),
            embedding: Some(self.embedding.clone()),
            prototypes: HashMap::new(),
        }
    }
}

/// Summary returned by `analyze_library_semantic_tone`.
#[derive(Debug, Clone)]
pub struct SemanticToneAnalyzeSummary {
    pub analyzed: usize,
    pub skipped: usize,
    pub failed: usize,
    pub model_sha256: String,
    pub input_dim: usize,
}

/// The 61-D `rune_61` summary of a normalised analysis, in the column order of `media_analysis`.
pub fn to_rune_61(norm: &NormalizedAnalysisResult) -> [f32; 61] {
    let mut v = [0.0f32; 61];
    v[0] = norm.raw.rms;
    v[1] = norm.zcr;
    v[2] = norm.energy;
    v[3] = norm.spectral_centroid;
    v[4] = norm.spectral_flatness;
    v[5] = norm.spectral_slope;
    v[6] = norm.spectral_rolloff;
    v[7] = norm.spectral_spread;
    v[8] = norm.spectral_skewness;
    v[9] = norm.spectral_kurtosis;
    v[10..22].copy_from_slice(&norm.chroma);
    v[22] = norm.raw.perceptual_spread;
    v[23] = norm.raw.perceptual_sharpness;
    v[24..48].copy_from_slice(&norm.raw.perceptual_loudness);
    v[48..61].copy_from_slice(&norm.raw.mfcc);
    v
}

/// The squared magnitude of the coarse spectrum in the low (`< 160 Hz`), mid (`160..4000 Hz`) and
/// high (`>= 5000 Hz`) bands, summed over the whole song in row order (the 4 to 5 kHz gap is in
/// none). Bins widen from `f32` to `f64` before squaring and go straight into the three
/// song-long accumulators, in the order the rows come: no per-row or per-band subtotals, so the
/// additions have the grouping the whole-song loop had.
#[derive(Debug, Default, Clone)]
struct SubbandEnergy {
    /// `(low_end, mid_end, high_start)`, from the first row's width; `None` before it.
    edges: Option<(usize, usize, usize)>,
    lo: f64,
    mid: f64,
    hi: f64,
}

impl SubbandEnergy {
    fn push_row(&mut self, row: &[f32]) {
        let (low_end, mid_end, high_start) = *self.edges.get_or_insert_with(|| {
            let n_bins = row.len();
            (
                front::hz_bin(160.0, front::CN).min(n_bins),
                front::hz_bin(4000.0, front::CN).min(n_bins),
                front::hz_bin(5000.0, front::CN).min(n_bins),
            )
        });
        for &v in &row[..low_end] {
            self.lo += (v as f64) * (v as f64);
        }
        for &v in &row[low_end..mid_end] {
            self.mid += (v as f64) * (v as f64);
        }
        for &v in &row[high_start..] {
            self.hi += (v as f64) * (v as f64);
        }
    }

    fn finish(&self) -> (f64, f64, f64) {
        (self.lo, self.mid, self.hi)
    }
}

/// The coarse-spectrum sink of the 285-D feature bank: each row feeds the spectral contrast and
/// the sub-band energy as it comes, so the whole spectrum (about 10 MB a minute) is never held.
#[derive(Debug, Default)]
pub struct SemanticCoarseSink {
    contrast: semantic_tone::SpectralContrastAccumulator,
    subband: SubbandEnergy,
}

impl SemanticCoarseSink {
    pub fn new() -> Self {
        Self::default()
    }
}

impl compat_v1::CoarseRowSink for SemanticCoarseSink {
    fn row(&mut self, row: &[f32]) {
        self.contrast.push_frame(row);
        self.subband.push_row(row);
    }
}

/// What the 285-D vector takes of the samples and the coarse rows that streamed by.
#[derive(Debug, Clone, Copy)]
pub struct StreamedInputs {
    pub pcm: semantic_tone::PcmStats,
    pub contrast_14: [f64; 14],
    pub subband: (f64, f64, f64),
}

/// One pass over the samples of a song for the 285-D vector: the `compat_v1` extractor with a
/// [`SemanticCoarseSink`], and the PCM statistics folded in the same callback. It holds neither
/// the PCM nor the coarse spectrum.
pub struct Semantic285Stream {
    extractor: compat_v1::Extractor<SemanticCoarseSink>,
    pcm: semantic_tone::PcmStats,
}

impl Default for Semantic285Stream {
    fn default() -> Self {
        Self::new()
    }
}

impl Semantic285Stream {
    pub fn new() -> Self {
        Self {
            extractor: compat_v1::Extractor::with_sink(SemanticCoarseSink::new()),
            pcm: semantic_tone::PcmStats::new(),
        }
    }

    /// The next samples of the song: mono, 22,050 Hz, in chunks of any size.
    pub fn push(&mut self, samples: &[f32]) {
        self.pcm.push(samples);
        self.extractor.push(samples);
    }

    /// The song is over.
    pub fn finish(self) -> (compat_v1::SemanticToneExtract, StreamedInputs) {
        let (extract, sink) = self.extractor.finish();
        let streamed = StreamedInputs {
            pcm: self.pcm,
            contrast_14: sink.contrast.finish(),
            subband: sink.subband.finish(),
        };
        (extract, streamed)
    }
}

/// The 285-D Semantic Tone feature vector of one song, from its `rune_61` summary, what streamed
/// by (its 22,050 Hz samples' statistics and its coarse spectrum's folds) and what `compat_v1`
/// made of them in one pass.
pub fn assemble_285_from_extract(
    rune_61: &[f32; 61],
    streamed: &StreamedInputs,
    extract: &compat_v1::SemanticToneExtract,
) -> semantic_tone::SemanticToneV2Output {
    let f = &extract.front;
    let perc_band_sums = [
        f.share_low.iter().sum::<f64>(),
        f.share_mid.iter().sum::<f64>(),
        f.share_high.iter().sum::<f64>(),
    ];
    // Preserve exact 1:1 parity with offline 285-D training feature extraction.
    let eh_total: f64 = f.energy_h.iter().sum();
    let (h_lo, h_mid, h_hi) = streamed.subband;
    let h_sum = h_lo + h_mid + h_hi + 1e-12;
    let harm_band_sums = [
        eh_total * (h_lo / h_sum),
        eh_total * (h_mid / h_sum),
        eh_total * (h_hi / h_sum),
    ];

    let v1_inputs = ChartFeatureInputs {
        bpm: extract.bpm,
        bpm_confidence: extract.bpm_confidence,
        feel_hz: extract.feel_hz,
        energy_p: &f.energy_p,
        energy_h: &f.energy_h,
        share_low: &f.share_low,
        share_mid: &f.share_mid,
        share_high: &f.share_high,
        loudness_db: &f.loud,
        centroid_hz: &f.cent,
        flux: &f.flux,
        onset_strength: &extract.onset_strength,
        raw_low: &f.raw_low,
        raw_mid: &f.raw_mid,
        raw_high: &f.raw_high,
        raw_harmonic: &f.raw_harmonic,
        chroma: &f.chroma,
        timbre: &f.timbre,
    };
    let v2_inputs = ChartFeatureInputsV2 {
        v1: v1_inputs,
        pcm: streamed.pcm,
        contrast_14: streamed.contrast_14,
        perc_band_sums,
        harm_band_sums,
    };
    assemble_semantic_tone_285(rune_61, &v2_inputs)
}

/// Prediction output for a single analyzed audio file.
#[derive(Debug, Clone)]
pub struct SemanticToneFilePrediction {
    pub bpm: f64,
    pub bpm_confidence: f64,
    pub feel_hz: f64,
    pub key_id: i32,
    pub tones: HashMap<String, f64>,
    pub channels: HashMap<String, f64>,
    pub tags: HashMap<String, f64>,
    pub embedding: Vec<f32>,
}

/// Analyze a single audio file with native Rune `analysis` + `chart_analyzer` + `semantic-tone`
/// using the embedded default vocabulary.
pub fn analyze_file_semantic_tone(
    fsio: &FsIo,
    audio_path: &Path,
    model: &SemanticToneStudentModel,
) -> Result<SemanticToneFilePrediction> {
    analyze_file_semantic_tone_with_vocab(fsio, audio_path, model, default_vocab())
}

/// Analyze a single audio file using an explicit `SemanticToneVocab`.
pub fn analyze_file_semantic_tone_with_vocab(
    fsio: &FsIo,
    audio_path: &Path,
    model: &SemanticToneStudentModel,
    vocab: &SemanticToneVocab,
) -> Result<SemanticToneFilePrediction> {
    let path_str = audio_path
        .to_str()
        .context("Audio path is not valid UTF-8")?;

    let raw_res = analyze_audio(fsio, path_str, 1024, 512, None)?
        .context("Rune analysis::analyze_audio returned None")?;
    let norm_res = normalize_analysis_result(&raw_res);
    let rune_61 = to_rune_61(&norm_res);
    let (pred, bpm, bpm_confidence, feel_hz, key_id) =
        decode_and_predict_285(fsio, audio_path, &rune_61, model)?;
    Ok(prediction_from_student(
        pred,
        vocab,
        bpm,
        bpm_confidence,
        feel_hz,
        key_id,
    ))
}

/// Decode `audio_path` once for the legacy front end, make the 285-D (or 187-D) vector with the
/// 61-D `rune_61` summary and run `model`. Returns the prediction, the tempo (bpm, confidence,
/// feel) and the key id.
pub fn decode_and_predict_285(
    fsio: &FsIo,
    audio_path: &Path,
    rune_61: &[f32; 61],
    model: &SemanticToneStudentModel,
) -> Result<(StudentPrediction, f64, f64, f64, i32)> {
    let cancel = AtomicBool::new(false);
    // `compat_v1` is the analysis the deployed model was trained on (`2527a29d3`), frozen: it
    // makes the legacy front-end curves, the onset strength, the tempo and the coarse spectrum in
    // one pass. The feature bank takes the PCM's statistics and the coarse rows' folds as they
    // stream by: neither the 22,050 Hz samples nor the spectrum is held.
    let mut stream = Semantic285Stream::new();

    decode::decode_with(fsio, audio_path, &cancel, &mut |samples| {
        stream.push(samples);
    })?;

    let (extract, streamed) = stream.finish();
    let v2_out = assemble_285_from_extract(rune_61, &streamed, &extract);
    let (bpm, bpm_confidence, feel_hz) = (extract.bpm, extract.bpm_confidence, extract.feel_hz);
    ensure!(is_finite_285(&v2_out.vector), "Non-finite 285-D vector");

    let input_slice: &[f32] = if model.input_dim == 187 {
        &v2_out.vector[..187]
    } else {
        &v2_out.vector[..]
    };
    let pred = model
        .predict(input_slice)
        .map_err(|e| anyhow::anyhow!("semantic-tone predict failed: {e}"))?;

    let key_id = (v2_out.estimated_key_index as i32)
        + if v2_out.estimated_mode == "minor" {
            12
        } else {
            0
        };
    Ok((pred, bpm, bpm_confidence, feel_hz, key_id))
}

/// The one step from a prediction's tag logits to the tag probabilities that are persisted in
/// `tags_json` and read back by `from_record`: an `f64` sigmoid of each logit, the ones under
/// `TAG_PERSIST_THRESHOLD` dropped. Tags are `mood:*`, `genre:*`, `instrument:*` and `vocal`. What
/// is stored is already a probability: nothing reading it applies a sigmoid again.
pub fn logits_to_thresholded_probs(
    pred: &StudentPrediction,
    vocab: &SemanticToneVocab,
) -> HashMap<String, f64> {
    let mut tags = HashMap::new();
    let mut put = |name: String, logit: f32| {
        let p = sigmoid_f64(logit);
        if p >= TAG_PERSIST_THRESHOLD {
            tags.insert(name, p);
        }
    };
    for (term, &logit) in vocab.moods.iter().zip(&pred.mtg_tag_logits) {
        put(format!("mood:{term}"), logit);
    }
    for (term, &logit) in vocab.genres.iter().zip(&pred.genre_logits) {
        put(format!("genre:{term}"), logit);
    }
    for (term, &logit) in vocab.instruments.iter().zip(&pred.instrument_logits) {
        put(format!("instrument:{term}"), logit);
    }
    if let Some(&logit) = pred.instrument_logits.first() {
        put("vocal".to_owned(), logit);
    }
    tags
}

/// The tone axes of a prediction by name (what `tones_json` holds).
fn tones_of(pred: &StudentPrediction) -> HashMap<String, f64> {
    TONE_NAMES
        .iter()
        .zip(&pred.tones)
        .map(|(n, &v)| ((*n).to_owned(), f64::from(v)))
        .collect()
}

// ---- The semantic prior of a track (viz-arch phase 3b). The heads that are made, what they are
// made of and the numbers are in `chart-analyzer/P3-PRIOR-EVAL.md` (the out-of-fold protocol on the
// 864-dev split); the rows of `chart-analyzer/PARAMS.md` point there.
/// The tags that say a song has a drum kit or a drum machine.
const DRUM_TAGS: [&str; 4] = [
    "instrument:drums",
    "instrument:drum_machine",
    "instrument:percussion",
    "instrument:808",
];
/// The tags of a lone acoustic instrument.
const SOLO_TAGS: [&str; 3] = [
    "instrument:piano",
    "instrument:acoustic_guitar",
    "instrument:classical_guitar",
];
const CLASSICAL_TAG: &str = "genre:classical";
/// A tag probability under `TAG_PERSIST_THRESHOLD` is not stored, so a missing tag means "under
/// 0.05", not "0": the calibration reads it as this floor.
const PRIOR_TAG_FLOOR: f64 = 0.02;
/// The `acoustic_solo` head: the probability that the song has no drum kit (one acoustic
/// instrument, or classical music), a logistic of four named signals, fitted on the labelled
/// tracks of the 864-dev split (class-balanced, L2 `C = 1`), five-fold grouped out of fold in the
/// report: the logit of the strongest solo-instrument tag, of the classical genre tag and of the
/// strongest drum tag (each at least `PRIOR_TAG_FLOOR`), and the `acousticness` tone.
const SOLO_INTERCEPT: f64 = -2.488_097;
const SOLO_W_SOLO_TAG: f64 = 0.394_821;
const SOLO_W_CLASSICAL: f64 = 1.353_007;
const SOLO_W_ACOUSTICNESS: f64 = 3.301_296;
const SOLO_W_DRUM_TAG: f64 = -1.187_730;

fn max_prob(probs: &HashMap<String, f64>, names: &[&str]) -> Option<f64> {
    names
        .iter()
        .filter_map(|n| probs.get(*n).copied())
        // A probability out of range is rejected, not clamped into a confident 0 or 1.
        .filter(|p| p.is_finite() && (0.0..=1.0).contains(p))
        .reduce(f64::max)
}

/// A tag probability read for the calibration: `None` when a named tag is there but out of
/// range (the whole head is then rejected), the floor when none is there.
fn floored_logit(probs: &HashMap<String, f64>, names: &[&str]) -> Option<f64> {
    let in_range = |p: &f64| p.is_finite() && (0.0..=1.0).contains(p);
    if names
        .iter()
        .filter_map(|n| probs.get(*n))
        .any(|p| !in_range(p))
    {
        return None;
    }
    let p = max_prob(probs, names)
        .unwrap_or(0.0)
        .clamp(PRIOR_TAG_FLOOR, 1.0 - PRIOR_TAG_FLOOR);
    Some((p / (1.0 - p)).ln())
}

/// The `acoustic_solo` head (see the constants above): its value is the probability of no drum
/// kit, its confidence the probability of whichever side it is on (`max(p, 1 - p)`), so that a
/// head near even odds is rejected by the analysis (`Params::prior_min_conf`). `None` when the
/// `acousticness` tone is missing or out of range, or a tag probability is.
fn acoustic_solo_head(
    probs: &HashMap<String, f64>,
    tones: &HashMap<String, f64>,
) -> Option<PriorValue> {
    let acousticness = tones
        .get("acousticness")
        .copied()
        .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))?;
    let z = SOLO_INTERCEPT
        + SOLO_W_SOLO_TAG * floored_logit(probs, &SOLO_TAGS)?
        + SOLO_W_CLASSICAL * floored_logit(probs, &[CLASSICAL_TAG])?
        + SOLO_W_ACOUSTICNESS * acousticness
        + SOLO_W_DRUM_TAG * floored_logit(probs, &DRUM_TAGS)?;
    let value = 1.0 / (1.0 + (-z).exp());
    Some(PriorValue {
        value,
        confidence: value.max(1.0 - value),
    })
}

/// The prior from tag probabilities (`probs`, as persisted) and tone axes (`tones`). Both
/// `from_prediction` and `from_record` end here, so that a fresh prediction and the row written
/// from it give the same prior. Only the `acoustic_solo` head is made: the 864-dev out-of-fold
/// study found no gain in the drum-tag head (a drum tag that is missing is no sign of no drums),
/// the instrumental head, the tempo hint or the beatless hint (`chart-analyzer/P3-PRIOR-EVAL.md`),
/// and the odd-meter and key hints are not made at all (the tempo and key of a record are the
/// analysis's own, so they must not come back as a prior). Nothing at all in `probs` and `tones`
/// gives the empty prior.
pub fn semantic_prior_from_probs(
    probs: &HashMap<String, f64>,
    tones: &HashMap<String, f64>,
) -> SemanticPrior {
    if probs.is_empty() && tones.is_empty() {
        return SemanticPrior::default();
    }
    SemanticPrior {
        acoustic_solo: acoustic_solo_head(probs, tones),
        ..SemanticPrior::default()
    }
}

/// The prior of a fresh prediction: its tag logits through `logits_to_thresholded_probs`.
pub fn semantic_prior_from_prediction(
    pred: &StudentPrediction,
    vocab: &SemanticToneVocab,
) -> SemanticPrior {
    semantic_prior_from_probs(&logits_to_thresholded_probs(pred, vocab), &tones_of(pred))
}

/// The prior of a stored row: `tags_json` holds probabilities already (no second sigmoid). A
/// row whose JSON did not parse gives the empty prior, not the prior of a song with no tags.
/// Never reads the record's `bpm`, `bpm_confidence`, `feel_hz` or `key_id`: the analysis made
/// them, so as a prior they would be circular.
pub fn semantic_prior_from_record(record: &LoadedSemanticToneRecord) -> SemanticPrior {
    if !record.json_ok {
        return SemanticPrior::default();
    }
    semantic_prior_from_probs(&record.tags, &record.tones)
}

/// The prior of the JSON of a row, parsed strictly: any text that is not a JSON object of numbers
/// gives the empty prior.
pub fn semantic_prior_from_json(tags_json: &str, tones_json: &str) -> SemanticPrior {
    let (Ok(tags), Ok(tones)) = (
        serde_json::from_str::<HashMap<String, f64>>(tags_json),
        serde_json::from_str::<HashMap<String, f64>>(tones_json),
    ) else {
        return SemanticPrior::default();
    };
    semantic_prior_from_probs(&tags, &tones)
}

/// The persisted form of a model's output: tones and channels by name, the tag logits through
/// [`logits_to_thresholded_probs`], and the tempo and key (`0` for the 61-D fallback, which has
/// none).
pub fn prediction_from_student(
    pred: StudentPrediction,
    vocab: &SemanticToneVocab,
    bpm: f64,
    bpm_confidence: f64,
    feel_hz: f64,
    key_id: i32,
) -> SemanticToneFilePrediction {
    let mut tones = HashMap::new();
    for (name, &val) in TONE_NAMES.iter().zip(&pred.tones) {
        tones.insert((*name).to_owned(), val as f64);
    }

    let mut channels = HashMap::new();
    for (spec, &prob) in SEMANTIC_TONE_CHANNELS.iter().zip(&pred.channel_probs) {
        channels.insert(spec.slug.to_owned(), prob as f64);
    }

    let tags = logits_to_thresholded_probs(&pred, vocab);

    SemanticToneFilePrediction {
        bpm,
        bpm_confidence,
        feel_hz,
        key_id,
        tones,
        channels,
        tags,
        embedding: pred.embedding,
    }
}

/// Run in-memory CPU inference directly from a 61-D Rune `media_analysis` acoustic vector
/// without decoding audio.
pub fn predict_semantic_tone_from_rune_61(
    rune_61: &[f32; 61],
    model: &SemanticToneStudentModel,
    vocab: &SemanticToneVocab,
) -> Result<SemanticToneFilePrediction> {
    let pred = model
        .predict_from_rune_61(rune_61)
        .map_err(|e| anyhow::anyhow!("semantic-tone 61-D predict failed: {e}"))?;
    let mut chroma = [0.0f32; 12];
    chroma.copy_from_slice(&rune_61[10..22]);
    let (key_idx, mode) = estimate_key_from_chroma(&chroma);
    let key_id = (key_idx as i32) + if mode == "minor" { 12 } else { 0 };
    Ok(prediction_from_student(pred, vocab, 0.0, 0.0, 0.0, key_id))
}

/// Match Semantic Tone analysis rows that describe the file's current content.
///
/// Mirrors `current_analysis_condition` in `actions::analysis`: a row is current
/// only when its version matches `CURRENT_ANALYSIS_VERSION` and its recorded
/// provenance `(source_hash, source_size)` still equals `media_files.(content_hash, content_size)`.
pub(crate) fn current_semantic_tone_condition() -> Condition {
    Condition::all()
        .add(media_analysis_semantic_tone::Column::AnalysisVersion.eq(CURRENT_ANALYSIS_VERSION))
        .add(
            Expr::col((
                media_analysis_semantic_tone::Entity,
                media_analysis_semantic_tone::Column::SourceHash,
            ))
            .equals((media_files::Entity, media_files::Column::ContentHash)),
        )
        .add(
            Expr::col((
                media_analysis_semantic_tone::Entity,
                media_analysis_semantic_tone::Column::SourceSize,
            ))
            .equals((media_files::Entity, media_files::Column::ContentSize)),
        )
}

/// Conditionally upsert a Semantic Tone prediction honoring Migration 38 content-identity gating.
///
/// Inside the `ON CONFLICT` itself (so that a scan and the CLI finishing in either order cannot
/// race), a `fallback_61d` row never replaces a `full_285d` or `custom_187d` row of the same
/// content (`source_hash`, `source_size`), `model_sha256` and `vocab_version`. A row of another
/// content or model is replaced as ever. The result is whether a row was written.
#[allow(clippy::too_many_arguments)]
pub async fn upsert_semantic_tone_prediction(
    db: &impl ConnectionTrait,
    file_id: i32,
    content_hash: &str,
    content_size: i64,
    source_uuid: &str,
    model_sha256: &str,
    vocab_version: &str,
    extraction_mode: ExtractionMode,
    prediction: &SemanticToneFilePrediction,
) -> Result<bool> {
    use media_analysis_semantic_tone::Column as C;

    let emb_blob =
        pack_f32_blob(&prediction.embedding).map_err(|e| anyhow::anyhow!("blob pack: {e}"))?;
    let tones_json = serde_json::to_string(&prediction.tones)?;
    let channels_json = serde_json::to_string(&prediction.channels)?;
    let tags_json = serde_json::to_string(&prediction.tags)?;
    let updated_at = Utc::now().to_rfc3339();

    // Conditional upsert: only write if `media_files` still holds the exact
    // (content_hash, content_size) verified for this run, preventing a stale run
    // from overwriting a newer scan's analysis row.
    let file_matches = Query::select()
        .expr(Expr::val(1))
        .from(media_files::Entity)
        .and_where(media_files::Column::Id.eq(file_id))
        .and_where(media_files::Column::ContentHash.eq(content_hash))
        .and_where(media_files::Column::ContentSize.eq(content_size))
        .to_owned();

    let source_row = Query::select()
        .exprs([
            Expr::val(file_id),
            Expr::val(CURRENT_ANALYSIS_VERSION),
            Expr::val(content_hash.to_owned()),
            Expr::val(content_size),
            Expr::val(source_uuid.to_owned()),
            Expr::val(model_sha256.to_owned()),
            Expr::val(vocab_version.to_owned()),
            Expr::val(extraction_mode.as_str()),
            Expr::val(prediction.bpm),
            Expr::val(prediction.bpm_confidence),
            Expr::val(prediction.feel_hz),
            Expr::val(prediction.key_id),
            Expr::val(tones_json),
            Expr::val(channels_json),
            Expr::val(tags_json),
            Expr::val(prediction.embedding.len() as i32),
            Expr::val(emb_blob),
            Expr::val(updated_at),
        ])
        .and_where(Expr::exists(file_matches))
        .to_owned();

    let mut insert = Query::insert();
    insert
        .into_table(media_analysis_semantic_tone::Entity)
        .columns([
            C::FileId,
            C::AnalysisVersion,
            C::SourceHash,
            C::SourceSize,
            C::SourceUuid,
            C::ModelSha256,
            C::VocabVersion,
            C::ExtractionMode,
            C::Bpm,
            C::BpmConfidence,
            C::FeelHz,
            C::KeyId,
            C::TonesJson,
            C::ChannelsJson,
            C::TagsJson,
            C::EmbeddingDim,
            C::EmbeddingBlob,
            C::UpdatedAt,
        ])
        .select_from(source_row)
        .map_err(|err| anyhow::anyhow!("Failed to build semantic tone upsert: {err}"))?
        .on_conflict(
            OnConflict::columns([C::FileId, C::AnalysisVersion])
                .update_columns([
                    C::SourceHash,
                    C::SourceSize,
                    C::SourceUuid,
                    C::ModelSha256,
                    C::VocabVersion,
                    C::ExtractionMode,
                    C::Bpm,
                    C::BpmConfidence,
                    C::FeelHz,
                    C::KeyId,
                    C::TonesJson,
                    C::ChannelsJson,
                    C::TagsJson,
                    C::EmbeddingDim,
                    C::EmbeddingBlob,
                    C::UpdatedAt,
                ])
                .action_and_where(Expr::cust(
                    "NOT (\"media_analysis_semantic_tone\".\"extraction_mode\" IN ('full_285d', 'custom_187d') \
                     AND \"excluded\".\"extraction_mode\" = 'fallback_61d' \
                     AND \"media_analysis_semantic_tone\".\"source_hash\" = \"excluded\".\"source_hash\" \
                     AND \"media_analysis_semantic_tone\".\"source_size\" = \"excluded\".\"source_size\" \
                     AND \"media_analysis_semantic_tone\".\"model_sha256\" = \"excluded\".\"model_sha256\" \
                     AND \"media_analysis_semantic_tone\".\"vocab_version\" = \"excluded\".\"vocab_version\")",
                ))
                .to_owned(),
        );

    let exec_res = db.execute(&insert).await?;
    Ok(exec_res.rows_affected() > 0)
}

/// Immediately compute and persist Semantic Tone in memory from a freshly computed
/// `NormalizedAnalysisResult` (Analyze Branch A, zero additional audio decoding).
pub async fn persist_semantic_tone_from_normalized(
    db: &impl ConnectionTrait,
    file: &media_files::Model,
    result: &NormalizedAnalysisResult,
) -> Result<bool> {
    let (Some(content_hash), Some(content_size)) = (&file.content_hash, file.content_size) else {
        return Ok(false);
    };
    if content_hash.trim().is_empty() || content_size < 0 {
        return Ok(false);
    }
    let Some(model) = resolve_default_model() else {
        return Ok(false);
    };
    let vocab = default_vocab();
    let rune_61 = to_rune_61(result);
    let prediction = predict_semantic_tone_from_rune_61(&rune_61, model, vocab)?;
    upsert_semantic_tone_prediction(
        db,
        file.id,
        content_hash,
        content_size,
        &file.source_uuid,
        &model.sha256,
        default_vocab_fingerprint(),
        ExtractionMode::Fallback61d,
        &prediction,
    )
    .await
}

fn backfill_pending_files_query() -> sea_orm::Select<media_files::Entity> {
    let current_semantic_file_ids = media_analysis_semantic_tone::Entity::find()
        .join(
            JoinType::InnerJoin,
            media_analysis_semantic_tone::Relation::MediaFiles.def(),
        )
        .filter(current_semantic_tone_condition())
        .select_only()
        .column(media_analysis_semantic_tone::Column::FileId)
        .into_query();

    media_files::Entity::find()
        .join(
            JoinType::InnerJoin,
            media_analysis::Relation::MediaFiles.def().rev(),
        )
        .filter(media_files::Column::LocalAvailable.eq(true))
        .filter(media_files::Column::ContentHash.is_not_null())
        .filter(
            Expr::expr(Func::cust(Alias::new("TRIM")).arg(Expr::col((
                media_files::Entity,
                media_files::Column::ContentHash,
            ))))
            .ne(""),
        )
        .filter(media_files::Column::ContentSize.is_not_null())
        .filter(media_files::Column::ContentSize.gte(0))
        .filter(current_analysis_condition())
        .filter(media_files::Column::Id.not_in_subquery(current_semantic_file_ids))
}

/// Backfill `media_analysis_semantic_tone` for already-analyzed tracks that have current
/// `media_analysis` rows but lack current-version `media_analysis_semantic_tone` rows
/// (Analyze Branch B). Skips audio file decoding completely and runs batched CPU inference
/// from existing SQLite `media_analysis` rows.
pub async fn backfill_semantic_tone_from_media_analysis<F>(
    main_db: &DatabaseConnection,
    batch_size: usize,
    progress_callback: F,
    cancel_token: Option<CancellationToken>,
) -> Result<usize>
where
    F: Fn(usize, usize) + Send + Sync + 'static,
{
    let Some(model) = resolve_default_model() else {
        return Ok(0);
    };
    let batch_limit = batch_size.max(1) as u64;
    let total = backfill_pending_files_query().count(main_db).await? as usize;
    if total == 0 {
        return Ok(0);
    }

    let vocab = default_vocab();
    let mut last_file_id = 0_i32;
    let mut processed = 0_usize;

    loop {
        if cancel_token
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
        {
            break;
        }

        let batch_ids: Vec<i32> = backfill_pending_files_query()
            .filter(media_files::Column::Id.gt(last_file_id))
            .order_by_asc(media_files::Column::Id)
            .limit(batch_limit)
            .select_only()
            .column(media_files::Column::Id)
            .into_tuple::<i32>()
            .all(main_db)
            .await?;

        if batch_ids.is_empty() {
            break;
        }
        last_file_id = *batch_ids.last().unwrap_or(&last_file_id);

        let pairs = media_analysis::Entity::find()
            .filter(media_analysis::Column::FileId.is_in(batch_ids))
            .filter(media_analysis::Column::AnalysisVersion.eq(analysis::CURRENT_ANALYSIS_VERSION))
            .find_also_related(media_files::Entity)
            .all(main_db)
            .await?;

        let mut work_items: Vec<(i32, String, i64, String, [f32; 61])> =
            Vec::with_capacity(pairs.len());
        for (ma, mf_opt) in pairs {
            let Some(mf) = mf_opt else {
                continue;
            };
            let (Some(content_hash), Some(content_size)) = (&mf.content_hash, mf.content_size)
            else {
                continue;
            };
            if !mf.local_available
                || content_hash.trim().is_empty()
                || content_size < 0
                || ma.source_hash.as_deref() != Some(content_hash.as_str())
                || ma.source_size != Some(content_size)
            {
                continue;
            }
            let rune_61: [f32; 61] = AggregatedAnalysisResult::from(ma).into();
            work_items.push((
                mf.id,
                content_hash.clone(),
                content_size,
                mf.source_uuid,
                rune_61,
            ));
        }

        if work_items.is_empty() {
            continue;
        }

        let predictions = tokio::task::spawn_blocking(move || {
            work_items
                .into_par_iter()
                .map(
                    |(file_id, content_hash, content_size, source_uuid, rune_61)| {
                        let pred = predict_semantic_tone_from_rune_61(&rune_61, model, vocab)?;
                        Ok((file_id, content_hash, content_size, source_uuid, pred))
                    },
                )
                .collect::<Result<Vec<_>>>()
        })
        .await
        .context("Semantic Tone backfill worker panicked")??;

        if cancel_token
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
        {
            break;
        }

        let txn = main_db.begin().await?;
        for (file_id, content_hash, content_size, source_uuid, pred) in &predictions {
            if upsert_semantic_tone_prediction(
                &txn,
                *file_id,
                content_hash,
                *content_size,
                source_uuid,
                &model.sha256,
                default_vocab_fingerprint(),
                ExtractionMode::Fallback61d,
                pred,
            )
            .await?
            {
                processed += 1;
            }
        }
        txn.commit().await?;
        progress_callback(processed.min(total), total);
    }

    Ok(processed)
}

/// List local files that still need Semantic Tone analysis with the model `model_sha256`:
/// files with no current-version `media_analysis_semantic_tone` row from that model that a decode
/// made (`full_285d` or `custom_187d`; a `fallback_61d` or `unknown` row is upgraded) whose
/// `source_hash`/`source_size` match the file's current `content_hash`/`content_size`. Files
/// whose content changed since their row was written, or whose row came from another model,
/// are included again, and so are those whose row was made with another vocabulary
/// (`vocab_version`, see [`vocab_fingerprint`]).
pub async fn list_files_pending_semantic_tone(
    main_db: &MainDbConnection,
    model_sha256: &str,
    vocab_version: &str,
) -> Result<Vec<media_files::Model>> {
    let current_for_model = media_analysis_semantic_tone::Entity::find()
        .join(
            JoinType::InnerJoin,
            media_analysis_semantic_tone::Relation::MediaFiles.def(),
        )
        .filter(current_semantic_tone_condition())
        .filter(media_analysis_semantic_tone::Column::ModelSha256.eq(model_sha256))
        .filter(media_analysis_semantic_tone::Column::VocabVersion.eq(vocab_version))
        .filter(
            media_analysis_semantic_tone::Column::ExtractionMode
                .is_in([ExtractionMode::FULL_285D, ExtractionMode::CUSTOM_187D]),
        )
        .select_only()
        .column(media_analysis_semantic_tone::Column::FileId)
        .into_query();

    let files = media_files::Entity::find()
        .filter(media_files::Column::LocalAvailable.eq(true))
        .filter(media_files::Column::Id.not_in_subquery(current_for_model))
        .order_by_asc(media_files::Column::Id)
        .all(main_db)
        .await?;
    Ok(files)
}

/// Analyze verified local files in `main_db` that lack a current Semantic Tone row from the
/// model at `model_path` (or whose content changed since it was written) and persist into
/// `media_analysis_semantic_tone`.
pub async fn analyze_library_semantic_tone(
    fsio: &FsIo,
    main_db: &MainDbConnection,
    lib_path: &Path,
    model_path: &Path,
) -> Result<SemanticToneAnalyzeSummary> {
    let model = Arc::new(
        SemanticToneStudentModel::load_from_file(model_path, true)
            .map_err(|e| anyhow::anyhow!("Failed to load RNST0001 model: {e}"))?,
    );
    let vocab = Arc::new(
        SemanticToneVocab::load_for_model(model_path)
            .map_err(|e| anyhow::anyhow!("Failed to load Semantic Tone vocab: {e}"))?,
    );

    let vocab_version = vocab_fingerprint(&vocab);
    let files = list_files_pending_semantic_tone(main_db, &model.sha256, &vocab_version).await?;
    let mode = ExtractionMode::of_model(&model);
    let vocab_version = vocab_version.as_str();
    let mut analyzed = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;

    enum FileAnalyzeOutcome {
        Ready(SemanticToneFilePrediction),
        Skipped,
        Failed,
    }

    const TXN_BATCH_SIZE: usize = 64;
    let mut pending_writes: Vec<(i32, String, i64, String, SemanticToneFilePrediction)> =
        Vec::with_capacity(TXN_BATCH_SIZE);

    for file in files {
        let (Some(content_hash), Some(content_size)) = (file.content_hash, file.content_size)
        else {
            skipped += 1;
            continue;
        };
        if content_hash.trim().is_empty() || content_size < 0 || file.file_name.trim().is_empty() {
            skipped += 1;
            continue;
        }

        let rel_dir = file.directory.trim_start_matches(['/', '\\']);
        let full_path = if rel_dir.is_empty() {
            lib_path.join(&file.file_name)
        } else {
            lib_path.join(rel_dir).join(&file.file_name)
        };

        let fsio_cloned = fsio.clone();
        let model_arc = Arc::clone(&model);
        let vocab_arc = Arc::clone(&vocab);
        let outcome = tokio::task::spawn_blocking(move || {
            if !full_path.is_file() {
                return FileAnalyzeOutcome::Skipped;
            }
            let Ok(meta_before) = fs::metadata(&full_path) else {
                return FileAnalyzeOutcome::Skipped;
            };
            if meta_before.len() as i64 != content_size {
                return FileAnalyzeOutcome::Skipped;
            }

            match analyze_file_semantic_tone_with_vocab(
                &fsio_cloned,
                &full_path,
                &model_arc,
                &vocab_arc,
            ) {
                Ok(prediction) => {
                    // Verify the local file size & modified time did not change during analysis.
                    let Ok(meta_after) = fs::metadata(&full_path) else {
                        return FileAnalyzeOutcome::Skipped;
                    };
                    if meta_after.len() as i64 != content_size
                        || meta_after.modified().ok() != meta_before.modified().ok()
                    {
                        return FileAnalyzeOutcome::Skipped;
                    }
                    FileAnalyzeOutcome::Ready(prediction)
                }
                Err(_) => FileAnalyzeOutcome::Failed,
            }
        })
        .await
        .context("Semantic Tone analysis worker panicked")?;

        match outcome {
            FileAnalyzeOutcome::Ready(prediction) => {
                pending_writes.push((
                    file.id,
                    content_hash,
                    content_size,
                    file.source_uuid,
                    prediction,
                ));
                if pending_writes.len() >= TXN_BATCH_SIZE {
                    let txn = main_db.begin().await?;
                    for (file_id, hash, size, source_uuid, pred) in pending_writes.drain(..) {
                        if upsert_semantic_tone_prediction(
                            &txn,
                            file_id,
                            &hash,
                            size,
                            &source_uuid,
                            &model.sha256,
                            vocab_version,
                            mode,
                            &pred,
                        )
                        .await?
                        {
                            analyzed += 1;
                        } else {
                            skipped += 1;
                        }
                    }
                    txn.commit().await?;
                }
            }
            FileAnalyzeOutcome::Skipped => skipped += 1,
            FileAnalyzeOutcome::Failed => failed += 1,
        }
    }

    if !pending_writes.is_empty() {
        let txn = main_db.begin().await?;
        for (file_id, hash, size, source_uuid, pred) in pending_writes.drain(..) {
            if upsert_semantic_tone_prediction(
                &txn,
                file_id,
                &hash,
                size,
                &source_uuid,
                &model.sha256,
                vocab_version,
                mode,
                &pred,
            )
            .await?
            {
                analyzed += 1;
            } else {
                skipped += 1;
            }
        }
        txn.commit().await?;
    }

    Ok(SemanticToneAnalyzeSummary {
        analyzed,
        skipped,
        failed,
        model_sha256: model.sha256.clone(),
        input_dim: model.input_dim,
    })
}

/// Load all current Semantic Tone records honoring the Migration 38 `INNER JOIN media_files` gate.
pub async fn load_current_semantic_tone_records(
    main_db: &MainDbConnection,
) -> Result<Vec<LoadedSemanticToneRecord>> {
    let models = media_analysis_semantic_tone::Entity::find()
        .join(
            JoinType::InnerJoin,
            media_analysis_semantic_tone::Relation::MediaFiles.def(),
        )
        .filter(current_semantic_tone_condition())
        .order_by_asc(media_analysis_semantic_tone::Column::FileId)
        .all(main_db)
        .await?;

    let mut out = Vec::with_capacity(models.len());
    for model in models {
        let Ok(embedding) = unpack_f32_blob(
            &model.embedding_blob,
            Some(usize::try_from(model.embedding_dim).unwrap_or(0)),
        ) else {
            continue;
        };
        let tones = serde_json::from_str::<HashMap<String, f64>>(&model.tones_json);
        let channels: HashMap<String, f64> =
            serde_json::from_str(&model.channels_json).unwrap_or_default();
        let tags = serde_json::from_str::<HashMap<String, f64>>(&model.tags_json);
        let json_ok = tones.is_ok() && tags.is_ok();
        let (tones, tags) = (tones.unwrap_or_default(), tags.unwrap_or_default());

        out.push(LoadedSemanticToneRecord {
            file_id: model.file_id,
            model_sha256: model.model_sha256,
            bpm: model.bpm,
            bpm_confidence: model.bpm_confidence,
            feel_hz: model.feel_hz,
            key_id: model.key_id,
            tones,
            channels,
            tags,
            embedding,
            extraction_mode: ExtractionMode::parse(&model.extraction_mode),
            vocab_version: model.vocab_version,
            json_ok,
        });
    }
    Ok(out)
}

/// Evaluate a Semantic Tone Tone+Operator DSL expression over all verified tracks, ranked descending.
pub async fn query_semantic_tone_dsl(
    main_db: &MainDbConnection,
    dsl_expr: &str,
    min_score: f64,
    limit: usize,
) -> Result<Vec<(i32, f64)>> {
    let ast = parse_dsl(dsl_expr).map_err(|e| anyhow::anyhow!("{e}"))?;
    let records = load_current_semantic_tone_records(main_db).await?;
    let mut scored: Vec<(i32, f64)> = Vec::new();
    for rec in records {
        let ctx = rec.to_track_context();
        let score = evaluate_dsl(&ast, &ctx).map_err(|e| anyhow::anyhow!("{e}"))?;
        if score >= min_score {
            scored.push((rec.file_id, score));
        }
    }
    scored.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    scored.truncate(limit);
    Ok(scored)
}

/// Run calibrated L2-normalized embedding k-NN for `seed_file_id` (ascending `file_id` ties),
/// restricting candidates strictly to the seed's `model_sha256` and embedding dimension.
pub async fn recommend_semantic_tone_knn(
    main_db: &MainDbConnection,
    seed_file_id: i32,
    k: usize,
    exclude_self: bool,
) -> Result<Vec<(u32, f32)>> {
    let seed_row: Option<(String, i32, Vec<u8>)> = media_analysis_semantic_tone::Entity::find()
        .join(
            JoinType::InnerJoin,
            media_analysis_semantic_tone::Relation::MediaFiles.def(),
        )
        .filter(current_semantic_tone_condition())
        .filter(media_analysis_semantic_tone::Column::FileId.eq(seed_file_id))
        .select_only()
        .columns([
            media_analysis_semantic_tone::Column::ModelSha256,
            media_analysis_semantic_tone::Column::EmbeddingDim,
            media_analysis_semantic_tone::Column::EmbeddingBlob,
        ])
        .into_tuple::<(String, i32, Vec<u8>)>()
        .one(main_db)
        .await?;

    let (seed_model, seed_dim_i32, seed_blob) =
        seed_row.context("Seed file_id has no current Semantic Tone analysis")?;
    let seed_embedding =
        unpack_f32_blob(&seed_blob, Some(usize::try_from(seed_dim_i32).unwrap_or(0)))
            .map_err(|_| anyhow::anyhow!("Seed file_id has no current Semantic Tone analysis"))?;
    let seed_dim = seed_embedding.len();

    let rows: Vec<(i32, i32, Vec<u8>)> = media_analysis_semantic_tone::Entity::find()
        .join(
            JoinType::InnerJoin,
            media_analysis_semantic_tone::Relation::MediaFiles.def(),
        )
        .filter(current_semantic_tone_condition())
        .filter(media_analysis_semantic_tone::Column::ModelSha256.eq(&seed_model))
        .filter(media_analysis_semantic_tone::Column::EmbeddingDim.eq(seed_dim_i32))
        .order_by_asc(media_analysis_semantic_tone::Column::FileId)
        .select_only()
        .columns([
            media_analysis_semantic_tone::Column::FileId,
            media_analysis_semantic_tone::Column::EmbeddingDim,
            media_analysis_semantic_tone::Column::EmbeddingBlob,
        ])
        .into_tuple::<(i32, i32, Vec<u8>)>()
        .all(main_db)
        .await?;

    let mut items: Vec<(u32, Vec<f32>)> = Vec::with_capacity(rows.len());
    for (file_id, embedding_dim, embedding_blob) in rows {
        let Ok(embedding) = unpack_f32_blob(
            &embedding_blob,
            Some(usize::try_from(embedding_dim).unwrap_or(0)),
        ) else {
            continue;
        };
        if embedding.len() != seed_dim {
            continue;
        }
        if let Ok(id) = u32::try_from(file_id) {
            items.push((id, embedding));
        }
    }

    let knn = CalibratedKnn::new_with_dim(seed_dim, items);
    let seed = u32::try_from(seed_file_id).context("Invalid seed_file_id")?;
    knn.nearest_by_id(seed, k, exclude_self)
        .context("Seed file_id has no current Semantic Tone analysis")
}

/// Count occurrences of each qualified semantic tag (`mood:*`, `genre:*`, `instrument:*`)
/// in `media_analysis_semantic_tone` for the currently verified library tracks.
pub async fn list_semantic_tag_frequencies(
    main_db: &MainDbConnection,
) -> Result<Vec<(String, String, u32)>> {
    let tag_jsons: Vec<String> = media_analysis_semantic_tone::Entity::find()
        .join(
            JoinType::InnerJoin,
            media_analysis_semantic_tone::Relation::MediaFiles.def(),
        )
        .filter(current_semantic_tone_condition())
        .select_only()
        .column(media_analysis_semantic_tone::Column::TagsJson)
        .into_tuple::<String>()
        .all(main_db)
        .await?;

    let mut counts: HashMap<(String, String), u32> = HashMap::new();
    for tags_json in tag_jsons {
        let Ok(tags) = serde_json::from_str::<HashMap<String, f64>>(&tags_json) else {
            continue;
        };
        for key in tags.keys() {
            if let Some((kind, term)) = key.split_once(':')
                && matches!(kind, "mood" | "genre" | "instrument")
                && !term.is_empty()
            {
                *counts
                    .entry((kind.to_owned(), term.to_owned()))
                    .or_insert(0) += 1;
            }
        }
    }

    let mut out: Vec<(String, String, u32)> = counts
        .into_iter()
        .map(|((kind, term), count)| (kind, term, count))
        .collect();
    out.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| a.1.cmp(&b.1))
    });
    Ok(out)
}

#[cfg(test)]
mod stream_tests {
    use super::*;
    use chart_analyzer::compat_v1::{CoarseRowSink, CollectRows, Extractor};

    /// The whole-song sub-band energy over every coarse row at once, as the pipeline made it before
    /// the rows streamed: the independent oracle of [`SubbandEnergy`].
    fn coarse_subband_energy(coarse_mag: &[&[f32]]) -> (f64, f64, f64) {
        if coarse_mag.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        let n_bins = coarse_mag[0].len();
        let low_end = front::hz_bin(160.0, front::CN).min(n_bins);
        let mid_end = front::hz_bin(4000.0, front::CN).min(n_bins);
        let high_start = front::hz_bin(5000.0, front::CN).min(n_bins);
        let (mut lo, mut mid, mut hi) = (0.0f64, 0.0f64, 0.0f64);
        for row in coarse_mag {
            for &v in &row[..low_end] {
                lo += (v as f64) * (v as f64);
            }
            for &v in &row[low_end..mid_end] {
                mid += (v as f64) * (v as f64);
            }
            for &v in &row[high_start..] {
                hi += (v as f64) * (v as f64);
            }
        }
        (lo, mid, hi)
    }

    fn song(seconds: f64) -> Vec<f32> {
        let n = (seconds * 22_050.0) as usize;
        let mut seed = 99u64;
        (0..n)
            .map(|i| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let noise = ((seed >> 40) as f32 / (1u64 << 24) as f32) - 0.5;
                let t = i as f32 / 22_050.0;
                0.3 * (t * 440.0 * std::f32::consts::TAU).sin()
                    + 0.2 * (t * 3500.0 * std::f32::consts::TAU).sin()
                    + 0.1 * noise
            })
            .collect()
    }

    fn chunked<S: CoarseRowSink>(
        x: &[f32],
        chunk: usize,
        sink: S,
    ) -> (compat_v1::SemanticToneExtract, S) {
        let mut e = Extractor::with_sink(sink);
        for c in x.chunks(chunk) {
            e.push(c);
        }
        e.finish()
    }

    #[test]
    fn subband_stream_matches_collect_bitwise() {
        let x = song(9.0);
        for chunk in [1000usize, 4096, 22_050 * 20] {
            let (_, rows) = chunked(&x, chunk, CollectRows::default());
            assert!(rows.rows.len() > 100);
            let refs: Vec<&[f32]> = rows.rows.iter().map(Vec::as_slice).collect();
            let want = coarse_subband_energy(&refs);
            let (_, sink) = chunked(&x, chunk, SemanticCoarseSink::new());
            let got = sink.subband.finish();
            assert_eq!(got.0.to_bits(), want.0.to_bits(), "low, chunk {chunk}");
            assert_eq!(got.1.to_bits(), want.1.to_bits(), "mid, chunk {chunk}");
            assert_eq!(got.2.to_bits(), want.2.to_bits(), "high, chunk {chunk}");
        }
        // No samples: no rows, zero energy.
        let (_, sink) = chunked(&[], 1, SemanticCoarseSink::new());
        assert_eq!(sink.subband.finish(), (0.0, 0.0, 0.0));
        assert_eq!(coarse_subband_energy(&[]), (0.0, 0.0, 0.0));
    }

    #[test]
    fn the_stream_assembles_the_same_vector_whatever_the_chunking() {
        let x = song(6.0);
        let rune_61 = [0.1f32; 61];
        let vector = |chunk: usize| {
            let mut s = Semantic285Stream::new();
            for c in x.chunks(chunk) {
                s.push(c);
            }
            let (extract, streamed) = s.finish();
            assemble_285_from_extract(&rune_61, &streamed, &extract).vector
        };
        let a = vector(333);
        let b = vector(22_050 * 10);
        assert!(a.iter().zip(&b).all(|(p, q)| p.to_bits() == q.to_bits()));
    }
}
