//! `diag_pulse`: measures, beside the analysis, what stage 2 of the visualizer analysis plan needs
//! to know before it designs anything: the Fourier tempogram and the pulse of every dev track (and
//! of the synthetic songs), the tempogram's evidence for the tempo's octave, the meter read from
//! the slow beat grid, and the events of the percussive streams. **Dev split only** (a test
//! track is never opened). It chooses nothing, and the charts of the analysis are the ones `eval`
//! writes: the diagnostics only read the front end's result.
//!
//! ```text
//! diag_pulse --out DIR [--tracks tracks.jsonl] [--manifest FILE] [--corpus DIR]
//!            [--synth DIR] [--workers N] [--resume] [--limit N]
//! ```
//!
//! One `DIR/<hash>.json` per dev track (the hash of `eval`'s dumps), `DIR/synth-<name>.json` per
//! synthetic song of `--synth` (the `*.f32` and `*.truth.json` the test `synthetic_genres` writes
//! when `SYNTH_DUMP_DIR` is set). `diag_pulse_report` reads them.

#[allow(dead_code)]
#[path = "support/data.rs"]
mod data;
#[path = "support/metrics.rs"]
mod metrics;
#[allow(dead_code)]
#[path = "support/pulse.rs"]
mod pulse;
#[path = "support/pulse_dump.rs"]
mod pulse_dump;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use chart_analyzer::back::{
    Rhythm, back_with_diag, find_beats, meter_and_downbeats, onset_strength_with, rhythm,
};
use chart_analyzer::chart::Chart;
use chart_analyzer::diag::Diagnostics;
use chart_analyzer::front::{FPS, Front, FrontBuilder, front_with};
use chart_analyzer::np::round_to;
use chart_analyzer::{Params, decode};
use data::{GtzanFilter, Track, Truth, assign_splits, load_corpus, load_manifest};
use fsio::FsIo;
use pulse::tempogram;
use pulse_dump::{Dump, Events, GridMeter, OctaveSums};

const DEFAULT_MANIFEST: &str = "manifest.json"; // under RUNE_EVAL_DATA, see `data::eval_data`
const DEFAULT_GTZAN_LISTS: &str = "gtzan_filtered"; // under RUNE_EVAL_DATA

fn hash_of(path: &str) -> String {
    format!("{:016x}", metrics::fnv1a(path.as_bytes()))
}

fn r4(v: &[f64]) -> Vec<f64> {
    v.iter().map(|&x| round_to(x, 4)).collect()
}

/// The meter read from the beats the tracker finds at `scale` times today's beat period.
fn grid_meter(f: &Front, nc: usize, r: &mut Rhythm, scale: f64, p: &Params) -> Option<GridMeter> {
    if r.period.is_empty() {
        return None;
    }
    let km: Vec<f64> = r
        .odfs
        .low
        .iter()
        .zip(&r.odfs.mid)
        .map(|(a, b)| a + b)
        .collect();
    let period: Vec<f64> = r.period.iter().map(|&x| x * scale).collect();
    let beats = find_beats(&r.odf, &km, &period, p);
    r.beats_t = beats.iter().map(|&i| i as f64 / FPS).collect();
    let (meter, beats) = meter_and_downbeats(f, nc, r, p);
    Some(GridMeter {
        beats: beats.len(),
        beats_per_bar: meter.beats_per_bar,
        meter_conf: meter.confidence,
    })
}

fn events_of(chart: &Chart, diag: &Diagnostics) -> Events {
    Events {
        low: chart.streams.low.events.clone(),
        mid: chart.streams.mid.events.clone(),
        high: chart.streams.high.events.clone(),
        harmonic: chart.streams.harmonic.events.clone(),
        low_mid_share: diag.low.window[1].clone(),
    }
}

