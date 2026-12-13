//! Offline Semantic Tone 285-D extraction for the prior evaluation (viz-arch phase 3b).
//!
//! ```text
//! dump_semantic_tone --mode extract --manifest M --split-file S --split dev|test --model W --out RAW
//!     [--priors-out PRIORS] [--threads N] [--limit N]
//! dump_semantic_tone --mode priors --raw RAW --priors-out PRIORS
//! dump_semantic_tone --mode quant  --manifest M --split-file S --split dev --model W --out OUT --sample N
//! dump_semantic_tone --mode bench  --bench pure|tier1|tier2 --raw RAW --sample N [--model W]
//! ```
//!
//! `extract` runs, per track, the pipeline the library scan runs (`analysis::analyze_audio(1024,
//! 512)`, `compat_v1`, `assemble_semantic_tone_285`, `model.predict`, `logits_to_thresholded_probs`)
//! and writes `{audio, dataset, probs, tones, channels, rune_61, ...}` lines, resumable. `priors`
//! makes the `eval --priors` lines `{"audio", "prior"}` of a raw file through
//! `semantic_prior_from_probs`, the one function the database path uses, so the offline evaluation
//! and the runtime cannot drift apart. `quant` compares a fresh 285-D prediction with the one made
//! from a `rune_61` that went through `Decimal::from_f32`. `bench` times the pure analysis and
//! Tier 1 / Tier 2 end to end over an evenly spaced sample, one thread, for `/usr/bin/time -l`.
//!
//! The tracks are the assignments of `split.json` with the given split; the manifest names the
//! dataset of the ones it knows (the prototype corpus is not in it).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use analysis::analysis::{analyze_audio, normalize_analysis_result};
use anyhow::{Context, Result, bail};
use chart_analyzer::{
    Params, PriorValue, SemanticPrior, analyze_file_with_prior, compat_v1, decode,
};
use database::actions::semantic_tone::{
    assemble_285_from_extract, decode_and_predict_285, logits_to_thresholded_probs,
    prediction_from_student, semantic_prior_from_json, semantic_prior_from_probs, to_rune_61,
};
use fsio::FsIo;
use rayon::prelude::*;
use rust_decimal::Decimal;
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use semantic_tone::{SemanticToneStudentModel, default_vocab, is_finite_285};
use serde_json::{Value, json};

#[derive(Default)]
struct Args {
    mode: String,
    manifest: Option<PathBuf>,
    split_file: Option<PathBuf>,
    split: Option<String>,
    model: Option<PathBuf>,
    out: Option<PathBuf>,
    raw: Option<PathBuf>,
    priors_out: Option<PathBuf>,
    threads: usize,
    limit: Option<usize>,
    sample: Option<usize>,
    bench: String,
}

fn parse_args() -> Result<Args> {
    let mut a = Args {
        mode: "extract".into(),
        threads: 4,
        ..Args::default()
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut val = || it.next().with_context(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--mode" => a.mode = val()?,
            "--manifest" => a.manifest = Some(val()?.into()),
            "--split-file" => a.split_file = Some(val()?.into()),
            "--split" => a.split = Some(val()?),
            "--model" => a.model = Some(val()?.into()),
            "--out" => a.out = Some(val()?.into()),
            "--raw" => a.raw = Some(val()?.into()),
            "--priors-out" => a.priors_out = Some(val()?.into()),
            "--threads" => a.threads = val()?.parse()?,
            "--limit" => a.limit = Some(val()?.parse()?),
            "--sample" => a.sample = Some(val()?.parse()?),
            "--bench" => a.bench = val()?,
            other => bail!("unknown flag {other}"),
        }
    }
    Ok(a)
}

struct Track {
    audio: String,
    dataset: String,
}

