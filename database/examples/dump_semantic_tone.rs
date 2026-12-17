//! Offline Semantic Tone 285-D extraction for the prior evaluation (viz-arch phase 3b).
//!
//! ```text
//! dump_semantic_tone --mode extract --manifest M --split-file S --split dev --model W --out RAW
//!     [--priors-out PRIORS] [--threads N] [--limit N]
//! dump_semantic_tone --mode features --manifest M --split-file S --split dev --out FEATURES
//!     [--threads N] [--limit N]
//! dump_semantic_tone --mode features-diff --a FEATURES --b FEATURES
//! dump_semantic_tone --mode priors --raw RAW --priors-out PRIORS
//! dump_semantic_tone --mode quant  --manifest M --split-file S --split dev --model W --out OUT --sample N
//! dump_semantic_tone --mode bench  --bench pure|tier1|tier2 --raw RAW --sample N [--model W]
//!     --manifest M --split-file S --split dev
//! dump_semantic_tone --mode bench  --bench e2e-tier1 --raw RAW --sample N [--reps R]
//!     --manifest M --split-file S --split dev
//! ```
//!
//! `extract` runs, per track, the pipeline the library scan runs (`analysis::analyze_audio(1024,
//! 512)`, `compat_v1`, `assemble_semantic_tone_285`, `model.predict`, `logits_to_thresholded_probs`)
//! and writes `{audio, dataset, probs, tones, channels, rune_61, ...}` lines, resumable. `priors`
//! makes the `eval --priors` lines `{"audio", "prior"}` of a raw file through
//! `semantic_prior_from_probs`, the one function the database path uses, so the offline evaluation
//! and the runtime cannot drift apart. `quant` compares a fresh 285-D prediction with the one made
//! from a `rune_61` that went through `Decimal::from_f32`. `bench` times the pure analysis and
//! Tier 1 / Tier 2 over an evenly spaced sample, one thread, for `/usr/bin/time -l`. `e2e-tier1`
//! writes the `full_285d` rows into a real (in-memory) SQLite library and times the real
//! `resolve_semantic_prior` plus `analyze_file_with_prior` against the pure analysis, the two
//! interleaved per track; it exits non-zero when Tier 1 costs more than 2 %.
//!
//! `features` (Phase 5a, design §6.4) writes, for each dev track in the order of the audio path, the
//! SHA-256 of its 285-D `f32` vector (little-endian bytes), the one the model reads: what the
//! scan makes from `analysis::analyze_audio` and `compat_v1` over `decode`. It needs no model.
//! Beside the vector it hashes the decoded 22050 Hz PCM and the 61 values, so a difference says
//! where it came from. `features-diff` says whether two such files are equal for every track
//! (`864/864`), and exits non-zero when not. Every mode that reads tracks takes `--split dev`, the
//! pinned `--split-file` and the frozen `--manifest` (`support/guard.rs`, design §2.1).
//!
//! The raw lines are read as strictly as the database path reads a row (`semantic_prior_from_json`):
//! `probs` and `tones` must be JSON objects of numbers (`{}` is a valid empty map; a missing field, a
//! `null` or a non-number value is a rejected row, as it is online). A resumed `extract` checks the
//! split, the model and the vocabulary of the lines already written, and the file must hold exactly
//! the tracks of the split before it is used.
//!
//! The tracks are the assignments of `split.json` with the given split; the manifest names the
//! dataset of the ones it knows (the prototype corpus is not in it).