/// Everything measured of one song's front-end result.
fn measure(f: &Front, p: &Params, mut d: Dump) -> Dump {
    let (chart, diag) = back_with_diag(f, None, p);
    let (nf, nc) = (f.flux.len(), f.loud.len());
    let odf = onset_strength_with(f, nf, p);
    let tg = tempogram(&odf, p);
    let pulse = tg.pulse(p);
    d.duration = chart.duration;
    d.bpm = chart.tempo.bpm;
    d.tempo_conf = chart.tempo.confidence;
    d.meter = chart.meter.beats_per_bar;
    d.meter_conf = chart.meter.confidence;
    d.drum_measures = diag.drum_measures;
    d.beats = chart
        .beats
        .iter()
        .map(|b| [b.t, b.confidence, b.pos as f64])
        .collect();
    d.pulse_t = r4(&pulse.times);
    d.pulse = r4(&pulse.pulse);
    d.pulse_band = r4(&pulse.pulse_band);
    d.predominant = pulse.predominant;
    let (reference, source) = match (&diag.octave, chart.tempo.bpm > 0.0) {
        (_, true) => (chart.tempo.bpm, "chart"),
        (Some(o), false) => (o.bpm[o.j_final], "viterbi"),
        (None, false) => (0.0, "none"),
    };
    let frames = tg.times.len();
    let mean = |b: f64| {
        (frames > 0 && b > 0.0)
            .then(|| tg.share_at(b).map(|s| s / frames as f64))
            .flatten()
    };
    d.octave = OctaveSums {
        reference_bpm: reference,
        source: source.into(),
        frames,
        at: mean(reference),
        half: mean(reference / 2.0),
        double: mean(reference * 2.0),
    };
    d.chart_r_slow = diag.octave.as_ref().map(|o| o.r_slow);
    d.chart_slow_valid = diag.octave.as_ref().is_some_and(|o| o.slow_valid);
    let mut r = rhythm(f, nf, nc, p);
    d.fast_grid = grid_meter(f, nc, &mut r, 1.0, p);
    d.slow_grid = grid_meter(f, nc, &mut r, 2.0, p);
    d.events = events_of(&chart, &diag);
    d
}

fn track_dump(t: &Track, p: &Params, fsio: &FsIo) -> Result<Dump> {
    let mut builder = FrontBuilder::with_params(chart_analyzer::front::BLOCK, p);
    decode::decode_with(fsio, &t.audio, &AtomicBool::new(false), &mut |s| {
        builder.push(s)
    })?;
    let f = builder.finish();
    let mut d = Dump {
        name: data::file_name(&t.audio),
        audio: t.audio.display().to_string(),
        cell: t.cell.clone(),
        drums: t.drums.name().into(),
        ..Dump::default()
    };
    match &t.truth {
        Truth::None => {}
        Truth::BeatsFile(path) => d.truth_beats = data::read_beats_file(path)?.beats,
        Truth::CorpusJson(path) => d.truth_beats = data::read_corpus_truth(path)?.beats,
        Truth::OnsetsCsv(path) => d.truth_onsets = data::read_onsets_csv(path)?,
    }
    Ok(measure(&f, p, d))
}

fn synth_dump(dir: &Path, name: &str, p: &Params) -> Result<Dump> {
    let bytes = fs::read(dir.join(format!("{name}.f32")))?;
    let x: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect();
    let truth: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join(format!("{name}.truth.json")))?)?;
    let list = |k: &str| -> Vec<f64> {
        truth[k]
            .as_array()
            .map(|a| a.iter().filter_map(serde_json::Value::as_f64).collect())
            .unwrap_or_default()
    };
    let drums = match name {
        "drums_only" | "drums_and_piano" => "yes",
        "mixed" | "piano_then_drums" => "partial",
        _ => "no",
    };
    let d = Dump {
        name: name.into(),
        audio: format!("synthetic/{name}"),
        cell: format!("synthetic/{name}"),
        drums: drums.into(),
        truth_beats: list("beats"),
        truth_onsets: list("onsets"),
        ..Dump::default()
    };
    Ok(measure(&front_with(&x, p), p, d))
}

struct Args {
    out: PathBuf,
    tracks: Option<PathBuf>,
    manifest: PathBuf,
    corpus: Option<PathBuf>,
    synth: Option<PathBuf>,
    workers: usize,
    resume: bool,
    limit: Option<usize>,
}

fn parse(argv: &[String]) -> Result<Args> {
    let mut a = Args {
        out: PathBuf::new(),
        tracks: None,
        manifest: PathBuf::new(),
        corpus: None,
        synth: None,
        workers: 1,
        resume: false,
        limit: None,
    };
    let mut it = argv.iter().cloned();
    while let Some(k) = it.next() {
        let mut val = |what: &str| it.next().with_context(|| format!("{k} needs {what}"));
        match k.as_str() {
            "--out" => a.out = val("a directory")?.into(),
            "--tracks" => a.tracks = Some(val("a file")?.into()),
            "--manifest" => a.manifest = val("a file")?.into(),
            "--corpus" => a.corpus = Some(val("a directory")?.into()),
            "--synth" => a.synth = Some(val("a directory")?.into()),
            "--workers" => a.workers = val("a number")?.parse()?,
            "--resume" => a.resume = true,
            "--limit" => a.limit = Some(val("a number")?.parse()?),
            other => bail!("unknown argument {other}; see the top of diag_pulse.rs"),
        }
    }
    if a.out.as_os_str().is_empty() {
        bail!("--out is needed");
    }
    Ok(a)
}

