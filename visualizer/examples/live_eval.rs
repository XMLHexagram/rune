//! The live harness (design §5.4, Phase 5a): dev tracks through the player's own live path
//! ([`visualizer::LiveReplay`]) at both sample rates, three frame rates and a backlog and an
//! empty-frame pattern, and what that path gave, frame by frame, as digests.
//!
//! ```text
//! live_eval run     --split dev --split-file F --manifest M --tracks LIST [--count N] [--events] --out rows.json
//! live_eval compare BASE.json NEW.json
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
    replay_track_with(x, setting, events, false)
}

fn replay_track_with(x: &[f32], setting: Setting, events: bool, fields: bool) -> Result<Value> {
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
    let fields = args.iter().any(|a| a == "--fields");
    let paths: Vec<&str> = list
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .take(count)
        .collect();
    pinned.check_rows(paths.iter().copied(), false)?;
    let mut rows = serde_json::Map::new();
    for p in &paths {
        let x = decode_track(&PathBuf::from(p))?;
        for setting in settings() {
            let at_rate = resample(&x, setting.rate);
            let row = replay_track_with(&at_rate, setting, events, fields)
                .with_context(|| format!("{p} {}", setting.key()))?;
            rows.insert(format!("{p}|{}", setting.key()), row);
        }
        eprintln!("done {p}");
    }
    let doc = json!({"identity": pinned.identity(), "rows": rows});
    fs::write(out, serde_json::to_string_pretty(&doc)? + "\n")?;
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
        _ => bail!("live_eval run|compare (see the head of the file)"),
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
        let a = replay_track_with(&x, s, false, true).unwrap();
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