#[path = "../../chart-analyzer/examples/support/guard.rs"]
#[allow(dead_code)]
mod guard;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use analysis::analysis::{analyze_audio, normalize_analysis_result};
use anyhow::{Context, Result, bail};
use chart_analyzer::{Params, PriorValue, SemanticPrior, analyze_file_with_prior, decode};
use database::actions::semantic_prior::{PriorTier, resolve_semantic_prior};
use database::actions::semantic_tone::{
    CALIBRATED_MODEL_SHA256, ExtractionMode, Semantic285Stream, SemanticToneFilePrediction,
    assemble_285_from_extract, decode_and_predict_285, default_vocab_fingerprint,
    logits_to_thresholded_probs, prediction_from_student, semantic_prior_from_json,
    semantic_prior_from_probs, to_rune_61, upsert_semantic_tone_prediction_with,
};
use database::entities::media_files;
use database::test_fixtures::{causal_library::local_file, fixtures};
use fsio::FsIo;
use rayon::prelude::*;
use rust_decimal::Decimal;
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use sea_orm::{ActiveModelTrait, ActiveValue, Database, DatabaseConnection, IntoActiveModel};
use semantic_tone::{SemanticToneStudentModel, default_vocab, is_finite_285};
use serde_json::{Value, json};
use uuid::Uuid;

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
    reps: usize,
    bench: String,
    a: Option<PathBuf>,
    b: Option<PathBuf>,
}