/// The dev tracks of the manifest and the corpus, split as `eval` splits them.
fn dev_tracks(a: &Args) -> Result<Vec<Track>> {
    let mut tracks = load_manifest(&data::manifest_or(&a.manifest, DEFAULT_MANIFEST))?;
    if let Some(c) = &a.corpus {
        tracks.extend(load_corpus(c)?);
    }
    let lists = data::eval_data(DEFAULT_GTZAN_LISTS);
    let filter = lists
        .join("train_filtered.txt")
        .exists()
        .then(|| GtzanFilter::load(&lists))
        .transpose()?;
    assign_splits(&mut tracks, filter.as_ref());
    // Only the dev split is kept, here, before anything else reads a track.
    tracks.retain(|t| t.split == "dev");
    if let Some(path) = &a.tracks {
        // The dev rows of the run the report compares against must be these tracks.
        let text = fs::read_to_string(path)?;
        let rows: HashSet<String> = text
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .filter(|r| r["split"] == "dev")
            .filter_map(|r| r["audio"].as_str().map(str::to_string))
            .collect();
        let mine: HashSet<String> = tracks
            .iter()
            .map(|t| t.audio.display().to_string())
            .collect();
        if rows != mine {
            bail!(
                "the dev tracks differ from the dev rows of {}: {} against {}",
                path.display(),
                mine.len(),
                rows.len()
            );
        }
    }
    Ok(tracks)
}

fn main() -> Result<()> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let a = parse(&argv)?;
    let p = Params::default();
    fs::create_dir_all(&a.out)?;
    let start = Instant::now();
    if let Some(dir) = &a.synth {
        let mut names: Vec<String> = fs::read_dir(dir)?
            .filter_map(|e| {
                e.ok()?
                    .file_name()
                    .to_str()?
                    .strip_suffix(".f32")
                    .map(str::to_string)
            })
            .collect();
        names.sort();
        for name in names {
            let d = synth_dump(dir, &name, &p).with_context(|| name.clone())?;
            fs::write(
                a.out.join(format!("synth-{name}.json")),
                serde_json::to_vec(&d)?,
            )?;
        }
        eprintln!(
            "synthetic songs done, {:.0} s",
            start.elapsed().as_secs_f64()
        );
    }
    let mut tracks = dev_tracks(&a)?;
    if a.resume {
        tracks.retain(|t| {
            !a.out
                .join(format!("{}.json", hash_of(&t.audio.display().to_string())))
                .exists()
        });
    }
    if let Some(n) = a.limit {
        tracks.truncate(n);
    }
    // The biggest files first, so that the last workers do not each wait on a long track.
    tracks.sort_by_key(|t| std::cmp::Reverse(fs::metadata(&t.audio).map_or(0, |m| m.len())));
    let (next, done, failed) = (
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    );
    let total = tracks.len();
    thread::scope(|scope| {
        for _ in 0..a.workers.max(1) {
            let (tracks, next, done, failed, out, p) = (&tracks, &next, &done, &failed, &a.out, &p);
            scope.spawn(move || {
                let fsio = FsIo::new();
                while let Some(t) = tracks.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let path =
                        out.join(format!("{}.json", hash_of(&t.audio.display().to_string())));
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        track_dump(t, p, &fsio)
                            .and_then(|d| Ok(fs::write(&path, serde_json::to_vec(&d)?)?))
                    }));
                    match result {
                        Ok(Ok(())) => {}
                        Ok(Err(e)) => {
                            failed.fetch_add(1, Ordering::Relaxed);
                            eprintln!("failed: {}: {e:#}", t.audio.display());
                        }
                        Err(_) => {
                            failed.fetch_add(1, Ordering::Relaxed);
                            eprintln!("panicked: {}", t.audio.display());
                        }
                    }
                    let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                    if n % 25 == 0 || n == total {
                        eprintln!("{n}/{total} tracks, {:.0} s", start.elapsed().as_secs_f64());
                    }
                }
            });
        }
    });
    eprintln!(
        "done: {total} dev tracks, {} failed, {:.0} s",
        failed.load(Ordering::Relaxed),
        start.elapsed().as_secs_f64()
    );
    if failed.load(Ordering::Relaxed) > 0 {
        bail!("some tracks failed");
    }
    Ok(())
}