/// The tracks of `split` in `split.json`, sorted by path, with the dataset the manifest gives.
fn load_tracks(manifest: &Path, split_file: &Path, split: &str) -> Result<Vec<Track>> {
    let m: Vec<Value> = serde_json::from_slice(&fs::read(manifest)?)?;
    let dataset: HashMap<String, String> = m
        .iter()
        .filter_map(|x| {
            Some((
                x["audio"].as_str()?.to_owned(),
                x["dataset"].as_str()?.to_owned(),
            ))
        })
        .collect();
    let s: Value = serde_json::from_slice(&fs::read(split_file)?)?;
    let assignments = s["assignments"].as_object().context("assignments")?;
    let mut out: Vec<Track> = assignments
        .iter()
        .filter(|(_, v)| v.as_str() == Some(split))
        .map(|(k, _)| Track {
            audio: k.clone(),
            dataset: dataset.get(k).cloned().unwrap_or_else(|| "corpus".into()),
        })
        .collect();
    out.sort_by(|a, b| a.audio.cmp(&b.audio));
    Ok(out)
}

fn load_model(path: &Path) -> Result<SemanticToneStudentModel> {
    let model = SemanticToneStudentModel::load_from_file(path, true)
        .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    if model.input_dim != 285 {
        bail!("{} is not a 285-D model", path.display());
    }
    Ok(model)
}

fn lines(path: &Path) -> Result<Vec<Value>> {
    fs::read_to_string(path)
        .with_context(|| path.display().to_string())?
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| Ok(serde_json::from_str(l)?))
        .collect()
}

fn prior_line(
    audio: &str,
    probs: &HashMap<String, f64>,
    tones: &HashMap<String, f64>,
) -> Option<String> {
    let prior = semantic_prior_from_probs(probs, tones);
    // The resolver treats the empty prior as no prior: no line, the track runs with none.
    (prior != SemanticPrior::default()).then(|| json!({"audio": audio, "prior": prior}).to_string())
}

fn f64_map(v: &Value) -> HashMap<String, f64> {
    v.as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, x)| Some((k.clone(), x.as_f64()?)))
                .collect()
        })
        .unwrap_or_default()
}

fn extract_one(fsio: &FsIo, model: &SemanticToneStudentModel, t: &Track) -> Result<Value> {
    let start = Instant::now();
    let raw =
        analyze_audio(fsio, &t.audio, 1024, 512, None)?.context("analyze_audio returned None")?;
    let norm = normalize_analysis_result(&raw);
    let rune_61 = to_rune_61(&norm);
    let analysis_ms = start.elapsed().as_secs_f64() * 1e3;
    let second = Instant::now();
    let (pred, bpm, bpm_conf, feel_hz, _key) =
        decode_and_predict_285(fsio, Path::new(&t.audio), &rune_61, model)?;
    let second_ms = second.elapsed().as_secs_f64() * 1e3;
    let p = prediction_from_student(pred, default_vocab(), bpm, bpm_conf, feel_hz, 0);
    Ok(json!({
        "audio": t.audio,
        "dataset": t.dataset,
        "probs": p.tags,
        "tones": p.tones,
        "channels": p.channels,
        "bpm": bpm,
        "bpm_confidence": bpm_conf,
        "feel_hz": feel_hz,
        "rune_61": rune_61.to_vec(),
        "analysis_ms": analysis_ms,
        "second_pass_ms": second_ms,
        "elapsed_ms": start.elapsed().as_secs_f64() * 1e3,
    }))
}