fn parse_args() -> Result<Args> {
    let mut a = Args {
        mode: "extract".into(),
        threads: 4,
        reps: 3,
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
            "--reps" => a.reps = val()?.parse()?,
            "--bench" => a.bench = val()?,
            "--a" => a.a = Some(val()?.into()),
            "--b" => a.b = Some(val()?.into()),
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
    // Only the pinned dev split, from the frozen manifest and split file (`guard.rs`).
    guard::open(Some(split), Some(split_file), Some(manifest))?;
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
    // The prior calibration was fitted on one model; priors of another are not comparable.
    if model.sha256 != CALIBRATED_MODEL_SHA256 {
        bail!(
            "{} has SHA-256 {}, the calibration is of {CALIBRATED_MODEL_SHA256}",
            path.display(),
            model.sha256
        );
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

/// A raw file may only hold dev tracks, each once: a line of another split, or with none, is refused.
fn check_raw_is_dev(rows: &[Value]) -> Result<()> {
    let mut seen = HashSet::new();
    for r in rows {
        let audio = r["audio"].as_str().context("a line has no audio")?;
        if r["split"].as_str() != Some("dev") {
            bail!("{audio} is of split {}, not dev", r["split"]);
        }
        if !seen.insert(audio) {
            bail!("{audio} is there twice");
        }
    }
    Ok(())
}

/// A field of a raw line as a map of numbers, as strictly as the row of the database is read
/// (`semantic_prior_from_json`): a missing field, a `null`, a non-object or a non-number value is an
/// error; `{}` is a valid empty map.
fn strict_map(row: &Value, key: &str) -> Result<HashMap<String, f64>> {
    let v = row.get(key).with_context(|| format!("{key} is missing"))?;
    serde_json::from_value(v.clone())
        .with_context(|| format!("{key} is not an object of numbers: {v}"))
}

/// The prior of a raw line, through the function the database path calls on the JSON of a row.
/// A line the database would reject is an error here.
fn row_prior(row: &Value) -> Result<SemanticPrior> {
    strict_map(row, "probs")?;
    strict_map(row, "tones")?;
    Ok(semantic_prior_from_json(
        &row["probs"].to_string(),
        &row["tones"].to_string(),
    ))
}

fn extract_one(
    fsio: &FsIo,
    model: &SemanticToneStudentModel,
    split: &str,
    t: &Track,
) -> Result<Value> {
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
        "split": split,
        "model_sha256": model.sha256,
        "vocab_fingerprint": default_vocab_fingerprint(),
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

/// Feeds `f32` values to a hasher as little-endian bytes, in order.
fn feed_f32(h: &mut impl sha2::Digest, values: &[f32]) {
    for v in values {
        h.update(v.to_le_bytes());
    }
}

/// The SHA-256 of `f32` values as little-endian bytes, in hex.
fn sha256_f32(values: &[f32]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    feed_f32(&mut h, values);
    format!("{:x}", h.finalize())
}

/// One dev track's 285-D vector, hashed: `analysis::analyze_audio` for the 61 values, then
/// `decode` into the 22050 Hz PCM and `compat_v1` over it, as `decode_and_predict_285` does, up to
/// the vector (no model).
fn features_one(fsio: &FsIo, t: &Track) -> Result<Value> {
    let raw = analyze_audio(fsio, &t.audio, 1024, 512, None)?.context("analyze_audio None")?;
    let rune_61 = to_rune_61(&normalize_analysis_result(&raw));
    let cancel = AtomicBool::new(false);
    let mut stream = Semantic285Stream::new();
    // The PCM hash is the one the whole buffer had (little-endian `f32`, in order), fed block by
    // block: the samples are not held.
    use sha2::Digest;
    let mut pcm_hash = sha2::Sha256::new();
    let mut pcm_samples = 0usize;
    decode::decode_with(fsio, Path::new(&t.audio), &cancel, &mut |s| {
        feed_f32(&mut pcm_hash, s);
        pcm_samples += s.len();
        stream.push(s);
    })?;
    let (extract, streamed) = stream.finish();
    let out = assemble_285_from_extract(&rune_61, &streamed, &extract);
    anyhow::ensure!(is_finite_285(&out.vector), "non-finite 285-D vector");
    Ok(json!({
        "audio": t.audio,
        "dataset": t.dataset,
        "features_len": out.vector.len(),
        "features_sha256": sha256_f32(&out.vector),
        "pcm_samples": pcm_samples,
        "pcm_sha256": format!("{:x}", pcm_hash.finalize()),
        "rune_61_sha256": sha256_f32(&rune_61),
    }))
}

fn features(a: &Args) -> Result<()> {
    let (manifest, split_file, split, out) = (
        a.manifest.as_deref().context("--manifest")?,
        a.split_file.as_deref().context("--split-file")?,
        a.split.as_deref().context("--split dev")?,
        a.out.as_deref().context("--out")?,
    );
    let mut tracks = load_tracks(manifest, split_file, split)?;
    let whole = a.limit.is_none();
    if let Some(n) = a.limit {
        tracks.truncate(n);
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(a.threads.max(1))
        .build()?;
    let counter = AtomicUsize::new(0);
    let total = tracks.len();
    let rows: Vec<Result<Value>> = pool.install(|| {
        tracks
            .par_iter()
            .map(|t| {
                let row =
                    features_one(&FsIo::new(), t).with_context(|| format!("{}: features", t.audio));
                let n = counter.fetch_add(1, Ordering::Relaxed) + 1;
                if n.is_multiple_of(25) {
                    eprintln!("{n}/{total}");
                }
                row
            })
            .collect()
    });
    let rows: Vec<Value> = rows.into_iter().collect::<Result<_>>()?;
    let pinned = guard::open(Some(split), Some(split_file), Some(manifest))?;
    pinned.check_rows(rows.iter().filter_map(|r| r["audio"].as_str()), whole)?;
    let mut w = BufWriter::new(File::create(out)?);
    // The first line is the identity of the file; the rows follow in the order of the audio path
    // (the order of `load_tracks`), one line each.
    writeln!(w, "{}", json!({"identity": pinned.identity()}))?;
    for r in &rows {
        writeln!(w, "{r}")?;
    }
    w.flush()?;
    eprintln!("{} tracks hashed in {}", rows.len(), out.display());
    Ok(())
}

/// The `(identity, rows by audio)` of a `features` file; refuses another split or manifest, a
/// track twice, and a track that is not a dev one is caught by `features` itself.
fn read_features(path: &Path) -> Result<BTreeMap<String, Value>> {
    let all = lines(path)?;
    let (head, rows) = all.split_first().context("an empty features file")?;
    guard::check_identity(head.get("identity"), true)
        .with_context(|| path.display().to_string())?;
    let mut by_audio = BTreeMap::new();
    for r in rows {
        let audio = r["audio"]
            .as_str()
            .context("a row has no audio")?
            .to_owned();
        if by_audio.insert(audio.clone(), r.clone()).is_some() {
            bail!("{}: {audio} is there twice", path.display());
        }
    }
    Ok(by_audio)
}

/// Whether two `features` files are equal for every track: the verdict line, and an error if not.
fn features_diff(a: &Path, b: &Path) -> Result<String> {
    let (x, y) = (read_features(a)?, read_features(b)?);
    if x.keys().ne(y.keys()) {
        bail!(
            "the files have different tracks: {} and {}",
            x.len(),
            y.len()
        );
    }
    let mut differ: Vec<String> = vec![];
    for (audio, r) in &x {
        if r != &y[audio] {
            differ.push(format!(
                "{audio}: features {}, pcm {}, rune_61 {}",
                r["features_sha256"] == y[audio]["features_sha256"],
                r["pcm_sha256"] == y[audio]["pcm_sha256"],
                r["rune_61_sha256"] == y[audio]["rune_61_sha256"]
            ));
        }
    }
    if !differ.is_empty() {
        bail!(
            "FEATURES DIFFER: {}/{} tracks equal; first differences: {}",
            x.len() - differ.len(),
            x.len(),
            differ
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ")
        );
    }
    Ok(format!(
        "FEATURES EQUAL: {n}/{n} tracks, 285-D vector, decoded PCM and 61 values bit for bit",
        n = x.len()
    ))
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
    let expected: HashSet<&str> = tracks.iter().map(|t| t.audio.as_str()).collect();
    let vocab = default_vocab_fingerprint();
    let done: HashSet<String> = if out.exists() {
        let mut done = HashSet::new();
        for r in lines(out)? {
            let audio = r["audio"].as_str().context("a line has no audio")?;
            for (field, want) in [
                ("split", split),
                ("model_sha256", model.sha256.as_str()),
                ("vocab_fingerprint", vocab),
            ] {
                if r[field].as_str() != Some(want) {
                    bail!(
                        "{}: {audio} has {field} {}, this run has {want:?}: not resuming",
                        out.display(),
                        r[field]
                    );
                }
            }
            if !done.insert(audio.to_owned()) {
                bail!("{}: {audio} is there twice", out.display());
            }
        }
        done
    } else {
        HashSet::new()
    };
    if let Some(extra) = done.iter().find(|d| !expected.contains(d.as_str())) {
        bail!(
            "{} has {extra}, which is not a track of this run",
            out.display()
        );
    }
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
            let result = extract_one(&fsio, &model, split, t).and_then(|row| {
                let mut w = sink.lock().unwrap();
                writeln!(w, "{row}")?;
                w.flush()?;
                Ok(())
            });
            if let Err(e) = result {
                failed.lock().unwrap().push(format!("{}: {e:#}", t.audio));
            }
            let n = counter.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(25) {
                eprintln!("{n}/{}", todo.len());
            }
        });
    });
    sink.into_inner().unwrap().flush()?;
    let failed = failed.into_inner().unwrap();
    for f in &failed {
        eprintln!("FAILED {f}");
    }
    if !failed.is_empty() {
        bail!("{} tracks failed", failed.len());
    }
    // The file must hold exactly the tracks of the split.
    let rows = lines(out)?;
    let got: HashSet<&str> = rows.iter().filter_map(|r| r["audio"].as_str()).collect();
    if rows.len() != expected.len() || got != expected {
        bail!(
            "{} has {} lines for {} tracks of {split}: not complete",
            out.display(),
            rows.len(),
            expected.len()
        );
    }
    eprintln!(
        "{} of {} tracks of {split} in {}",
        rows.len(),
        expected.len(),
        out.display()
    );
    if let Some(p) = &a.priors_out {
        write_priors(out, p)?;
    }
    Ok(())
}

fn write_priors(raw: &Path, out: &Path) -> Result<()> {
    let mut rows: BTreeMap<String, String> = BTreeMap::new();
    let raw_lines = lines(raw)?;
    check_raw_is_dev(&raw_lines).with_context(|| raw.display().to_string())?;
    for r in raw_lines {
        let audio = r["audio"].as_str().context("audio")?.to_owned();
        let prior =
            row_prior(&r).with_context(|| format!("{audio}: the database would reject it"))?;
        // The resolver treats the empty prior as no prior: no line, the track runs with none.
        if prior != SemanticPrior::default() {
            rows.insert(
                audio.clone(),
                json!({"audio": audio, "prior": prior}).to_string(),
            );
        }
    }
    let mut w = BufWriter::new(File::create(out)?);
    for l in rows.values() {
        writeln!(w, "{l}")?;
    }
    w.flush()?;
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

/// Two priors agree when the same heads are there, their values and confidences are within `1e-4`
/// of each other (stored `Decimal` values move a probability by about `1e-7`, no reason to call the
/// priors different) and the analysis would believe the same heads: a head that crosses
/// `prior_min_conf` between the two (`0.7999999` against `0.8000001`) is a difference, however small.
fn priors_agree(a: &SemanticPrior, b: &SemanticPrior) -> bool {
    let near = |x: &Option<PriorValue>, y: &Option<PriorValue>| match (x, y) {
        (None, None) => true,
        (Some(x), Some(y)) => {
            (x.confidence - y.confidence).abs() <= 1e-4 && (x.value - y.value).abs() <= 1e-4
        }
        _ => false,
    };
    let params = Params::default();
    let (sa, sb) = (a.sanitize(&params), b.sanitize(&params));
    near(&a.drum_presence, &b.drum_presence)
        && near(&a.acoustic_solo, &b.acoustic_solo)
        && near(&a.instrumental, &b.instrumental)
        && near(&a.tempo_hint_bpm, &b.tempo_hint_bpm)
        && near(&a.beatless_hint, &b.beatless_hint)
        && near(&a.odd_meter_hint, &b.odd_meter_hint)
        && a.key_hint == b.key_hint
        && sa.drum_presence.is_some() == sb.drum_presence.is_some()
        && sa.acoustic_solo.is_some() == sb.acoustic_solo.is_some()
        && sa.instrumental.is_some() == sb.instrumental.is_some()
        && sa.tempo_hint_bpm.is_some() == sb.tempo_hint_bpm.is_some()
        && sa.beatless_hint.is_some() == sb.beatless_hint.is_some()
        && sa.odd_meter_hint.is_some() == sb.odd_meter_hint.is_some()
}

/// The thresholded tags, the tones and the head of one prediction.
type Predicted = (HashMap<String, f64>, HashMap<String, f64>, f64);

fn quant_one(fsio: &FsIo, model: &SemanticToneStudentModel, t: &Track) -> Result<Value> {
    let raw = analyze_audio(fsio, &t.audio, 1024, 512, None)?.context("analyze_audio None")?;
    let fresh = to_rune_61(&normalize_analysis_result(&raw));
    let stored = through_decimal(&fresh);
    let cancel = AtomicBool::new(false);
    let mut stream = Semantic285Stream::new();
    decode::decode_with(fsio, Path::new(&t.audio), &cancel, &mut |s| {
        stream.push(s);
    })?;
    // One extraction serves both predictions; the `fresh` and the `stored` 61-D each run their own
    // assembly and prediction.
    let (extract, streamed) = stream.finish();
    let predict = |r: &[f32; 61]| -> Result<Predicted> {
        let v = assemble_285_from_extract(r, &streamed, &extract);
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

/// One Tier 1 analysis through the real resolver: the seconds of the resolution (SQL and JSON) and
/// of the whole. The row must be read as Tier 1, or the measurement is of something else.
async fn tier1_once(
    db: &DatabaseConnection,
    fsio: &FsIo,
    file: &media_files::Model,
    path: &Path,
    cancel: &AtomicBool,
    params: &Params,
) -> Result<(f64, f64)> {
    let t = Instant::now();
    let resolved = resolve_semantic_prior(db, fsio, file, path).await?;
    let resolve = t.elapsed().as_secs_f64();
    anyhow::ensure!(
        resolved.tier == PriorTier::Cached285d && resolved.prior.is_some(),
        "{} was not resolved as Tier 1",
        path.display()
    );
    analyze_file_with_prior(fsio, path, cancel, resolved.prior.as_ref(), params)?;
    Ok((resolve, t.elapsed().as_secs_f64()))
}

/// The largest Tier 1 cost over the pure analysis the budget allows.
const TIER1_BUDGET: f64 = 0.02;

/// Tier 1 end to end: the `full_285d` rows go into a real SQLite library, and per track the real
/// `resolve_semantic_prior` plus `analyze_file_with_prior` is timed against the pure analysis. The two
/// run one after the other on the same track, in the order alternating, `--reps` times, so that the
/// page cache and the clock drift fall on both. Exits non-zero beyond [`TIER1_BUDGET`].
fn bench_e2e_tier1(a: &Args, raw: &[Value]) -> Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let params = Params::default();
    let fsio = FsIo::new();
    let cancel = AtomicBool::new(false);
    let (pure, tier1, resolve, seconds, best_pure, best_tier1) = rt.block_on(async {
        let db = Database::connect("sqlite::memory:").await?;
        fixtures::migrate(&db, Uuid::new_v4()).await?;
        let mut files = Vec::new();
        for (i, r) in raw.iter().enumerate() {
            let id = i32::try_from(i)? + 1;
            let audio = r["audio"].as_str().context("audio")?.to_owned();
            let model = local_file(&db, id, Uuid::new_v4(), &format!("e2e-{id}.flac")).await?;
            let (hash, size) = (format!("hash-{id}"), 1_000 + i64::from(id));
            let mut active = model.into_active_model();
            active.content_hash = ActiveValue::Set(Some(hash.clone()));
            active.content_size = ActiveValue::Set(Some(size));
            let file = active.update(&db).await?;
            let pred = SemanticToneFilePrediction {
                bpm: 0.0,
                bpm_confidence: 0.0,
                feel_hz: 0.0,
                key_id: 0,
                tones: strict_map(r, "tones")?,
                channels: strict_map(r, "channels")?,
                tags: strict_map(r, "probs")?,
                embedding: vec![0.0; 64],
            };
            upsert_semantic_tone_prediction_with(
                &db,
                id,
                &hash,
                size,
                &file.source_uuid,
                CALIBRATED_MODEL_SHA256,
                default_vocab_fingerprint(),
                ExtractionMode::Full285d,
                &pred,
            )
            .await?;
            files.push((file, audio));
        }
        let (mut pure, mut tier1, mut resolve, mut seconds) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        // The best repetition of each track: a load spike of the machine falls on one repetition.
        let mut best = vec![(f64::INFINITY, f64::INFINITY); files.len()];
        for rep in 0..a.reps.max(1) {
            for (i, (file, audio)) in files.iter().enumerate() {
                let path = Path::new(audio);
                let run_pure = |seconds: &mut f64| -> Result<f64> {
                    let t = Instant::now();
                    let chart = analyze_file_with_prior(&fsio, path, &cancel, None, &params)?;
                    *seconds += chart.duration;
                    Ok(t.elapsed().as_secs_f64())
                };
                let (tp, tr, t1);
                if (rep + i) % 2 == 0 {
                    tp = run_pure(&mut seconds)?;
                    (tr, t1) = tier1_once(&db, &fsio, file, path, &cancel, &params).await?;
                } else {
                    (tr, t1) = tier1_once(&db, &fsio, file, path, &cancel, &params).await?;
                    tp = run_pure(&mut seconds)?;
                }
                pure += tp;
                tier1 += t1;
                best[i].0 = best[i].0.min(tp);
                best[i].1 = best[i].1.min(t1);
                resolve += tr;
            }
        }
        let (best_pure, best_tier1) = best.iter().fold((0.0, 0.0), |(p, t), b| (p + b.0, t + b.1));
        Ok::<_, anyhow::Error>((pure, tier1, resolve, seconds, best_pure, best_tier1))
    })?;
    // The budget is held on the best repetitions; the totals are reported as they are.
    let overhead = (best_tier1 - best_pure) / best_pure;
    let overhead_total = (tier1 - pure) / pure;
    println!(
        "{}",
        json!({
            "bench": "e2e-tier1", "tracks": raw.len(), "reps": a.reps.max(1),
            "pure_total_s": pure, "tier1_total_s": tier1, "resolve_total_s": resolve,
            "overhead": overhead, "best_pure_s": best_pure, "best_tier1_s": best_tier1, "overhead_of_totals": overhead_total, "budget": TIER1_BUDGET, "audio_seconds_pure_runs": seconds,
        })
    );
    if overhead > TIER1_BUDGET {
        bail!(
            "Tier 1 costs {:.2} %, the budget is {:.0} %",
            overhead * 100.0,
            TIER1_BUDGET * 100.0
        );
    }
    Ok(())
}

/// The audio of every line of a raw file must be in the frozen dev list: checked before any audio
/// is read (the `split` label of a line is the file's own word, the pinned split file is not).
fn check_raw_in_pinned_dev(pinned: &guard::Pinned, rows: &[Value]) -> Result<()> {
    pinned.check_rows(rows.iter().filter_map(|r| r["audio"].as_str()), false)
}

fn bench(a: &Args) -> Result<()> {
    let raw = lines(a.raw.as_deref().context("--raw")?)?;
    check_raw_is_dev(&raw)?;
    let pinned = guard::open(
        a.split.as_deref(),
        a.split_file.as_deref(),
        a.manifest.as_deref(),
    )?;
    check_raw_in_pinned_dev(&pinned, &raw)?;
    let raw = sample(raw, a.sample.unwrap_or(0));
    if a.bench == "e2e-tier1" {
        return bench_e2e_tier1(a, &raw);
    }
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
        "features" => features(&a),
        "features-diff" => {
            let verdict = features_diff(
                a.a.as_deref().context("--a")?,
                a.b.as_deref().context("--b")?,
            )?;
            println!("{verdict}");
            Ok(())
        }
        other => bail!("--mode extract|priors|quant|bench|features|features-diff, not {other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bench_line_must_be_a_track_of_the_frozen_dev_list() {
        let pinned = guard::Pinned::of_dev_tracks(&["/a.wav", "/b.wav"]);
        let line = |audio: &str| json!({"audio": audio, "split": "dev"});
        assert!(check_raw_in_pinned_dev(&pinned, &[line("/a.wav"), line("/b.wav")]).is_ok());
        // The line says dev and the pinned split does not list the track.
        let e = check_raw_in_pinned_dev(&pinned, &[line("/a.wav"), line("/z.wav")]);
        assert!(
            e.unwrap_err()
                .to_string()
                .contains("not in the pinned split")
        );
        // A line twice.
        assert!(check_raw_in_pinned_dev(&pinned, &[line("/a.wav"), line("/a.wav")]).is_err());
    }

    #[test]
    fn two_features_files_are_equal_only_when_every_hash_is() {
        let dir = std::env::temp_dir().join(format!("features-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let identity = json!({"identity": {"split": "dev", "split_sha256": guard::SPLIT_SHA256,
            "manifest_sha256": guard::MANIFEST_SHA256}});
        let row = |audio: &str, f: &str| json!({"audio": audio, "features_sha256": f, "pcm_sha256": "p", "rune_61_sha256": "r"});
        let write = |name: &str, head: &Value, rows: &[Value]| {
            let path = dir.join(name);
            let mut text = format!("{head}\n");
            for r in rows {
                text += &format!("{r}\n");
            }
            fs::write(&path, text).unwrap();
            path
        };
        let rows = [row("a", "1"), row("b", "2")];
        let a = write("a", &identity, &rows);
        let same = write("same", &identity, &rows);
        assert!(features_diff(&a, &same).unwrap().contains("2/2"));
        let changed = write("changed", &identity, &[row("a", "1"), row("b", "3")]);
        assert!(
            features_diff(&a, &changed)
                .unwrap_err()
                .to_string()
                .contains("1/2")
        );
        let fewer = write("fewer", &identity, &rows[..1]);
        assert!(features_diff(&a, &fewer).is_err());
        let twice = write("twice", &identity, &[row("a", "1"), row("a", "1")]);
        assert!(features_diff(&twice, &twice).is_err());
        // A file of another split or manifest, or with no identity, is refused.
        let other = json!({"identity": {"split": "dev", "split_sha256": "0",
            "manifest_sha256": guard::MANIFEST_SHA256}});
        assert!(features_diff(&write("other", &other, &rows), &a).is_err());
        assert!(features_diff(&write("none", &json!({}), &rows), &a).is_err());
        assert_eq!(sha256_f32(&[]), sha256_f32(&[]));
        assert_ne!(sha256_f32(&[0.0]), sha256_f32(&[-0.0]));
        let _ = fs::remove_dir_all(&dir);
    }

    fn pv(v: f64) -> Option<PriorValue> {
        Some(PriorValue {
            value: v,
            confidence: v,
        })
    }

    /// What the database does with the JSON of a row, line by line: whatever it rejects the offline
    /// path rejects, and whatever it reads the offline path reads the same.
    #[test]
    fn a_raw_line_is_read_as_strictly_as_a_database_row() {
        let tones = json!({"acousticness": 0.5});
        let good = json!({"probs": {"instrument:piano": 0.9}, "tones": tones});
        let cases = [
            // (line, rejected)
            (good.clone(), false),
            (json!({"probs": {}, "tones": {}}), false),
            (json!({"probs": {}, "tones": tones}), false),
            (
                json!({"probs": {"genre:classical": 0.9, "instrument:drums": null}, "tones": tones}),
                true,
            ),
            (
                json!({"probs": {"genre:classical": "0.9"}, "tones": tones}),
                true,
            ),
            (json!({"probs": [], "tones": tones}), true),
            (json!({"probs": null, "tones": tones}), true),
            (json!({"tones": tones}), true),
            (json!({"probs": {"genre:classical": 0.9}}), true),
            (json!({"probs": {"genre:classical": 0.9}, "tones": 3}), true),
        ];
        for (line, rejected) in cases {
            let offline = row_prior(&line);
            assert_eq!(offline.is_err(), rejected, "{line}");
            let online = semantic_prior_from_json(
                &line.get("probs").map_or("null".into(), Value::to_string),
                &line.get("tones").map_or("null".into(), Value::to_string),
            );
            match offline {
                // A rejected row is the empty prior online.
                Err(_) => assert_eq!(online, SemanticPrior::default(), "{line}"),
                Ok(prior) => assert_eq!(prior, online, "{line}"),
            }
        }
        // A partial map is not rejected: the head it cannot make is `None`, as online.
        let partial = row_prior(&json!({"probs": {"instrument:piano": 0.9}, "tones": {}})).unwrap();
        assert!(partial.acoustic_solo.is_none());
    }

    /// A head that crosses `prior_min_conf` between the fresh and the stored value is a difference,
    /// though the two values are 2e-7 apart.
    #[test]
    fn priors_across_the_confidence_floor_do_not_agree() {
        let min = Params::default().prior_min_conf;
        let below = SemanticPrior {
            acoustic_solo: pv(min - 1e-7),
            ..SemanticPrior::default()
        };
        let above = SemanticPrior {
            acoustic_solo: pv(min + 1e-7),
            ..SemanticPrior::default()
        };
        assert!(!priors_agree(&below, &above));
        assert!(priors_agree(&above, &above));
        // Both on one side, a little apart, still agree; a head that goes does not.
        let above2 = SemanticPrior {
            acoustic_solo: pv(min + 5e-5),
            ..SemanticPrior::default()
        };
        assert!(priors_agree(&above, &above2));
        assert!(!priors_agree(&above, &SemanticPrior::default()));
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dump_st_{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn priors_mode_fails_on_a_line_the_database_would_reject() {
        let dir = tmp("priors");
        let raw = dir.join("raw.jsonl");
        let ok = json!({"audio": "a.wav", "split": "dev", "probs": {"instrument:piano": 0.9}, "tones": {"acousticness": 0.5}});
        let bad = json!({"audio": "b.wav", "split": "dev", "probs": {"instrument:piano": null}, "tones": {"acousticness": 0.5}});
        fs::write(&raw, format!("{ok}\n{bad}\n")).unwrap();
        let err = write_priors(&raw, &dir.join("p.jsonl")).unwrap_err();
        assert!(format!("{err:#}").contains("b.wav"), "{err:#}");
        fs::write(&raw, format!("{ok}\n")).unwrap();
        write_priors(&raw, &dir.join("p.jsonl")).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("p.jsonl"))
                .unwrap()
                .lines()
                .count(),
            1
        );
        let _ = fs::remove_dir_all(dir);
    }
}
