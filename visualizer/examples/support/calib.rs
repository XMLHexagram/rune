//! What `note_calib` and `drum_calib` (the fits of Wave C C2d and C2e) share: the track list, the
//! guards over it, the matching of onsets, the worker pool and the constants of a grid point.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use super::guard;

/// The window (seconds) of the onset F, as `eval`'s.
pub const ONSET_WINDOW: f64 = 0.05;

/// FNV-1a, 64 bits: the name of a chart file.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// One track of the list (`tools/wave-c/build_melody_tracks.py`, `build_drum_tracks.py`).
pub struct Track {
    pub corpus: String,
    pub key: String,
    pub audio: PathBuf,
    pub domain: String,
    /// The player, the song or the performer the bootstrap resamples as one.
    pub group: String,
    pub fold: u64,
    /// Melody onsets (a list) or drum onsets by class (an object).
    pub truth: Value,
}

pub fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

pub fn read_tracks(path: &Path) -> Result<Vec<Track>> {
    let list: Vec<Value> = serde_json::from_str(&fs::read_to_string(path)?)?;
    list.iter()
        .map(|e| {
            let s = |k: &str| -> Result<String> {
                Ok(e[k]
                    .as_str()
                    .with_context(|| format!("track without {k}"))?
                    .to_string())
            };
            Ok(Track {
                corpus: s("corpus")?,
                key: s("key")?,
                audio: PathBuf::from(s("audio")?),
                domain: s("domain")?,
                group: s("group")?,
                fold: e["fold"].as_u64().context("fold")?,
                truth: e["truth"].clone(),
            })
        })
        .collect()
}

/// The times of a JSON list of numbers up to `max`.
pub fn times(v: &Value, max: f64) -> Vec<f64> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_f64)
                .filter(|&t| t <= max)
                .collect()
        })
        .unwrap_or_default()
}

/// Opens both guards over the tracks: every SMD track must be of the pinned `dev` split and every aux
/// track of `aux-dev`. Nothing of `test` or `aux-holdout` is opened.
pub fn open_guards(args: &[String], tracks: &[Track]) -> Result<Value> {
    let smd = guard::open(
        Some("dev"),
        flag(args, "--split-file").map(Path::new),
        flag(args, "--manifest").map(Path::new),
    )?;
    smd.check_rows(
        tracks
            .iter()
            .filter(|t| t.corpus == "smd")
            .map(|t| t.key.as_str()),
        false,
    )?;
    let aux = guard::open_aux(
        Some("aux-dev"),
        flag(args, "--aux-split").map(Path::new),
        flag(args, "--aux-manifest").map(Path::new),
        flag(args, "--manifest").map(Path::new),
    )?;
    aux.check_rows(
        tracks
            .iter()
            .filter(|t| t.corpus == "aux")
            .map(|t| t.key.as_str()),
        false,
    )?;
    if let Some(bad) = tracks
        .iter()
        .find(|t| t.corpus != "smd" && t.corpus != "aux")
    {
        bail!(
            "{}: corpus {:?} is neither smd nor aux",
            bad.key,
            bad.corpus
        );
    }
    Ok(json!({"smd": smd.identity(), "aux": aux.identity()}))
}

/// How many of `reference` are matched one to one with `estimated` within `window`.
pub fn matched(reference: &[f64], estimated: &[f64], window: f64) -> usize {
    let (mut r, mut e) = (reference.to_vec(), estimated.to_vec());
    r.sort_by(f64::total_cmp);
    e.sort_by(f64::total_cmp);
    let (mut j, mut n) = (0, 0);
    for t in r {
        while j < e.len() && e[j] < t - window {
            j += 1;
        }
        if j < e.len() && e[j] <= t + window {
            n += 1;
            j += 1;
        }
    }
    n
}

/// Precision, recall and F of `estimated` against `reference` (0 where there is nothing to match).
pub fn prf(reference: &[f64], estimated: &[f64]) -> (f64, f64, f64) {
    let hits = matched(reference, estimated, ONSET_WINDOW) as f64;
    let p = if estimated.is_empty() {
        0.0
    } else {
        hits / estimated.len() as f64
    };
    let r = if reference.is_empty() {
        0.0
    } else {
        hits / reference.len() as f64
    };
    let f = if p + r > 0.0 {
        2.0 * p * r / (p + r)
    } else {
        0.0
    };
    (p, r, f)
}

/// Runs `f(i)` for `i` in `0..n` over `workers` threads, the results in order; the first error stops
/// the rest.
pub fn for_each<T: Send>(
    n: usize,
    workers: usize,
    f: impl Fn(usize) -> Result<T> + Sync,
) -> Result<Vec<T>> {
    let next = AtomicUsize::new(0);
    let out = Mutex::new((0..n).map(|_| None).collect::<Vec<Option<T>>>());
    let failure = Mutex::new(None::<anyhow::Error>);
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..workers.max(1) {
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= n {
                        return;
                    }
                    match f(i) {
                        Ok(v) => out.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(v),
                        Err(e) => {
                            *failure.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
                            stop.store(true, Ordering::Relaxed);
                        }
                    }
                }
            });
        }
    });
    if let Some(e) = failure.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(e);
    }
    Ok(out
        .into_inner()
        .unwrap_or_else(|e| e.into_inner())
        .into_iter()
        .flatten()
        .collect())
}

/// Sets the constants of a point (all others back to their own values).
#[cfg(feature = "sweep-literals")]
pub fn apply(sets: &serde_json::Map<String, Value>) -> Result<()> {
    for name in visualizer::sweep::NAMES {
        visualizer::sweep::set(name, None);
    }
    for (name, v) in sets {
        let v = v
            .as_f64()
            .with_context(|| format!("{name}: not a number"))?;
        if !visualizer::sweep::set(name, Some(v)) {
            bail!("{name}: not one of {:?}", visualizer::sweep::NAMES);
        }
    }
    Ok(())
}

#[cfg(not(feature = "sweep-literals"))]
pub fn apply(sets: &serde_json::Map<String, Value>) -> Result<()> {
    if !sets.is_empty() {
        bail!("`sets` needs a build with the cargo feature sweep-literals");
    }
    Ok(())
}