fn extract(a: &Args) -> Result<()> {
    let (manifest, split_file, split, model, out) = (
        a.manifest.as_deref().context("--manifest")?,
        a.split_file.as_deref().context("--split-file")?,
        a.split.as_deref().context("--split dev|test")?,
        a.model.as_deref().context("--model")?,
        a.out.as_deref().context("--out")?,
    );
    let model = load_model(model)?;
    let mut tracks = load_tracks(manifest, split_file, split)?;
    if let Some(n) = a.limit {
        tracks.truncate(n);
    }
    let tracks = sample(tracks, a.sample.unwrap_or(0));
    let done: HashSet<String> = if out.exists() {
        lines(out)?
            .iter()
            .filter_map(|v| v["audio"].as_str().map(str::to_owned))
            .collect()
    } else {
        HashSet::new()
    };
    let todo: Vec<&Track> = tracks.iter().filter(|t| !done.contains(&t.audio)).collect();
    eprintln!(
        "{} tracks of {split}, {} done, {} to do",
        tracks.len(),
        done.len(),
        todo.len()
    );
    let sink = Mutex::new(BufWriter::new(
        OpenOptions::new().create(true).append(true).open(out)?,
    ));
    let failed = Mutex::new(Vec::<String>::new());
    let counter = AtomicUsize::new(0);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(a.threads.max(1))
        .build()?;
    pool.install(|| {
        todo.par_iter().for_each(|t| {
            let fsio = FsIo::new();
            match extract_one(&fsio, &model, t) {
                Ok(row) => {
                    let mut w = sink.lock().unwrap();
                    let _ = writeln!(w, "{row}");
                    let _ = w.flush();
                }
                Err(e) => failed.lock().unwrap().push(format!("{}: {e:#}", t.audio)),
            }
            let n = counter.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(25) {
                eprintln!("{n}/{}", todo.len());
            }
        });
    });
    let failed = failed.into_inner().unwrap();
    for f in &failed {
        eprintln!("FAILED {f}");
    }
    if let Some(p) = &a.priors_out {
        write_priors(out, p)?;
    }
    if !failed.is_empty() {
        bail!("{} tracks failed", failed.len());
    }
    Ok(())
}

fn write_priors(raw: &Path, out: &Path) -> Result<()> {
    let mut rows: BTreeMap<String, String> = BTreeMap::new();
    for r in lines(raw)? {
        let audio = r["audio"].as_str().context("audio")?.to_owned();
        if let Some(l) = prior_line(&audio, &f64_map(&r["probs"]), &f64_map(&r["tones"])) {
            rows.insert(audio, l);
        }
    }
    let mut w = BufWriter::new(File::create(out)?);
    for l in rows.values() {
        writeln!(w, "{l}")?;
    }
    eprintln!("{} priors in {}", rows.len(), out.display());
    Ok(())
}

/// What `Decimal::from_f32` and the read back of `complete_rune_61` do to the 61 values.
fn through_decimal(v: &[f32; 61]) -> [f32; 61] {
    let mut out = [0.0f32; 61];
    for (o, &x) in out.iter_mut().zip(v) {
        *o = Decimal::from_f32(x)
            .and_then(|d| d.to_f64())
            .map_or(f32::NAN, |x| x as f32);
    }
    out
}

fn rune_61_of(r: &Value) -> Result<[f32; 61]> {
    let v: Vec<f32> = r["rune_61"]
        .as_array()
        .context("rune_61")?
        .iter()
        .map(|x| x.as_f64().unwrap_or(f64::NAN) as f32)
        .collect();
    v.try_into()
        .map_err(|_| anyhow::anyhow!("rune_61 is not 61 long"))
}

fn sample<T>(v: Vec<T>, n: usize) -> Vec<T> {
    let len = v.len();
    if n == 0 || n >= len {
        return v;
    }
    let keep: HashSet<usize> = (0..n).map(|i| i * len / n).collect();
    v.into_iter()
        .enumerate()
        .filter(|(i, _)| keep.contains(i))
        .map(|(_, x)| x)
        .collect()
}

/// Two priors agree when the same heads are there and the values and confidences are
/// within `1e-4` of each other: stored `Decimal` values move a probability by about `1e-7`, which
/// is no reason to call the priors different, but a head that appears or goes is (the confidence is held to the same `1e-4`).
fn priors_agree(a: &SemanticPrior, b: &SemanticPrior) -> bool {
    let head = |x: &Option<PriorValue>, y: &Option<PriorValue>| match (x, y) {
        (None, None) => true,
        (Some(x), Some(y)) => {
            (x.confidence - y.confidence).abs() <= 1e-4 && (x.value - y.value).abs() <= 1e-4
        }
        _ => false,
    };
    head(&a.drum_presence, &b.drum_presence)
        && head(&a.acoustic_solo, &b.acoustic_solo)
        && head(&a.instrumental, &b.instrumental)
        && head(&a.tempo_hint_bpm, &b.tempo_hint_bpm)
        && head(&a.beatless_hint, &b.beatless_hint)
        && head(&a.odd_meter_hint, &b.odd_meter_hint)
        && a.key_hint == b.key_hint
}

