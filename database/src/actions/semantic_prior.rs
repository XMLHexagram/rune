//! The shared runtime resolver of a track's semantic prior (viz-arch phase 3a): which prior the
//! chart analysis of a file may use, and a key that names what the prior depends on so that a
//! retained chart made without it (or with another one) can be told stale.

use std::path::Path;

use anyhow::{Context, Result};
use chart_analyzer::SemanticPrior;
use fsio::FsIo;
use sea_orm::{
    ColumnTrait, ConnectionTrait, EntityTrait, JoinType, QueryFilter, QuerySelect, RelationTrait,
};
use semantic_tone::default_vocab;
use seq_macro::seq;

use crate::actions::analysis::current_analysis_condition;
use crate::actions::semantic_tone::{
    ExtractionMode, PRIOR_CALIBRATION_VERSION, current_semantic_tone_condition,
    decode_and_predict_285, default_vocab_fingerprint, resolve_default_model,
    semantic_prior_from_json, semantic_prior_from_prediction,
};
use crate::entities::{media_analysis, media_analysis_semantic_tone, media_files};

/// Whether Tier 2 (a 285-D prediction made on the fly from the stored `rune_61` row) may be used.
/// Phase 3b measured it on real audio: stored `Decimal` values change no thresholded tag set and no
/// prior (`tier2_decimal_quantisation_keeps_thresholded_predictions` checks it again where the
/// weights are there, they are Git LFS and not in every checkout, and fails if this is `true` and
/// the check does). Tier 2 costs about as much CPU again as the chart analysis itself, and its peak
/// memory is several times higher (`chart-analyzer/P3-PRIOR-EVAL.md`).
pub const TIER2_QUANTIZATION_VERIFIED: bool = true;

/// Whether the runtime resolver reads semantic priors at all. Phase 3b turned it on: on the 864-dev
/// split the combined `None`/`Some` protocol passes the zero-regression gates (no drum-tagged track
/// loses events, no byte changes with no prior), the no-drum cells gain and the backend cost is
/// under 2 % (`chart-analyzer/P3-PRIOR-EVAL.md`). While it is `false`, [`resolve_semantic_prior`]
/// returns the pure signal analysis (still keyed by the file's content). The tiers themselves are
/// tested through [`resolve_semantic_prior_with`].
pub const PRIOR_RUNTIME_ENABLED: bool = true;

/// Which way a prior was resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriorTier {
    /// A current `full_285d` row of this content: no audio was decoded.
    Cached285d,
    /// A 285-D prediction made now from a complete, current `media_analysis` row.
    OnTheFly285d,
    /// No prior: not analysed, no model, an `unknown` or `fallback_61d` row, a stale or
    /// incomplete row, or JSON that does not parse. The analysis is the pure signal's.
    PureDsp,
}

/// A track's resolved semantic prior and what it was made from.
#[derive(Debug, Clone)]
pub struct ResolvedSemanticPrior {
    pub prior: Option<SemanticPrior>,
    /// Names what the prior depends on: the content (hash and size), the extraction mode, the
    /// model, the vocabulary and the calibration version; empty with no prior. A retained chart
    /// made with another key is stale.
    pub prior_key: String,
    pub tier: PriorTier,
}

impl ResolvedSemanticPrior {
    /// No prior and no known content: the pure signal analysis, and an empty key.
    pub fn pure_dsp() -> Self {
        Self {
            prior: None,
            prior_key: String::new(),
            tier: PriorTier::PureDsp,
        }
    }

    /// No prior for the content `(content_hash, content_size)`: the key still names the content,
    /// so that a retained chart of another content (or one made before the content was known)
    /// is not taken for this one.
    pub fn pure_dsp_of(content_hash: &str, content_size: i64) -> Self {
        Self {
            prior: None,
            prior_key: format!("t3|{content_hash}|{content_size}"),
            tier: PriorTier::PureDsp,
        }
    }
}

/// The prior key of a row (see [`ResolvedSemanticPrior::prior_key`]).
pub fn semantic_prior_key(
    tier: &str,
    content_hash: &str,
    content_size: i64,
    mode: ExtractionMode,
    model_sha256: &str,
    vocab_version: &str,
) -> String {
    format!(
        "{tier}|{content_hash}|{content_size}|{}|{model_sha256}|{vocab_version}|{PRIOR_CALIBRATION_VERSION}",
        mode.as_str()
    )
}

/// The 61-D `rune_61` vector of a `media_analysis` row, or `None` when any of its 61 values is
/// missing (NULL) or not finite: unlike `AggregatedAnalysisResult::from`, a missing value is not
/// read as 0.
pub fn complete_rune_61(m: &media_analysis::Model) -> Option<[f32; 61]> {
    use rust_decimal::prelude::ToPrimitive;
    let mut v: Vec<Option<rust_decimal::Decimal>> = vec![
        m.rms,
        m.zcr,
        m.energy,
        m.spectral_centroid,
        m.spectral_flatness,
        m.spectral_slope,
        m.spectral_rolloff,
        m.spectral_spread,
        m.spectral_skewness,
        m.spectral_kurtosis,
    ];
    seq!(N in 0..12 { v.push(m.chroma~N); });
    v.push(m.perceptual_spread);
    v.push(m.perceptual_sharpness);
    seq!(N in 0..24 { v.push(m.perceptual_loudness~N); });
    seq!(N in 0..13 { v.push(m.mfcc~N); });
    let floats: Vec<f32> = v
        .into_iter()
        .map(|d| d.and_then(|d| d.to_f64()).map(|x| x as f32))
        .collect::<Option<Vec<f32>>>()?;
    let out: [f32; 61] = floats.try_into().ok()?;
    out.iter().all(|x| x.is_finite()).then_some(out)
}

