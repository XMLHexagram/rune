//! `eval`: runs the analyzer over a manifest (and the prototype corpus) and scores every track.
//!
//! ```text
//! eval --out DIR [--manifest FILE] [--corpus DIR] [--dataset D]... [--cell C]...
//!      [--subset dev|test|all] [--workers N] [--limit N] [--resume]
//! eval --out DIR --from-jsonl FILE        # only the summary, from an earlier tracks.jsonl
//! eval --make-split FILE [--manifest FILE] [--corpus DIR]
//! eval compare BASE NEW [--base-charts DIR --new-charts DIR] [--out FILE]
//! ```
//!
//! It writes `DIR/tracks.jsonl` (one row per track, as each finishes), `DIR/summary.json` and
//! `DIR/summary.md` (per cell and per dev/test subset: means with bootstrap intervals). The
//! metrics are in `support/metrics.rs` (ports of `mir_eval`, with `trim_beats` off). The cells,
//! the drum tags and the dev/test split are defined here, in code, so that all can be
//! regenerated. The analysis is the public API as it is: `analyze_file`.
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

#[path = "support/metrics.rs"]
mod metrics;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{BufWriter, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail};
use chart_analyzer::analyze_file;
use chart_analyzer::chart::Chart;
use fsio::FsIo;
use metrics::{Bin, ECE_BINS, TempoClass};
use serde_json::{Value, json};

const DEFAULT_MANIFEST: &str = "/Volumes/SSD2T2/rune-eval-data/manifest.json";
const BOOTSTRAP_REPS: usize = 1000;

/// Whether a cell's music has drums. Independent of the analyzer: it is what the dataset and the
/// genre say, so that the phantom-drum rate can be read on the cells that have none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Drums {
    Yes,
    No,
    Unknown,
}

impl Drums {
    fn name(self) -> &'static str {
        match self {
            Drums::Yes => "yes",
            Drums::No => "no",
            Drums::Unknown => "unknown",
        }
    }
}

/// The drum tag of a cell, by the cell name's prefix (first match):
///
/// - GTZAN classical and jazz: unknown (jazz has brushes and some drumless trios; classical has
///   timpani, none of it drum kit);
/// - GTZAN blues, country, disco, hiphop, metal, pop, reggae, rock: drums;
/// - Ballroom: drums;
/// - ASAP and SMD: solo piano, no drums;
/// - the prototype corpus: built songs have drums, the rubato piano has none, the real songs
///   are not tagged.
const DRUM_TAGS: &[(&str, Drums)] = &[
    ("gtzan/classical", Drums::Unknown),
    ("gtzan/jazz", Drums::Unknown),
    ("gtzan/", Drums::Yes),
    ("ballroom/", Drums::Yes),
    ("asap/", Drums::No),
    ("smd/", Drums::No),
    ("corpus/built", Drums::Yes),
    ("corpus/rubato", Drums::No),
    ("corpus/real", Drums::Unknown),
];

fn drum_tag(cell: &str, tags: &[String]) -> Drums {
    // A tag in the manifest wins over the table.
    if tags.iter().any(|t| t == "no-drums") {
        return Drums::No;
    }
    if tags.iter().any(|t| t == "drums") {
        return Drums::Yes;
    }
    DRUM_TAGS
        .iter()
        .find(|(prefix, _)| cell.starts_with(prefix))
        .map_or(Drums::Unknown, |&(_, d)| d)
}

/// Where a track's truth is, read when the track is scored.
#[derive(Clone, Debug)]
enum Truth {
    None,
    /// A Beat This! `.beats` file: `time beat-number` per line; number 1 is a downbeat.
    BeatsFile(PathBuf),
    /// A prototype `*.truth.json`: `beats: [{t, pos}]` (pos 0 is a downbeat; none for rubato).
    CorpusJson(PathBuf),
    /// An SMD `csv`: `Start;Duration;Pitch;...`.
    OnsetsCsv(PathBuf),
}