/// The thresholded tags, the tones and the head of one prediction.
type Predicted = (HashMap<String, f64>, HashMap<String, f64>, f64);

fn quant_one(fsio: &FsIo, model: &SemanticToneStudentModel, t: &Track) -> Result<Value> {
    let raw = analyze_audio(fsio, &t.audio, 1024, 512, None)?.context("analyze_audio None")?;
    let fresh = to_rune_61(&normalize_analysis_result(&raw));
    let stored = through_decimal(&fresh);
    let cancel = AtomicBool::new(false);
    let mut extractor = compat_v1::Extractor::new();
    let mut pcm_22k: Vec<f32> = Vec::new();
    decode::decode_with(fsio, Path::new(&t.audio), &cancel, &mut |s| {
        pcm_22k.extend_from_slice(s);
        extractor.push(s);
    })?;
    let extract = extractor.finish();
    let predict = |r: &[f32; 61]| -> Result<Predicted> {
        let v = assemble_285_from_extract(r, &pcm_22k, &extract);
        anyhow::ensure!(is_finite_285(&v.vector), "non-finite 285-D vector");
        let pred = model
            .predict(&v.vector)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let probs = logits_to_thresholded_probs(&pred, default_vocab());
        let p = prediction_from_student(pred, default_vocab(), 0.0, 0.0, 0.0, 0);
        Ok((probs, p.tones, 0.0))
    };
    let (pa, ta, _) = predict(&fresh)?;
    let (pb, tb, _) = predict(&stored)?;
    let mut ka: Vec<&String> = pa.keys().collect();
    let mut kb: Vec<&String> = pb.keys().collect();
    ka.sort();
    kb.sort();
    let mut max_dp = 0.0f64;
    for (k, v) in &pa {
        max_dp = max_dp.max((v - pb.get(k).copied().unwrap_or(0.0)).abs());
    }
    for (k, v) in &pb {
        max_dp = max_dp.max((v - pa.get(k).copied().unwrap_or(0.0)).abs());
    }
    let max_dt = ta
        .iter()
        .map(|(k, v)| (v - tb.get(k).copied().unwrap_or(f64::NAN)).abs())
        .fold(0.0, f64::max);
    let (pra, prb) = (
        semantic_prior_from_probs(&pa, &ta),
        semantic_prior_from_probs(&pb, &tb),
    );
    let same_prior = priors_agree(&pra, &prb);
    let max_rune_rel = fresh
        .iter()
        .zip(&stored)
        .map(|(a, b)| f64::from((a - b).abs()) / f64::from(a.abs()).max(1e-6))
        .fold(0.0, f64::max);
    Ok(json!({
        "audio": t.audio,
        "dataset": t.dataset,
        "same_keys": ka == kb,
        "keys_fresh": ka.len(),
        "keys_stored": kb.len(),
        "max_dprob": max_dp,
        "max_dtone": max_dt,
        "same_prior": same_prior,
        "prior_exactly_equal": pra == prb,
        "max_rune_rel": max_rune_rel,
    }))
}

