//! The live harness (design §5.4, Phase 5a): dev tracks through the player's own live path
//! ([`visualizer::LiveReplay`]) at both sample rates, three frame rates and a backlog and an
//! empty-frame pattern, and what that path gave, frame by frame, as digests.
//!
//! ```text
//! live_eval run     --split dev --split-file F --manifest M --tracks LIST [--count N] [--events] --out rows.json
//! live_eval compare BASE.json NEW.json
//! live_eval series-diff BASE_DIR NEW_DIR [--md REPORT.md]
//! ```
//!
//! For each track and setting `run` records the SHA-256 of
//! - `raw`: the tracker's own rhythm that production reads (`kick`, `snare`, `hat`, `energy`, as
//!   bits) after every frame. Up to Phase 5c it also held `bpm`, `beat` and `confidence`; the tracker
//!   no longer computes them (`P5-PARAMS.md#o6`), so they are not in the digest;
//! - `masked`: the rhythm the scene is given (`trusted_rhythm`, here with no chart);
//! - `music`: the `hits` and `notes` counts, their envelopes and the energy of every frame;
//!
//! and the totals of hits and notes. With `--events` each row also has `events` (the totals of
//! `impacts` and `cues`, and `decisions`, the SHA-256 of the five event counts of every frame, so of
//! the frame of every hit, note, impact, cue and beat) and `shape` (the SHA-256 of the envelopes and
//! levels of every frame: `level`, `intensity`, `drive`, the three smoothed bands, `flow`, `note`,
//! `hit`, `impact`, `cue`): the replay of an invariance check, where the decisions must stay and
//! the shape may move. Without it the rows are those of Phase 5a. It also checks, frame by frame, that `raw` is what a
//! `BeatTracker` fed the same frames gives (the equivalence of design §5.4: the harness adds
//! nothing to the tracker); a difference is an error of the run.
//!
//! With `--fields` each row also has `fields`: one SHA-256 per field, so a change can be traced to
//! the field that moved. The tracker's own `energy` is listed apart from `kick`, `snare` and
//! `hat`, and the downstream music fields (`hits`, `notes`, `impacts`, `cues`, `beats` and the
//! envelopes and levels) have one digest each, apart from the tracker's. `compare` then names the
//! fields that differ in a row. A row without `--fields` is the one of Phase 5a.
//!
//! With `--series DIR` `run` also writes every field of every frame (the 21 of [`SERIES`], as little-endian
//! `f64`, one file per row and an `index.json`), and `series-diff` reads two such directories and says, field
//! by field and row by row, how many frames differ and by how much (largest and mean absolute
//! difference, and the totals of the counted events). It exits 1 when a pre-registered limit of
//! [`Limits`] is broken: the decision to keep or revert a change that is meant to move one field.
//!
//! `compare` fails (exit 1) when any row differs from the other file's or one has a row the
//! other has not: the zero-diff check for a change that must not move the live path.

#[path = "../../chart-analyzer/examples/support/guard.rs"]
#[allow(dead_code)]
mod guard;
#[path = "support/replay.rs"]
#[allow(dead_code)]
mod replay;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use visualizer::{BeatTracker, LiveReplay, Rhythm};

use replay::{Setting, decode_track, frames, resample, settings};

/// Every field of a rhythm, as bits: the masked rhythm the scene is given has all seven.
fn rhythm_bits(r: &Rhythm) -> [u64; 7] {
    [
        r.bpm.to_bits(),
        r.beat.to_bits(),
        r.confidence.to_bits(),
        r.kick.to_bits(),
        r.snare.to_bits(),
        r.hat.to_bits(),
        r.energy.to_bits(),
    ]
}

/// The fields of the tracker's own rhythm that production reads (`kick`, `snare`, `hat`, `energy`):
/// `bpm`, `beat` and `confidence` are replaced by `trusted_rhythm` and are not part of the tracker.
fn tracker_bits(r: &Rhythm) -> [u64; 4] {
    [
        r.kick.to_bits(),
        r.snare.to_bits(),
        r.hat.to_bits(),
        r.energy.to_bits(),
    ]
}