/// The semantic prior of the file `file` (at `audio_path`), in three tiers:
///
/// 1. A current `full_285d` row of this content (its `source_hash`/`source_size` are the file's
///    `content_hash`/`content_size`): the prior of the row, no audio decoded.
/// 2. Only when [`TIER2_QUANTIZATION_VERIFIED`]: a complete, current `media_analysis` row, the
///    default model and a file to decode: a 285-D prediction made now from the stored 61-D summary.
/// 3. Anything else, `None`: the pure signal analysis.
///
/// A streamed track (no file) never gets here; the caller passes `None`.
///
/// While [`PRIOR_RUNTIME_ENABLED`] is `false` this is always the pure signal analysis.
pub async fn resolve_semantic_prior(
    db: &impl ConnectionTrait,
    fsio: &FsIo,
    file: &media_files::Model,
    audio_path: &Path,
) -> Result<ResolvedSemanticPrior> {
    resolve_semantic_prior_with(db, fsio, file, audio_path, PRIOR_RUNTIME_ENABLED).await
}

/// [`resolve_semantic_prior`] with the switch given: `enabled == false` is the pure signal
/// analysis keyed by the file's content.
pub async fn resolve_semantic_prior_with(
    db: &impl ConnectionTrait,
    fsio: &FsIo,
    file: &media_files::Model,
    audio_path: &Path,
    enabled: bool,
) -> Result<ResolvedSemanticPrior> {
    let (Some(content_hash), Some(content_size)) = (&file.content_hash, file.content_size) else {
        return Ok(ResolvedSemanticPrior::pure_dsp());
    };
    if content_hash.trim().is_empty() || content_size < 0 {
        return Ok(ResolvedSemanticPrior::pure_dsp());
    }
    let dsp = || ResolvedSemanticPrior::pure_dsp_of(content_hash, content_size);
    if !enabled {
        return Ok(dsp());
    }

    // Tier 1.
    let row = media_analysis_semantic_tone::Entity::find()
        .join(
            JoinType::InnerJoin,
            media_analysis_semantic_tone::Relation::MediaFiles.def(),
        )
        .filter(current_semantic_tone_condition())
        .filter(media_analysis_semantic_tone::Column::FileId.eq(file.id))
        .one(db)
        .await?;
    if let Some(row) = row
        && ExtractionMode::parse(&row.extraction_mode) == ExtractionMode::Full285d
        // A row of another vocabulary (a sidecar beside a custom model) is not read: its tag names
        // do not mean what the default calibration's do.
        && row.vocab_version == default_vocab_fingerprint()
    {
        let prior = semantic_prior_from_json(&row.tags_json, &row.tones_json);
        if prior == SemanticPrior::default() {
            return Ok(dsp());
        }
        return Ok(ResolvedSemanticPrior {
            prior_key: semantic_prior_key(
                "t1",
                &row.source_hash,
                row.source_size,
                ExtractionMode::Full285d,
                &row.model_sha256,
                &row.vocab_version,
            ),
            prior: Some(prior),
            tier: PriorTier::Cached285d,
        });
    }

    // Tier 2.
    if !TIER2_QUANTIZATION_VERIFIED {
        return Ok(dsp());
    }
    let Some(model) = resolve_default_model() else {
        return Ok(dsp());
    };
    if model.input_dim == 187 {
        return Ok(dsp());
    }
    let analysis_row = media_analysis::Entity::find()
        .join(
            JoinType::InnerJoin,
            media_analysis::Relation::MediaFiles.def(),
        )
        .filter(current_analysis_condition())
        .filter(media_analysis::Column::FileId.eq(file.id))
        .one(db)
        .await?;
    let Some(rune_61) = analysis_row.as_ref().and_then(complete_rune_61) else {
        return Ok(dsp());
    };
    let (fsio, path) = (fsio.clone(), audio_path.to_path_buf());
    let predicted = tokio::task::spawn_blocking(move || {
        let (pred, ..) = decode_and_predict_285(&fsio, &path, &rune_61, model)?;
        Ok::<_, anyhow::Error>(semantic_prior_from_prediction(&pred, default_vocab()))
    })
    .await
    .context("Semantic prior worker panicked")?;
    let Ok(prior) = predicted else {
        return Ok(dsp());
    };
    if prior == SemanticPrior::default() {
        return Ok(dsp());
    }
    Ok(ResolvedSemanticPrior {
        prior_key: semantic_prior_key(
            "t2",
            content_hash,
            content_size,
            ExtractionMode::Full285d,
            &model.sha256,
            default_vocab_fingerprint(),
        ),
        prior: Some(prior),
        tier: PriorTier::OnTheFly285d,
    })
}