#[derive(Clone, Debug)]
struct Track {
    dataset: String,
    cell: String,
    audio: PathBuf,
    truth: Truth,
    drums: Drums,
    split: &'static str,
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn parent_name(p: &Path) -> String {
    p.parent().map(file_name).unwrap_or_default()
}

/// The cell of a manifest entry, from its path: the GTZAN genre folder, the Ballroom style
/// folder, `piano-classical` and the composer (the first word of the file name) for ASAP, and
/// `piano-onsets` for SMD.
fn cell_of(dataset: &str, audio: &Path) -> String {
    match dataset {
        "gtzan" | "ballroom" => format!("{dataset}/{}", parent_name(audio)),
        "asap" => {
            let name = file_name(audio);
            let composer = name.split('_').next().unwrap_or("unknown");
            format!("asap/piano-classical/{composer}")
        }
        "smd" => "smd/piano-onsets".to_string(),
        other => format!("{other}/all"),
    }
}

fn load_manifest(path: &Path) -> Result<Vec<Track>> {
    let list: Value =
        serde_json::from_slice(&fs::read(path).with_context(|| path.display().to_string())?)?;
    let mut out = vec![];
    for e in list.as_array().context("the manifest is not a list")? {
        let text = |k: &str| e.get(k).and_then(Value::as_str);
        let dataset = text("dataset")
            .context("an entry has no dataset")?
            .to_string();
        let audio = PathBuf::from(text("audio").context("an entry has no audio")?);
        let tags: Vec<String> = e
            .get("tags")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|t| t.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let truth = match (text("beats"), text("onsets_csv")) {
            (Some(b), _) => Truth::BeatsFile(b.into()),
            (None, Some(c)) => Truth::OnsetsCsv(c.into()),
            _ => Truth::None,
        };
        let cell = cell_of(&dataset, &audio);
        let drums = drum_tag(&cell, &tags);
        out.push(Track {
            dataset,
            cell,
            audio,
            truth,
            drums,
            split: "test",
        });
    }
    Ok(out)
}

/// The prototype corpus: `songs/built_*.wav` (cell `corpus/built`), `songs/rubato_*.wav`
/// (`corpus/rubato`, truth with no beats) and `real/*` (`corpus/real`, no truth).
fn load_corpus(dir: &Path) -> Result<Vec<Track>> {
    let mut out = vec![];
    let list = |sub: &str, ext: &str| -> Result<Vec<PathBuf>> {
        let mut v: Vec<PathBuf> = fs::read_dir(dir.join(sub))
            .with_context(|| dir.join(sub).display().to_string())?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| ext.is_empty() || p.extension().is_some_and(|x| x == ext))
            .collect();
        v.sort();
        Ok(v)
    };
    for audio in list("songs", "wav")? {
        let name = file_name(&audio);
        let cell = if name.starts_with("rubato_") {
            "corpus/rubato"
        } else {
            "corpus/built"
        };
        let truth = Truth::CorpusJson(audio.with_extension("truth.json"));
        out.push(Track {
            dataset: "corpus".into(),
            cell: cell.into(),
            drums: drum_tag(cell, &[]),
            audio,
            truth,
            split: "test",
        });
    }
    for audio in list("real", "")? {
        out.push(Track {
            dataset: "corpus".into(),
            cell: "corpus/real".into(),
            drums: Drums::Unknown,
            audio,
            truth: Truth::None,
            split: "test",
        });
    }
    Ok(out)
}

/// The split rule: per cell, a cell of fewer than 4 tracks goes wholly to test; else the tracks
/// are sorted by the FNV-1a 64 hash of the audio file name (then by name) and alternate dev,
/// test, dev, ... so that the halves are as equal as they can be and do not depend on the order of
/// the manifest.
fn assign_splits(tracks: &mut [Track]) {
    let mut cells: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, t) in tracks.iter().enumerate() {
        cells.entry(t.cell.clone()).or_default().push(i);
    }
    for (_, mut idx) in cells {
        if idx.len() < 4 {
            idx.iter().for_each(|&i| tracks[i].split = "test");
            continue;
        }
        idx.sort_by_key(|&i| {
            let name = file_name(&tracks[i].audio);
            (metrics::fnv1a(name.as_bytes()), name)
        });
        for (rank, &i) in idx.iter().enumerate() {
            tracks[i].split = if rank % 2 == 0 { "dev" } else { "test" };
        }
    }
}