fn hex(h: Sha256) -> String {
    format!("{:x}", h.finalize())
}

/// The names of the fields of a row's `fields` digest, in order: the tracker's own four, then
/// the music fields downstream of them.
const FIELDS: [&str; 20] = [
    "energy",
    "kick",
    "snare",
    "hat",
    "music_energy",
    "hits",
    "notes",
    "impacts",
    "cues",
    "beats",
    "level",
    "intensity",
    "drive",
    "band_low",
    "band_mid",
    "band_high",
    "flow",
    "note",
    "hit",
    "impact",
];

/// The fields of a `--series` frame, in order: [`FIELDS`] and the cue envelope.
const SERIES: [&str; 21] = [
    "energy",
    "kick",
    "snare",
    "hat",
    "music_energy",
    "hits",
    "notes",
    "impacts",
    "cues",
    "beats",
    "level",
    "intensity",
    "drive",
    "band_low",
    "band_mid",
    "band_high",
    "flow",
    "note",
    "hit",
    "impact",
    "cue",
];

/// The values of a frame in the order of [`SERIES`].
fn frame_values(f: &visualizer::LiveFrame) -> [f64; 21] {
    let (raw, m) = (&f.raw, &f.music);
    [
        raw.energy,
        raw.kick,
        raw.snare,
        raw.hat,
        f64::from(m.energy),
        f64::from(m.hits),
        f64::from(m.notes),
        f64::from(m.impacts),
        f64::from(m.cues),
        f64::from(m.beats),
        f64::from(m.level),
        f64::from(m.intensity),
        f64::from(m.drive),
        f64::from(m.band_low),
        f64::from(m.band_mid),
        f64::from(m.band_high),
        f64::from(m.flow),
        f64::from(m.note),
        f64::from(m.hit),
        f64::from(m.impact),
        f64::from(m.cue),
    ]
}