fn quant(a: &Args) -> Result<()> {
    let model = load_model(a.model.as_deref().context("--model")?)?;
    let tracks = load_tracks(
        a.manifest.as_deref().context("--manifest")?,
        a.split_file.as_deref().context("--split-file")?,
        a.split.as_deref().context("--split")?,
    )?;
    let tracks = sample(tracks, a.sample.unwrap_or(0));
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(a.threads.max(1))
        .build()?;
    let rows: Vec<Result<Value>> = pool.install(|| {
        tracks
            .par_iter()
            .map(|t| quant_one(&FsIo::new(), &model, t))
            .collect()
    });
    let mut w = BufWriter::new(File::create(a.out.as_deref().context("--out")?)?);
    let (mut n, mut keys_diff, mut prior_diff, mut prior_inexact, mut failed) = (0, 0, 0, 0, 0);
    let (mut worst_dp, mut worst_dt, mut worst_rel) = (0.0f64, 0.0f64, 0.0f64);
    for r in rows {
        match r {
            Ok(v) => {
                n += 1;
                keys_diff += usize::from(v["same_keys"] != json!(true));
                prior_diff += usize::from(v["same_prior"] != json!(true));
                prior_inexact += usize::from(v["prior_exactly_equal"] != json!(true));
                worst_dp = worst_dp.max(v["max_dprob"].as_f64().unwrap_or(f64::NAN));
                worst_dt = worst_dt.max(v["max_dtone"].as_f64().unwrap_or(f64::NAN));
                worst_rel = worst_rel.max(v["max_rune_rel"].as_f64().unwrap_or(f64::NAN));
                writeln!(w, "{v}")?;
            }
            Err(e) => {
                failed += 1;
                eprintln!("FAILED {e:#}");
            }
        }
    }
    let summary = json!({
        "tracks": n, "failed": failed, "thresholded_key_sets_differ": keys_diff,
        "priors_differ": prior_diff, "priors_not_bit_identical": prior_inexact, "worst_prob_delta": worst_dp, "worst_tone_delta": worst_dt,
        "worst_rune_61_rel": worst_rel,
    });
    writeln!(w, "{}", json!({"summary": summary}))?;
    println!("{summary}");
    Ok(())
}

fn bench(a: &Args) -> Result<()> {
    let raw = lines(a.raw.as_deref().context("--raw")?)?;
    let raw = sample(raw, a.sample.unwrap_or(0));
    let params = Params::default();
    let fsio = FsIo::new();
    let cancel = AtomicBool::new(false);
    let model = match a.bench.as_str() {
        "tier2" => Some(load_model(
            a.model.as_deref().context("--model for tier2")?,
        )?),
        _ => None,
    };
    let (mut walls, mut seconds) = (Vec::new(), 0.0);
    for r in &raw {
        let audio = r["audio"].as_str().context("audio")?;
        let start = Instant::now();
        let prior = match a.bench.as_str() {
            "pure" => None,
            "tier1" => Some(semantic_prior_from_json(
                &r["probs"].to_string(),
                &r["tones"].to_string(),
            )),
            "tier2" => {
                let stored = through_decimal(&rune_61_of(r)?);
                let (pred, ..) = decode_and_predict_285(
                    &fsio,
                    Path::new(audio),
                    &stored,
                    model.as_ref().unwrap(),
                )?;
                let p = prediction_from_student(pred, default_vocab(), 0.0, 0.0, 0.0, 0);
                Some(semantic_prior_from_probs(&p.tags, &p.tones))
            }
            other => bail!("--bench pure|tier1|tier2, not {other:?}"),
        };
        let chart =
            analyze_file_with_prior(&fsio, Path::new(audio), &cancel, prior.as_ref(), &params)?;
        let wall = start.elapsed().as_secs_f64();
        seconds += chart.duration;
        walls.push(wall);
    }
    walls.sort_by(f64::total_cmp);
    let n = walls.len();
    let total: f64 = walls.iter().sum();
    println!(
        "{}",
        json!({
            "bench": a.bench, "tracks": n, "audio_seconds": seconds, "wall_total_s": total,
            "wall_mean_s": total / n.max(1) as f64, "wall_median_s": walls.get(n / 2),
            "wall_p95_s": walls.get((n * 95 / 100).min(n.saturating_sub(1))),
        })
    );
    Ok(())
}

fn main() -> Result<()> {
    let a = parse_args()?;
    match a.mode.as_str() {
        "extract" => extract(&a),
        "priors" => write_priors(
            a.raw.as_deref().context("--raw")?,
            a.priors_out.as_deref().context("--priors-out")?,
        ),
        "quant" => quant(&a),
        "bench" => bench(&a),
        other => bail!("--mode extract|priors|quant|bench, not {other:?}"),
    }
}
