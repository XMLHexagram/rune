//! `ref_loudness FILE OUT_PREFIX`: the numbers the stage-3 reference check compares with
//! pyloudnorm and ffmpeg. Writes `OUT_PREFIX.samples.f32` (the mono 22050 Hz samples the analysis
//! reads, little-endian), `OUT_PREFIX.k.f64` (the same, K-weighted by `loudness::KWeighting`, little-endian)
//! and `OUT_PREFIX.ls.json` (`{hop, ls, lra}`: the short-term loudness of each coarse frame
//! as the chart reads it, and the loudness range). `ref/check_loudness.py` does the comparing.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use anyhow::{Context, Result};
use chart_analyzer::decode::decode_with;
use chart_analyzer::front::{CFPS, FrontBuilder, SR};
use chart_analyzer::loudness::{KWeighting, loudness_range, short_term};
use fsio::FsIo;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let file = PathBuf::from(args.next().context("usage: ref_loudness FILE OUT_PREFIX")?);
    let prefix = args.next().context("usage: ref_loudness FILE OUT_PREFIX")?;
    let (mut samples, mut front) = (Vec::<f32>::new(), FrontBuilder::new());
    decode_with(&FsIo::new(), &file, &AtomicBool::new(false), &mut |s| {
        samples.extend_from_slice(s);
        front.push(s);
    })?;
    let k_power = front.finish().k_power;
    let ls = short_term(&k_power);
    let mut filter = KWeighting::new(SR as f64);
    let k: Vec<u8> = samples
        .iter()
        .flat_map(|&s| filter.process(f64::from(s)).to_le_bytes())
        .collect();
    fs::write(
        format!("{prefix}.samples.f32"),
        samples
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect::<Vec<u8>>(),
    )?;
    fs::write(format!("{prefix}.k.f64"), k)?;
    let json = serde_json::json!({"hop": 1.0 / CFPS, "ls": ls, "lra": loudness_range(&ls), "samples": samples.len()});
    fs::write(format!("{prefix}.ls.json"), serde_json::to_vec(&json)?)?;
    Ok(())
}
