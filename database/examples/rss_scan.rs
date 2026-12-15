//! One track through the production 285-D scan path in its own process, for `/usr/bin/time -l`
//! (the peak RSS of the scan, Wave A I-rss-scan).
//!
//! ```text
//! rss_scan --audio FILE --model W --split dev --split-file S --manifest M [--full]
//! ```
//!
//! It runs `decode_and_predict_285` (decode, `compat_v1` extraction, the 285-D assembly and the
//! student model), the function the library scan calls. With `--full` it runs
//! `analysis::analyze_audio` first, as the scan does, so the peak is the scan's whole one; without
//! it the 61 values are zeros, which leaves the peak of the 285-D path alone. The track must be a
//! dev track of the pinned split (`support/guard.rs`): no other split is read.

#[path = "../../chart-analyzer/examples/support/guard.rs"]
#[allow(dead_code)]
mod guard;

use std::path::{Path, PathBuf};

use analysis::analysis::{analyze_audio, normalize_analysis_result};
use anyhow::{Context, Result, bail};
use database::actions::semantic_tone::{decode_and_predict_285, to_rune_61};
use fsio::FsIo;
use semantic_tone::SemanticToneStudentModel;

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pinned = guard::open(
        flag(&args, "--split"),
        flag(&args, "--split-file").map(Path::new),
        flag(&args, "--manifest").map(Path::new),
    )?;
    let audio = flag(&args, "--audio").context("--audio FILE")?;
    pinned.check_rows([audio], false)?;
    let model_path = PathBuf::from(flag(&args, "--model").context("--model W")?);
    let model = SemanticToneStudentModel::load_from_file(&model_path, true)
        .map_err(|e| anyhow::anyhow!("{}: {e}", model_path.display()))?;
    if model.input_dim != 285 {
        bail!("{} is not a 285-D model", model_path.display());
    }
    let fsio = FsIo::new();
    let rune_61 = if args.iter().any(|a| a == "--full") {
        let raw =
            analyze_audio(&fsio, audio, 1024, 512, None)?.context("analyze_audio returned None")?;
        to_rune_61(&normalize_analysis_result(&raw))
    } else {
        [0.0f32; 61]
    };
    let start = std::time::Instant::now();
    let (pred, bpm, bpm_confidence, feel_hz, key_id) =
        decode_and_predict_285(&fsio, Path::new(audio), &rune_61, &model)?;
    // A digest of the answer, so a run that changed it is seen next to its RSS.
    let digest: f64 = pred.genre_logits.iter().map(|&v| f64::from(v)).sum::<f64>()
        + pred
            .mtg_tag_logits
            .iter()
            .map(|&v| f64::from(v))
            .sum::<f64>();
    println!(
        "{}",
        serde_json::json!({
            "audio": audio, "bpm": bpm, "bpm_confidence": bpm_confidence, "feel_hz": feel_hz,
            "key_id": key_id, "logit_sum_bits": format!("{:016x}", digest.to_bits()),
            "wall_s": start.elapsed().as_secs_f64(),
        })
    );
    Ok(())
}