fn write_split(path: &Path, tracks: &[Track]) -> Result<()> {
    let mut counts: BTreeMap<&str, [u32; 2]> = BTreeMap::new();
    let mut assignments = BTreeMap::new();
    for t in tracks {
        let c = counts.entry(&t.cell).or_default();
        c[usize::from(t.split == "test")] += 1;
        assignments.insert(t.audio.display().to_string(), t.split);
    }
    let counts: BTreeMap<&str, Value> = counts
        .into_iter()
        .map(|(k, [d, t])| (k, json!({"dev": d, "test": t})))
        .collect();
    let doc = json!({
        "rule": "per cell: under 4 tracks all test; else sort by (FNV-1a 64 of the audio file name, \
                 file name) and alternate dev, test, dev, ... (see assign_splits in \
                 chart-analyzer/examples/eval.rs; regenerate with eval --make-split)",
        "counts": counts,
        "assignments": assignments,
    });
    fs::write(path, serde_json::to_vec_pretty(&doc)?)?;
    Ok(())
}

// ---- the clocks -----------------------------------------------------------------------------

/// The CPU time (user and system) this thread has used, in seconds.
fn thread_cpu_seconds() -> f64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `ts` is a valid timespec for the call to fill.
    let ok = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    if ok == 0 {
        ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9
    } else {
        f64::NAN
    }
}

/// The peak resident set size of the whole process, in MiB.
fn peak_rss_mib() -> f64 {
    // SAFETY: an all-zero `rusage` is a valid value, and the call fills it.
    let mut ru: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: `ru` is valid for the call to fill.
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut ru) };
    // Bytes on macOS, KiB elsewhere.
    let unit = if cfg!(target_os = "macos") {
        1.0
    } else {
        1024.0
    };
    ru.ru_maxrss as f64 * unit / (1024.0 * 1024.0)
}

// ---- truth ----------------------------------------------------------------------------------

struct BeatTruth {
    beats: Vec<f64>,
    downbeats: Vec<f64>,
}

fn read_beats_file(path: &Path) -> Result<BeatTruth> {
    let (mut beats, mut downbeats) = (vec![], vec![]);
    for line in fs::read_to_string(path)?.lines() {
        let mut it = line.split_whitespace();
        let Some(t) = it.next() else { continue };
        let t: f64 = t
            .parse()
            .with_context(|| format!("{}: {line}", path.display()))?;
        beats.push(t);
        if it.next().and_then(|n| n.parse::<f64>().ok()) == Some(1.0) {
            downbeats.push(t);
        }
    }
    Ok(BeatTruth { beats, downbeats })
}

fn read_corpus_truth(path: &Path) -> Result<BeatTruth> {
    let v: Value = serde_json::from_slice(&fs::read(path)?)?;
    let (mut beats, mut downbeats) = (vec![], vec![]);
    for b in v
        .get("beats")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let t = b
            .get("t")
            .and_then(Value::as_f64)
            .context("a beat has no t")?;
        beats.push(t);
        if b.get("pos").and_then(Value::as_i64) == Some(0) {
            downbeats.push(t);
        }
    }
    Ok(BeatTruth { beats, downbeats })
}

/// The note onsets of an SMD csv (the `Start` column), with those closer than 30 ms merged: a
/// chord is one onset.
fn read_onsets_csv(path: &Path) -> Result<Vec<f64>> {
    let starts: Vec<f64> = fs::read_to_string(path)?
        .lines()
        .skip(1)
        .filter_map(|l| l.split(';').next()?.trim().parse().ok())
        .collect();
    Ok(metrics::merge_close(&starts, 0.03))
}