/// One digest per field of [`FIELDS`] (and `cue`, the last of the envelopes), fed frame by frame.
struct FieldDigests(Vec<(&'static str, Sha256)>);

impl FieldDigests {
    fn new() -> Self {
        let mut all: Vec<(&'static str, Sha256)> =
            FIELDS.iter().map(|n| (*n, Sha256::new())).collect();
        all.push(("cue", Sha256::new()));
        FieldDigests(all)
    }

    fn feed(&mut self, f: &visualizer::LiveFrame) {
        let (raw, m) = (&f.raw, &f.music);
        let counts = [m.hits, m.notes, m.impacts, m.cues, m.beats];
        let envelopes = [
            m.level,
            m.intensity,
            m.drive,
            m.band_low,
            m.band_mid,
            m.band_high,
            m.flow,
            m.note,
            m.hit,
            m.impact,
            m.cue,
        ];
        let mut bytes: Vec<Vec<u8>> = vec![
            raw.energy.to_bits().to_le_bytes().to_vec(),
            raw.kick.to_bits().to_le_bytes().to_vec(),
            raw.snare.to_bits().to_le_bytes().to_vec(),
            raw.hat.to_bits().to_le_bytes().to_vec(),
            m.energy.to_bits().to_le_bytes().to_vec(),
        ];
        bytes.extend(counts.iter().map(|c| c.to_le_bytes().to_vec()));
        bytes.extend(envelopes.iter().map(|v| v.to_bits().to_le_bytes().to_vec()));
        assert_eq!(bytes.len(), self.0.len());
        for ((_, h), b) in self.0.iter_mut().zip(bytes) {
            h.update(b);
        }
    }

    fn finish(self) -> Value {
        Value::Object(
            self.0
                .into_iter()
                .map(|(n, h)| (n.to_string(), json!(hex(h))))
                .collect(),
        )
    }
}

/// The row of one track at one setting, without the per-field digests (the tests' shorthand).
#[cfg(test)]
fn replay_track(x: &[f32], setting: Setting, events: bool) -> Result<Value> {
    replay_track_with(x, setting, events, false, None)
}

fn replay_track_with(
    x: &[f32],
    setting: Setting,
    events: bool,
    fields: bool,
    mut series: Option<&mut Vec<f64>>,
) -> Result<Value> {
    let mut by_field = fields.then(FieldDigests::new);
    let mut live = LiveReplay::new(setting.rate, 1);
    let mut tracker = BeatTracker::new(setting.rate);
    let (mut raw, mut masked, mut music) = (Sha256::new(), Sha256::new(), Sha256::new());
    let (mut hits, mut notes, mut n) = (0u64, 0u64, 0usize);
    let (mut decisions, mut shape) = (Sha256::new(), Sha256::new());
    let (mut impacts, mut cues) = (0u64, 0u64);
    let dt = 1.0 / f64::from(setting.fps);
    for (i, r) in frames(x.len(), setting).into_iter().enumerate() {
        tracker.push(&x[r.clone()], 1);
        let f = live.frame(&x[r], dt, None, (i as f64 * dt, true));
        if tracker_bits(&f.raw) != tracker_bits(&tracker.rhythm()) {
            bail!("frame {i}: the replay's raw rhythm is not the tracker's own");
        }
        for b in tracker_bits(&f.raw) {
            raw.update(b.to_le_bytes());
        }
        for b in rhythm_bits(&f.rhythm) {
            masked.update(b.to_le_bytes());
        }
        let m = &f.music;
        if let Some(d) = by_field.as_mut() {
            d.feed(&f);
        }
        if let Some(s) = series.as_mut() {
            s.extend(frame_values(&f));
        }
        music.update(m.hits.to_le_bytes());
        music.update(m.notes.to_le_bytes());
        music.update(m.energy.to_bits().to_le_bytes());
        if events {
            for c in [m.hits, m.notes, m.impacts, m.cues, m.beats] {
                decisions.update(c.to_le_bytes());
            }
            for v in [
                m.level,
                m.intensity,
                m.drive,
                m.band_low,
                m.band_mid,
                m.band_high,
                m.flow,
                m.note,
                m.hit,
                m.impact,
                m.cue,
            ] {
                shape.update(v.to_bits().to_le_bytes());
            }
            impacts += u64::from(m.impacts);
            cues += u64::from(m.cues);
        }
        hits += u64::from(m.hits);
        notes += u64::from(m.notes);
        n += 1;
    }
    let mut row = json!({
        "frames": n,
        "raw": hex(raw),
        "masked": hex(masked),
        "music": hex(music),
        "hits": hits,
        "notes": notes,
    });
    if events {
        row["events"] = json!({"impacts": impacts, "cues": cues, "decisions": hex(decisions)});
        row["shape"] = json!(hex(shape));
    }
    if let Some(d) = by_field {
        row["fields"] = d.finish();
    }
    Ok(row)
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn run(args: &[String]) -> Result<()> {
    let pinned = guard::open(
        flag(args, "--split"),
        flag(args, "--split-file").map(Path::new),
        flag(args, "--manifest").map(Path::new),
    )?;
    let list = fs::read_to_string(flag(args, "--tracks").context("--tracks LIST")?)?;
    let count: usize = flag(args, "--count").map_or(Ok(usize::MAX), str::parse)?;
    let out = flag(args, "--out").context("--out FILE")?;
    let events = args.iter().any(|a| a == "--events");
    let series_dir = flag(args, "--series").map(PathBuf::from);
    // The series are of the same fields as the digests, so `--series` asks for both.
    let fields = args.iter().any(|a| a == "--fields") || series_dir.is_some();
    let paths: Vec<&str> = list
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .take(count)
        .collect();
    pinned.check_rows(paths.iter().copied(), false)?;
    let mut rows = serde_json::Map::new();
    let mut index = serde_json::Map::new();
    if let Some(dir) = &series_dir {
        fs::create_dir_all(dir)?;
    }
    for p in &paths {
        let x = decode_track(&PathBuf::from(p))?;
        for setting in settings() {
            let at_rate = resample(&x, setting.rate);
            let key = format!("{p}|{}", setting.key());
            let mut series = series_dir.as_ref().map(|_| Vec::new());
            let row = replay_track_with(&at_rate, setting, events, fields, series.as_mut())
                .with_context(|| format!("{p} {}", setting.key()))?;
            if let (Some(dir), Some(series)) = (&series_dir, series) {
                let file = format!("{}.f64", &hex(Sha256::new().chain_update(&key))[..16]);
                let bytes: Vec<u8> = series.iter().flat_map(|v| v.to_le_bytes()).collect();
                fs::write(dir.join(&file), bytes)?;
                index.insert(
                    key.clone(),
                    json!({"file": file, "frames": series.len() / SERIES.len()}),
                );
            }
            rows.insert(key, row);
        }
        eprintln!("done {p}");
    }
    let doc = json!({"identity": pinned.identity(), "rows": rows});
    fs::write(out, serde_json::to_string_pretty(&doc)? + "\n")?;
    if let Some(dir) = &series_dir {
        let doc = json!({"identity": pinned.identity(), "fields": SERIES, "rows": index});
        fs::write(
            dir.join("index.json"),
            serde_json::to_string_pretty(&doc)? + "\n",
        )?;
    }
    Ok(())
}

/// The rows of a result file. `compare` reads only files of the pinned split and manifest: the
/// identity in the head is required.
fn rows_of(path: &str) -> Result<BTreeMap<String, Value>> {
    let doc: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    guard::check_identity(doc.get("identity"), true).with_context(|| path.to_string())?;
    Ok(doc["rows"]
        .as_object()
        .context("no rows")?
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect())
}

/// ` [fields: a, b]` when both rows have `fields` digests and some differ, else nothing.
fn moved_fields(a: &Value, b: &Value) -> String {
    let (Some(fa), Some(fb)) = (a["fields"].as_object(), b["fields"].as_object()) else {
        return String::new();
    };
    let moved: Vec<&str> = fa
        .iter()
        .filter(|(k, v)| fb.get(*k) != Some(*v))
        .map(|(k, _)| k.as_str())
        .collect();
    if moved.is_empty() {
        String::new()
    } else {
        format!(" [fields: {}]", moved.join(", "))
    }
}

/// The keys whose rows differ or that only one side has.
fn differences(a: &BTreeMap<String, Value>, b: &BTreeMap<String, Value>) -> Vec<String> {
    let mut out = vec![];
    for (k, v) in a {
        match b.get(k) {
            None => out.push(format!("only in BASE: {k}")),
            Some(w) if w != v => out.push(format!("differs: {k}{}", moved_fields(v, w))),
            _ => {}
        }
    }
    out.extend(
        b.keys()
            .filter(|k| !a.contains_key(*k))
            .map(|k| format!("only in NEW: {k}")),
    );
    out
}

fn compare(args: &[String]) -> Result<bool> {
    let [base, new] = args else {
        bail!("live_eval compare BASE.json NEW.json");
    };
    let (a, b) = (rows_of(base)?, rows_of(new)?);
    let diffs = differences(&a, &b);
    for d in diffs.iter().take(40) {
        println!("DIFF {d}");
    }
    println!(
        "{} rows, {} differ\nRESULT: {}",
        a.len(),
        diffs.len(),
        if diffs.is_empty() && !a.is_empty() {
            "PASS"
        } else {
            "FAIL"
        }
    );
    Ok(diffs.is_empty() && !a.is_empty())
}

/// The limits of a change that is meant to move one field (`series-diff`), fixed before the first
/// run of A2b-2 (the exact coefficient of the short energy window): what may move, and by how much.
struct Limits;

impl Limits {
    /// Fields that must not differ in a single frame of any row.
    const SAME: [&str; 3] = ["kick", "snare", "hat"];
    /// The fields the change moves: `energy` of the tracker and as the scene has it.
    const ENERGY: [&str; 2] = ["energy", "music_energy"];
    /// Largest absolute difference of an energy in any frame of a row, and its mean over the frames.
    const ENERGY_MAX: f64 = 0.05;
    const ENERGY_MEAN: f64 = 0.005;
    /// Largest absolute difference of any envelope or level downstream (0 to 1 scales).
    const ENVELOPE_MAX: f64 = 0.05;
    /// A counted event (`hits`, `notes`, `impacts`, `cues`, `beats`) may differ in total by this
    /// share of the base's total of the row, and by at least `COUNT_FLOOR`.
    const COUNT_SHARE: f64 = 0.01;
    const COUNT_FLOOR: f64 = 2.0;
}

const COUNTS: [&str; 5] = ["hits", "notes", "impacts", "cues", "beats"];

/// What one field did between two series of a row.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Moved {
    frames: usize,
    differ: usize,
    max_abs: f64,
    sum_abs: f64,
    total_base: f64,
    total_new: f64,
}

/// The rows of a series directory: key, file and frame count, and the fields' names in order.
fn series_rows(dir: &Path) -> Result<BTreeMap<String, (PathBuf, usize)>> {
    let doc: Value = serde_json::from_str(&fs::read_to_string(dir.join("index.json"))?)?;
    guard::check_identity(doc.get("identity"), true)
        .with_context(|| format!("{}", dir.display()))?;
    if doc["fields"] != json!(SERIES) {
        bail!("{}: not the fields of this tool", dir.display());
    }
    Ok(doc["rows"]
        .as_object()
        .context("no rows")?
        .iter()
        .map(|(k, v)| {
            let file = dir.join(v["file"].as_str().unwrap_or(""));
            (
                k.clone(),
                (file, v["frames"].as_u64().unwrap_or(0) as usize),
            )
        })
        .collect())
}

fn read_series(path: &Path) -> Result<Vec<f64>> {
    let bytes = fs::read(path)?;
    let (whole, rest) = bytes.as_chunks::<8>();
    if !rest.is_empty() {
        bail!("{}: not whole f64 values", path.display());
    }
    Ok(whole.iter().map(|b| f64::from_le_bytes(*b)).collect())
}

/// How each field of [`SERIES`] differs between two series of the same frames.
fn moved(base: &[f64], new: &[f64]) -> Result<Vec<Moved>> {
    let n = SERIES.len();
    if base.len() != new.len() || !base.len().is_multiple_of(n) {
        bail!("the series have {} and {} values", base.len(), new.len());
    }
    let mut out = vec![Moved::default(); n];
    for (a, b) in base.chunks_exact(n).zip(new.chunks_exact(n)) {
        for (i, m) in out.iter_mut().enumerate() {
            let d = (a[i] - b[i]).abs();
            m.frames += 1;
            m.differ += usize::from(a[i].to_bits() != b[i].to_bits());
            m.max_abs = m.max_abs.max(d);
            m.sum_abs += d;
            m.total_base += a[i];
            m.total_new += b[i];
        }
    }
    Ok(out)
}

/// The first limit of [`Limits`] that a row's `moved` breaks, if any.
fn broken(moved: &[Moved]) -> Option<String> {
    for (name, m) in SERIES.iter().zip(moved) {
        let mean = if m.frames == 0 {
            0.0
        } else {
            m.sum_abs / m.frames as f64
        };
        let why = if Limits::SAME.contains(name) {
            (m.differ > 0).then(|| format!("{} frames differ", m.differ))
        } else if Limits::ENERGY.contains(name) {
            (m.max_abs > Limits::ENERGY_MAX || mean > Limits::ENERGY_MEAN)
                .then(|| format!("max {:.5} mean {:.6}", m.max_abs, mean))
        } else if COUNTS.contains(name) {
            let allowed = (m.total_base * Limits::COUNT_SHARE).max(Limits::COUNT_FLOOR);
            ((m.total_new - m.total_base).abs() > allowed)
                .then(|| format!("total {} against {}", m.total_new, m.total_base))
        } else {
            (m.max_abs > Limits::ENVELOPE_MAX).then(|| format!("max {:.5}", m.max_abs))
        };
        if let Some(why) = why {
            return Some(format!("{name}: {why}"));
        }
    }
    None
}

/// `series-diff BASE_DIR NEW_DIR [--md FILE]`: a table of what moved, per field over all rows
/// and the rows that break a limit. True when no row does and the two have the same rows.
fn series_diff(args: &[String]) -> Result<bool> {
    let (Some(base), Some(new)) = (args.first(), args.get(1)) else {
        bail!("live_eval series-diff BASE_DIR NEW_DIR [--md FILE]");
    };
    let (a, b) = (series_rows(Path::new(base))?, series_rows(Path::new(new))?);
    let mut total = vec![Moved::default(); SERIES.len()];
    let mut rows_moved = vec![0usize; SERIES.len()];
    let mut breaks = vec![];
    let mut missing = vec![];
    for (key, (file_a, frames_a)) in &a {
        let Some((file_b, frames_b)) = b.get(key) else {
            missing.push(format!("only in BASE: {key}"));
            continue;
        };
        if frames_a != frames_b {
            breaks.push(format!("{key}: {frames_a} frames against {frames_b}"));
            continue;
        }
        let row =
            moved(&read_series(file_a)?, &read_series(file_b)?).with_context(|| key.clone())?;
        for (i, m) in row.iter().enumerate() {
            let t = &mut total[i];
            t.frames += m.frames;
            t.differ += m.differ;
            t.max_abs = t.max_abs.max(m.max_abs);
            t.sum_abs += m.sum_abs;
            t.total_base += m.total_base;
            t.total_new += m.total_new;
            rows_moved[i] += usize::from(m.differ > 0);
        }
        if let Some(why) = broken(&row) {
            breaks.push(format!("{key}: {why}"));
        }
    }
    missing.extend(
        b.keys()
            .filter(|k| !a.contains_key(*k))
            .map(|k| format!("only in NEW: {k}")),
    );
    let mut md = format!(
        "# live_eval series-diff\n\nBASE `{base}`, NEW `{new}`: {} rows.\n\n\
         Limits (fixed before the run): `kick`/`snare`/`hat` no frame differs; energy (`energy`, \
         `music_energy`) max {} and mean {} per row; any other envelope max {}; a counted event \
         within {} of the base's total (at least {}).\n\n\
         | field | rows moved | frames differing | of frames | max abs | mean abs | total BASE | total NEW |\n\
         |---|---|---|---|---|---|---|---|\n",
        a.len(),
        Limits::ENERGY_MAX,
        Limits::ENERGY_MEAN,
        Limits::ENVELOPE_MAX,
        Limits::COUNT_SHARE,
        Limits::COUNT_FLOOR,
    );
    for (i, name) in SERIES.iter().enumerate() {
        let t = &total[i];
        let mean = if t.frames == 0 {
            0.0
        } else {
            t.sum_abs / t.frames as f64
        };
        md += &format!(
            "| `{name}` | {}/{} | {} | {} | {:.6} | {:.8} | {} | {} |\n",
            rows_moved[i],
            a.len(),
            t.differ,
            t.frames,
            t.max_abs,
            mean,
            t.total_base,
            t.total_new
        );
    }
    let ok = breaks.is_empty() && missing.is_empty() && !a.is_empty();
    md += &format!("\nRows that break a limit: {}\n", breaks.len());
    for line in breaks.iter().chain(&missing).take(80) {
        md += &format!("- {line}\n");
    }
    md += &format!("\nRESULT: {}\n", if ok { "PASS" } else { "FAIL" });
    print!("{md}");
    if let Some(path) = flag(args, "--md") {
        fs::write(path, &md)?;
    }
    Ok(ok)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("run") => run(&args[1..]),
        Some("compare") => {
            if !compare(&args[1..])? {
                std::process::exit(1);
            }
            Ok(())
        }
        Some("series-diff") => {
            if !series_diff(&args[1..])? {
                std::process::exit(1);
            }
            Ok(())
        }
        _ => bail!("live_eval run|compare|series-diff (see the head of the file)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use replay::Pattern;

    fn clicks(rate: u32, seconds: f64) -> Vec<f32> {
        (0..(seconds * f64::from(rate)) as usize)
            .map(|i| {
                let t = i as f64 / f64::from(rate);
                if t % 0.5 < 0.02 {
                    (t * 6000.0).sin() as f32 * 0.7
                } else {
                    0.0
                }
            })
            .collect()
    }

    #[test]
    fn a_replay_is_the_trackers_own_and_the_same_each_time() {
        for pattern in [Pattern::Steady, Pattern::Backlog, Pattern::Empty] {
            let s = Setting {
                rate: 44_100,
                fps: 60,
                pattern,
            };
            let x = clicks(44_100, 6.0);
            let a = replay_track(&x, s, true).unwrap();
            let b = replay_track(&x, s, true).unwrap();
            assert_eq!(a, b);
            assert!(a["frames"].as_u64().unwrap() > 100);
            // The events digest is there with `--events`, and not without.
            assert!(a["events"]["decisions"].is_string() && a["shape"].is_string());
            assert!(replay_track(&x, s, false).unwrap().get("events").is_none());
        }
        let s = Setting {
            rate: 44_100,
            fps: 60,
            pattern: Pattern::Steady,
        };
        let other = Setting { fps: 30, ..s };
        let x = clicks(44_100, 4.0);
        assert_ne!(
            replay_track(&x, s, false).unwrap()["raw"],
            replay_track(&x, other, false).unwrap()["raw"]
        );
    }

    #[test]
    fn fields_digests_separate_energy_from_the_hits_and_name_what_moved() {
        let s = Setting {
            rate: 44_100,
            fps: 60,
            pattern: Pattern::Steady,
        };
        let x = clicks(44_100, 4.0);
        let plain = replay_track(&x, s, false).unwrap();
        let a = replay_track_with(&x, s, false, true, None).unwrap();
        // `--fields` adds a key and moves none of the Phase 5a digests.
        for k in ["raw", "masked", "music", "hits", "notes", "frames"] {
            assert_eq!(a[k], plain[k], "{k}");
        }
        let f = a["fields"].as_object().unwrap();
        for n in [
            "energy", "kick", "snare", "hat", "hits", "notes", "drive", "cue",
        ] {
            assert!(f.get(n).is_some_and(Value::is_string), "{n}");
        }
        assert_ne!(f["energy"], f["kick"]);
        // A change in one field is named, and only that one.
        let mut b = a.clone();
        b["fields"]["energy"] = json!("0");
        b["raw"] = json!("0");
        let ra = BTreeMap::from([("t".to_string(), a)]);
        let rb = BTreeMap::from([("t".to_string(), b)]);
        assert_eq!(differences(&ra, &rb), ["differs: t [fields: energy]"]);
    }

    /// `frames` frames of 21 fields, all `fill`, with `edit` given the frame and the field values.
    fn series(frames: usize, edit: impl Fn(usize, &mut [f64])) -> Vec<f64> {
        let mut all = vec![];
        for i in 0..frames {
            let mut one = vec![0.5; SERIES.len()];
            edit(i, &mut one);
            all.extend(one);
        }
        all
    }

    fn at(name: &str) -> usize {
        SERIES.iter().position(|n| *n == name).unwrap()
    }

    #[test]
    fn series_diff_judges_each_field_by_its_own_limit() {
        let base = series(1000, |_, _| {});
        let judged = |new: Vec<f64>| broken(&moved(&base, &new).unwrap());
        assert_eq!(judged(base.clone()), None);
        // The energy may move a little; not by 0.1.
        let e = at("energy");
        assert_eq!(judged(series(1000, |_, f| f[e] += 0.001)), None);
        assert!(
            judged(series(1000, |_, f| f[e] += 0.1))
                .unwrap()
                .starts_with("energy")
        );
        // Not one frame of a band onset may move.
        let k = at("kick");
        assert!(
            judged(series(1000, |i, f| f[k] += if i == 7 { 1e-9 } else { 0.0 }))
                .unwrap()
                .starts_with("kick: 1 frames")
        );
        // A downstream envelope: 0.01 is within the limit, 0.2 is not.
        let d = at("drive");
        assert_eq!(judged(series(1000, |_, f| f[d] += 0.01)), None);
        assert!(judged(series(1000, |i, f| f[d] += if i == 3 { 0.2 } else { 0.0 })).is_some());
        // A counted event: 1 % of the base's total (500 here) or 2, whichever is more.
        let c = at("impacts");
        assert_eq!(
            judged(series(1000, |i, f| f[c] += f64::from(u8::from(i < 5)))),
            None
        );
        assert!(judged(series(1000, |i, f| f[c] += f64::from(u8::from(i < 50)))).is_some());
        // Series of different length are an error, not a pass.
        assert!(moved(&base, &base[..base.len() - SERIES.len()]).is_err());
    }

    #[test]
    fn series_diff_reads_two_directories_and_passes_only_equal_enough_rows() {
        let dir = std::env::temp_dir().join(format!("live_eval-series-{}", std::process::id()));
        let pinned = json!({"split": "dev", "split_sha256": guard::SPLIT_SHA256, "manifest_sha256": guard::MANIFEST_SHA256});
        let write = |name: &str, values: &[f64]| {
            let d = dir.join(name);
            fs::create_dir_all(&d).unwrap();
            let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
            fs::write(d.join("t.f64"), bytes).unwrap();
            let index = json!({"identity": pinned, "fields": SERIES,
                "rows": {"t|44100hz_60fps_steady": {"file": "t.f64", "frames": values.len() / SERIES.len()}}});
            fs::write(d.join("index.json"), index.to_string()).unwrap();
            d.to_str().unwrap().to_string()
        };
        let e = at("energy");
        let a = write("a", &series(100, |_, _| {}));
        let same = write("same", &series(100, |_, _| {}));
        let near = write("near", &series(100, |_, f| f[e] += 0.002));
        let far = write("far", &series(100, |_, f| f[e] += 0.5));
        assert!(series_diff(&[a.clone(), same]).unwrap());
        assert!(series_diff(&[a.clone(), near]).unwrap());
        assert!(!series_diff(&[a, far]).unwrap());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compare_reads_only_files_of_the_pinned_identity() {
        let dir = std::env::temp_dir().join(format!("live_eval-guard-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let rows = json!({"x": {"raw": "1"}});
        let pinned = json!({"split": "dev", "split_sha256": guard::SPLIT_SHA256, "manifest_sha256": guard::MANIFEST_SHA256});
        let write = |name: &str, doc: Value| {
            let path = dir.join(name);
            fs::write(&path, doc.to_string()).unwrap();
            path.to_str().unwrap().to_string()
        };
        let ok = write("ok.json", json!({"identity": pinned, "rows": rows}));
        let none = write("none.json", json!({"rows": rows}));
        let mut other = pinned.clone();
        other["split_sha256"] = json!("0");
        let moved = write("moved.json", json!({"identity": other, "rows": rows}));
        let mut test = pinned.clone();
        test["split"] = json!(if guard::test_allowed() {
            "excluded"
        } else {
            "test"
        });
        let on_test = write("test.json", json!({"identity": test, "rows": rows}));
        assert!(compare(&[ok.clone(), ok.clone()]).unwrap());
        for bad in [&none, &moved, &on_test] {
            assert!(compare(&[ok.clone(), bad.clone()]).is_err(), "{bad}");
            assert!(compare(&[bad.clone(), ok.clone()]).is_err(), "{bad}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compare_names_a_changed_and_a_missing_row() {
        let a = BTreeMap::from([
            ("x".to_string(), json!({"raw": "1"})),
            ("y".to_string(), json!(1)),
        ]);
        let mut b = a.clone();
        assert!(differences(&a, &b).is_empty());
        b.insert("x".into(), json!({"raw": "2"}));
        b.remove("y");
        b.insert("z".into(), json!(0));
        assert_eq!(differences(&a, &b).len(), 3);
    }
}