// ---- one track ------------------------------------------------------------------------------

fn times(events: &[[f64; 2]]) -> Vec<f64> {
    events.iter().map(|e| e[0]).collect()
}

fn opt(v: Option<f64>) -> Value {
    v.filter(|x| x.is_finite())
        .map_or(Value::Null, |x| json!(x))
}

fn score(t: &Track, chart: &Chart, row: &mut serde_json::Map<String, Value>) -> Result<()> {
    let est_beats: Vec<f64> = chart.beats.iter().map(|b| b.t).collect();
    let dur = chart.duration.max(1e-9);
    let rate = |s: &[[f64; 2]]| s.len() as f64 / dur;
    let s = &chart.streams;
    row.insert("duration".into(), json!(chart.duration));
    row.insert("bpm".into(), json!(chart.tempo.bpm));
    row.insert("tempo_conf".into(), json!(chart.tempo.confidence));
    row.insert("meter".into(), json!(chart.meter.beats_per_bar));
    row.insert("meter_conf".into(), json!(chart.meter.confidence));
    row.insert("n_beats".into(), json!(chart.beats.len()));
    row.insert(
        "beats_conf_ge_half".into(),
        json!(chart.beats.iter().filter(|b| b.confidence >= 0.5).count()),
    );
    row.insert("rate_low".into(), json!(rate(&s.low.events)));
    row.insert("rate_mid".into(), json!(rate(&s.mid.events)));
    row.insert("rate_high".into(), json!(rate(&s.high.events)));
    row.insert("rate_harmonic".into(), json!(rate(&s.harmonic.events)));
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
            if truth.beats.len() < 2 {
                return Ok(());
            }
            let mut refs = truth.beats.clone();
            refs.sort_by(f64::total_cmp);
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

fn run_track(fsio: &FsIo, t: &Track, dump: Option<&Path>) -> Value {
    let mut row = serde_json::Map::new();
    row.insert("dataset".into(), json!(t.dataset));
    row.insert("cell".into(), json!(t.cell));
    row.insert("split".into(), json!(t.split));
    row.insert("audio".into(), json!(t.audio.display().to_string()));
    row.insert("drums".into(), json!(t.drums.name()));
    let (cpu0, wall0) = (thread_cpu_seconds(), Instant::now());
    let analysed = catch_unwind(AssertUnwindSafe(|| {
        analyze_file(fsio, &t.audio, &AtomicBool::new(false))
    }));
    let (cpu, wall) = (thread_cpu_seconds() - cpu0, wall0.elapsed().as_secs_f64());
    let result = match analysed {
        Ok(r) => r,
        Err(_) => Err(anyhow!("the analysis panicked")),
    };
    match result.and_then(|chart| {
        // `analysis_seconds`: the user and system CPU of this thread over decoding and analysis.
        row.insert("analysis_seconds".into(), json!(cpu));
        row.insert("wall_seconds".into(), json!(wall));
        score(t, &chart, &mut row)?;
        // The chart without the wall time it took, as bytes: the same analyzer gives the same ones.
        let mut stable = chart.clone();
        stable.analysis_seconds = 0.0;
        let bytes = serde_json::to_vec(&stable)?;
        row.insert(
            "chart_fnv".into(),
            json!(format!("{:016x}", metrics::fnv1a(&bytes))),
        );
        if let Some(dir) = dump {
            let name = hash_of(&t.audio.display().to_string());
            fs::write(dir.join(format!("{name}.json")), &bytes)?;
        }
        if chart.duration > 0.0 {
            row.insert("cpu_per_minute".into(), json!(cpu / chart.duration * 60.0));
        }
        Ok(())
    }) {
        Ok(()) => {}
        Err(e) => {
            row.insert("error".into(), json!(format!("{e:#}")));
        }
    }
    Value::Object(row)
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
    ("analysis_seconds", "analysis_seconds", false),
    ("cpu_per_minute", "cpu_per_minute", false),
];

fn field(row: &Value, k: &str) -> Option<f64> {
    row.get(k).and_then(Value::as_f64)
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
            .filter(|r| !nodrum_only || str_field(r, "drums") == "no")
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
    vec![
        str_field(row, "cell").to_string(),
        format!("*{}", str_field(row, "dataset")),
        "*all".to_string(),
    ]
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

fn markdown(cells: &Value, run: &Value) -> String {
    let mut out = String::from("# eval summary\n\n");
    out.push_str(&format!("run: {run}\n\n"));
    out.push_str(
        "Means over tracks (bootstrap intervals are in `summary.json`). Tempo classes ok/double/\
         half/other/none. Phantom: events per second of the low/mid/high streams on cells tagged \
         without drums. ECE: beats pooled, with the 95 % bootstrap interval over tracks.\n",
    );
    for subset in ["all", "dev", "test"] {
        out.push_str(&format!("\n## subset: {subset}\n\n"));
        out.push_str(
            "| cell | n | fail | Acc1 | Acc2 | classes | beat F | CMLt | AMLt | IG | down F | \
             onset F u/h/m | offset ms | phantom l/m/h | low-conf | ECE | cpu s |\n\
             |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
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
                "| {cell} | {} | {} | {} | {} | {cls} | {} | {} | {} | {} | {} | {}/{}/{} | {} | {}/{}/{} | {} | {ece} | {} |\n",
                s["n"], s["failed"],
                cellv(s, "tempo_acc1"), cellv(s, "tempo_acc2"), cellv(s, "beat_f"),
                cellv(s, "cmlt"), cellv(s, "amlt"), cellv(s, "info_gain"), cellv(s, "down_f"),
                cellv(s, "onset_f_union"), cellv(s, "onset_f_harmonic"), cellv(s, "onset_f_mid"),
                cellv(s, "onset_offset_ms_union"),
                cellv(s, "phantom_low"), cellv(s, "phantom_mid"), cellv(s, "phantom_high"),
                cellv(s, "low_conf_share"), cellv(s, "analysis_seconds"),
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
    datasets: Vec<String>,
    cells: Vec<String>,
    subset: Option<String>,
    workers: usize,
    limit: Option<usize>,
    resume: bool,
    from_jsonl: Option<PathBuf>,
    make_split: Option<PathBuf>,
    dump_charts: Option<PathBuf>,
}

fn parse_args() -> Result<Args> {
    let mut a = Args {
        workers: 1,
        ..Args::default()
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut val = |what: &str| it.next().with_context(|| format!("{k} needs {what}"));
        match k.as_str() {
            "--out" => a.out = Some(val("a directory")?.into()),
            "--manifest" => a.manifest = Some(val("a file")?.into()),
            "--corpus" => a.corpus = Some(val("a directory")?.into()),
            "--dataset" => a.datasets.push(val("a name")?),
            "--cell" => a.cells.push(val("a cell")?),
            "--subset" => a.subset = Some(val("dev, test or all")?),
            "--workers" => a.workers = val("a number")?.parse()?,
            "--limit" => a.limit = Some(val("a number")?.parse()?),
            "--resume" => a.resume = true,
            "--from-jsonl" => a.from_jsonl = Some(val("a file")?.into()),
            "--dump-charts" => a.dump_charts = Some(val("a directory")?.into()),
            "--make-split" => a.make_split = Some(val("a file")?.into()),
            other => bail!("unknown argument {other}; see the top of eval.rs"),
        }
    }
    Ok(a)
}

// ---- compare --------------------------------------------------------------------------------

/// The metrics `compare` reports, as `(key, field, only on cells tagged without drums)`.
const COMPARE_METRICS: &[(&str, &str, bool)] = &[
    ("beat_f", "beat_f", false),
    ("cmlt", "cmlt", false),
    ("amlt", "amlt", false),
    ("info_gain", "info_gain", false),
    ("tempo_acc1", "tempo_acc1", false),
    ("tempo_acc2", "tempo_acc2", false),
    ("down_f", "down_f", false),
    ("onset_f_union", "onset_f_union", false),
    ("phantom_low", "rate_low", true),
    ("phantom_mid", "rate_mid", true),
    ("phantom_high", "rate_high", true),
    ("low_conf_share", "low_conf_share", false),
    ("cpu_per_minute", "cpu_per_minute", false),
];

/// The reliability bins of a track in the base run and in the new one.
type BinPair = ([Bin; ECE_BINS], [Bin; ECE_BINS]);

/// A track got worse in beat F by more than this.
const WORSE_BEAT_F: f64 = 0.05;

fn signed(x: f64) -> String {
    // A difference that rounds to zero is written +0.000, whatever its sign.
    if x.abs() < 0.0005 {
        "+0.000".into()
    } else {
        format!("{x:+.3}")
    }
}

/// `+0.012 [-0.003, +0.027]`, starred when the interval leaves 0.
fn delta_cell(diffs: &[f64], key: &str) -> String {
    let Some(mean) = metrics::mean(diffs) else {
        return "–".into();
    };
    if diffs.len() < 4 {
        return format!("{} (n<4)", signed(mean));
    }
    let ci = metrics::mean_ci(diffs, BOOTSTRAP_REPS, metrics::fnv1a(key.as_bytes()));
    cell_with_ci(mean, ci)
}

fn cell_with_ci(mean: f64, ci: Option<(f64, f64)>) -> String {
    match ci {
        Some((lo, hi)) => {
            let star = if lo > 0.0005 || hi < -0.0005 { "*" } else { "" };
            format!("{} [{}, {}]{star}", signed(mean), signed(lo), signed(hi))
        }
        None => signed(mean),
    }
}

fn chart_beats(dir: &Path, audio: &str) -> Option<Vec<f64>> {
    let bytes = fs::read(dir.join(format!("{}.json", hash_of(audio)))).ok()?;
    let chart: Chart = serde_json::from_slice(&bytes).ok()?;
    Some(chart.beats.iter().map(|b| b.t).collect())
}

/// Paired comparison of two `tracks.jsonl` files (the same tracks, matched by audio path; tracks
/// that failed in either are left out): per cell the count of charts whose bytes differ, the beat
/// agreement of the new beats against the baseline's on drum-tagged cells (from the chart folders
/// of `--dump-charts`), the tracks that lost more than 0.05 beat F, the tempo-class transitions,
/// and for each metric the mean paired difference (new minus base) with its paired bootstrap 95 %
/// interval over tracks (`*`: the interval does not contain 0). ECE is the pooled difference.
fn compare(base: &Path, new: &Path, charts: (Option<&Path>, Option<&Path>)) -> Result<String> {
    let (rows_b, rows_n) = (read_rows(base)?, read_rows(new)?);
    let by_audio: BTreeMap<&str, &Value> =
        rows_n.iter().map(|r| (str_field(r, "audio"), r)).collect();
    let mut pairs: Vec<(&Value, &Value)> = vec![];
    for b in &rows_b {
        if let Some(n) = by_audio.get(str_field(b, "audio"))
            && b.get("error").is_none()
            && n.get("error").is_none()
        {
            pairs.push((b, n));
        }
    }
    let mut groups: BTreeMap<String, Vec<(&Value, &Value)>> = BTreeMap::new();
    for &(b, n) in &pairs {
        for k in group_keys(b) {
            groups.entry(k).or_default().push((b, n));
        }
    }
    let mut out = format!(
        "base `{}` ({} rows), new `{}` ({} rows), {} paired tracks.\n\n",
        base.display(),
        rows_b.len(),
        new.display(),
        rows_n.len(),
        pairs.len()
    );
    out.push_str(
        "Differences are new minus base; `[lo, hi]` is the paired bootstrap 95 % interval over \
         tracks and `*` marks one that leaves 0. ECE is the pooled difference. Beat agreement is \
         the beat F of the new beats against the baseline beats, on drum-tagged tracks.\n\n",
    );
    out.push_str(
        "| cell | paired | chart bytes differ | beat agreement (drum tracks) | beat F worse > 0.05 | tempo-class changes |\n|---|---|---|---|---|---|\n",
    );
    for (key, ps) in &groups {
        let have: Vec<(&str, &str)> = ps
            .iter()
            .filter_map(|(b, n)| {
                Some((b.get("chart_fnv")?.as_str()?, n.get("chart_fnv")?.as_str()?))
            })
            .collect();
        let differ = if have.is_empty() {
            "–".to_string()
        } else {
            format!(
                "{} of {}",
                have.iter().filter(|(a, b)| a != b).count(),
                have.len()
            )
        };
        let agreement = match charts {
            (Some(cb), Some(cn)) => {
                let fs: Vec<f64> = ps
                    .iter()
                    .filter(|(b, _)| str_field(b, "drums") == "yes")
                    .filter_map(|(b, _)| {
                        let audio = str_field(b, "audio");
                        let (a, n) = (chart_beats(cb, audio)?, chart_beats(cn, audio)?);
                        Some(if a.is_empty() && n.is_empty() {
                            1.0
                        } else {
                            metrics::beat_f(&a, &n)
                        })
                    })
                    .collect();
                match metrics::mean(&fs) {
                    Some(m) => format!(
                        "{m:.3} (min {:.3}, n {})",
                        fs.iter().copied().fold(1.0, f64::min),
                        fs.len()
                    ),
                    None => "–".into(),
                }
            }
            _ => "–".into(),
        };
        let worse = ps
            .iter()
            .filter(|(b, n)| matches!((field(b, "beat_f"), field(n, "beat_f")), (Some(x), Some(y)) if y < x - WORSE_BEAT_F))
            .count();
        let mut moves: BTreeMap<String, usize> = BTreeMap::new();
        for (b, n) in ps {
            let (x, y) = (str_field(b, "tempo_class"), str_field(n, "tempo_class"));
            if x != y {
                *moves
                    .entry(format!(
                        "{}→{}",
                        if x.is_empty() { "-" } else { x },
                        if y.is_empty() { "-" } else { y }
                    ))
                    .or_default() += 1;
            }
        }
        let mut moves: Vec<(String, usize)> = moves.into_iter().collect();
        moves.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let moves = if moves.is_empty() {
            "none".to_string()
        } else {
            moves
                .iter()
                .map(|(k, n)| format!("{k} ×{n}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        out.push_str(&format!(
            "| {key} | {} | {differ} | {agreement} | {worse} | {moves} |\n",
            ps.len()
        ));
    }
    out.push_str("\n| cell |");
    for (m, _, _) in COMPARE_METRICS {
        out.push_str(&format!(" Δ {m} |"));
    }
    out.push_str(" Δ ECE |\n|---|");
    out.push_str(&"---|".repeat(COMPARE_METRICS.len() + 1));
    out.push('\n');
    for (key, ps) in &groups {
        out.push_str(&format!("| {key} |"));
        for &(name, f, nodrum_only) in COMPARE_METRICS {
            let diffs: Vec<f64> = ps
                .iter()
                .filter(|(b, _)| !nodrum_only || str_field(b, "drums") == "no")
                .filter_map(|(b, n)| Some(field(n, f)? - field(b, f)?))
                .collect();
            out.push_str(&format!(
                " {} |",
                delta_cell(&diffs, &format!("compare/{key}/{name}"))
            ));
        }
        let bins: Vec<BinPair> = ps
            .iter()
            .filter_map(|(b, n)| Some((row_bins(b)?, row_bins(n)?)))
            .collect();
        let stat = |s: &[&([Bin; ECE_BINS], [Bin; ECE_BINS])]| {
            let ece_of = |pick: fn(&BinPair) -> &[Bin; ECE_BINS]| {
                let v: Vec<&[Bin; ECE_BINS]> = s.iter().map(|p| pick(p)).collect();
                metrics::ece(&sum_bins(&v))
            };
            Some(ece_of(|p| &p.1)? - ece_of(|p| &p.0)?)
        };
        let all: Vec<&_> = bins.iter().collect();
        let cell = match stat(&all) {
            Some(d) if bins.len() >= 4 => {
                let ci = metrics::bootstrap_ci(
                    &bins,
                    BOOTSTRAP_REPS,
                    metrics::fnv1a(format!("compare/{key}/ece").as_bytes()),
                    |s| stat(s),
                );
                cell_with_ci(d, ci)
            }
            Some(d) => format!("{} (n<4)", signed(d)),
            None => "–".into(),
        };
        out.push_str(&format!(" {cell} |\n"));
    }
    Ok(out)
}

fn main() -> Result<()> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.first().map(String::as_str) == Some("compare") {
        let flag = |n: &str| {
            argv.iter()
                .position(|a| a == n)
                .and_then(|i| argv.get(i + 1))
                .map(PathBuf::from)
        };
        let mut files = vec![];
        let mut skip = false;
        for a in &argv[1..] {
            if skip {
                skip = false;
            } else if a.starts_with("--") {
                skip = true;
            } else {
                files.push(PathBuf::from(a));
            }
        }
        let [base, new] = files.as_slice() else {
            bail!("usage: eval compare BASE NEW [--base-charts DIR --new-charts DIR] [--out FILE]");
        };
        let (cb, cn) = (flag("--base-charts"), flag("--new-charts"));
        let text = compare(base, new, (cb.as_deref(), cn.as_deref()))?;
        if let Some(o) = flag("--out") {
            fs::write(o, &text)?;
        }
        print!("{text}");
        return Ok(());
    }
    let a = parse_args()?;
    let t_start = Instant::now();
    if let Some(jsonl) = &a.from_jsonl {
        let out = a.out.clone().context("--out is needed")?;
        fs::create_dir_all(&out)?;
        let rows = read_rows(jsonl)?;
        write_summary(&out, &rows, json!({"from": jsonl.display().to_string()}))?;
        return Ok(());
    }
    // The split is over every track of the manifest and the corpus, before any filter.
    let manifest = a
        .manifest
        .clone()
        .unwrap_or_else(|| DEFAULT_MANIFEST.into());
    let mut tracks = load_manifest(&manifest)?;
    if let Some(c) = &a.corpus {
        tracks.extend(load_corpus(c)?);
    }
    assign_splits(&mut tracks);
    if let Some(path) = &a.make_split {
        write_split(path, &tracks)?;
        println!(
            "split written to {}: {} tracks",
            path.display(),
            tracks.len()
        );
        return Ok(());
    }
    let out = a.out.clone().context("--out is needed")?;
    fs::create_dir_all(&out)?;
    if let Some(d) = &a.dump_charts {
        fs::create_dir_all(d)?;
    }
    tracks.retain(|t| {
        (a.datasets.is_empty() || a.datasets.contains(&t.dataset))
            && (a.cells.is_empty() || a.cells.contains(&t.cell))
            && a.subset
                .as_deref()
                .is_none_or(|s| s == "all" || s == t.split)
    });
    if let Some(n) = a.limit {
        tracks.truncate(n);
    }
    let jsonl_path = out.join("tracks.jsonl");
    let mut rows = vec![];
    if a.resume && jsonl_path.exists() {
        rows = read_rows(&jsonl_path)?;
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
            let (tracks, next, dump) = (&tracks, &next, a.dump_charts.as_deref());
            scope.spawn(move || {
                let fsio = FsIo::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(t) = tracks.get(i) else { break };
                    if tx.send(run_track(&fsio, t, dump)).is_err() {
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
        "wall_seconds": t_start.elapsed().as_secs_f64(),
        "peak_rss_mib": peak_rss_mib(),
        "analysis_cpu_seconds": rows.iter().filter_map(|r| field(r, "analysis_seconds")).sum::<f64>(),
    });
    write_summary(&out, &rows, run)?;
    eprintln!("done: {} rows in {}", rows.len(), out.display());
    Ok(())
}
