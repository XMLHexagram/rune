//! The offline feature tables of Wave C C2 (`--c2-dump DIR` of `eval` and `aux_eval`): one decode of
//! a track, and every table the C2a/C2b/C2c calibrations fit on, so that a fit, a bootstrap or a
//! cross-validation runs on the tables and never decodes a file again.
//!
//! For a track with a name `NAME` (the hash of its key) the folder gets:
//!
//! - `NAME.json`: the track's truth summary and its tables: `pulse` (per tempo window the clarity and
//!   whether the beats found in the window agree with the truth beats of the window, beat F >= 0.5),
//!   `meter` (the beats the analyzer found, the four z-scored beat features of the downbeat phase,
//!   and per beat whether a truth downbeat lies within 70 ms), `octave` (the tempo octave evidence:
//!   the song's feel, the bpm the prior chose and whether its double exists) and `strength` (the
//!   onset strength at each beat found and whether sound is there within 50 ms of it);
//! - `NAME.raw`: for a track with drum or note truth, the four raw onset curves (`f32`, little
//!   endian) and the voiced frames (`u8`) of its fine frames, after a header of the frame count.
//!
//! The beats are those `min_pulse = 0` forces, so that every track has a grid to be judged by. Only
//! the corpora the guards open are dumped (`aux-dev` and `dev`); nothing here reads a frozen split.
#![allow(dead_code)]

use std::fs;
use std::path::Path;

use anyhow::Result;
use chart_analyzer::Params;
use chart_analyzer::back::{self, voiced_fine};
use chart_analyzer::front::{FPS, Front};
use serde_json::{Value, json};

use super::metrics;

/// What a track's truth says, as the tables need it.
#[derive(Debug, Clone, Default)]
pub struct DumpTruth {
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
    pub meter: Option<u32>,
    pub bpm: Option<f64>,
    /// Drum onsets by class: kick, snare, hat, tom, cymbal.
    pub drums: Option<[Vec<f64>; 5]>,
    pub notes: Vec<f64>,
}

/// The window a beat is "near" a truth downbeat (the beat F window: 70 ms).
const DOWNBEAT_WINDOW: f64 = 0.07;
/// A beat has sound when an onset of the truth lies this near it (50 ms).
const SOUND_WINDOW: f64 = 0.05;
/// A tempo window is right when the beats found in it reach this beat F against the truth's.
const WINDOW_OK_F: f64 = 0.5;

fn near(sorted: &[f64], t: f64, window: f64) -> bool {
    let i = sorted.partition_point(|&x| x < t - window);
    sorted.get(i).is_some_and(|&x| x <= t + window)
}

/// Writes the tables of one track into `dir`.
pub fn dump(
    front: &Front,
    base: &Params,
    key: &str,
    dataset: &str,
    group: &str,
    truth: &DumpTruth,
    dir: &Path,
) -> Result<()> {
    fs::create_dir_all(dir)?;
    let name = format!("{:016x}", metrics::fnv1a(key.as_bytes()));
    let params = Params {
        min_pulse: 0.0,
        ..base.clone()
    };
    let (samples, nf, nc) = back::cut(front, None);
    let r = back::rhythm(front, nf, nc, &params);
    let est: Vec<f64> = r.beats_t.clone();
    let mut refs = truth.beats.clone();
    refs.sort_by(f64::total_cmp);
    let win = params.tempo_win;
    let windows: Vec<Value> = r
        .ccenters
        .iter()
        .zip(&r.clarity_w)
        .map(|(&c, &clarity)| {
            let (lo, hi) = (c - win / 2.0, c + win / 2.0);
            let inside = |v: &[f64]| -> Vec<f64> {
                v.iter().copied().filter(|&t| t >= lo && t < hi).collect()
            };
            let (tr, es) = (inside(&refs), inside(&est));
            // A window with fewer than two truth beats has no grid to be judged by.
            let ok = (tr.len() >= 2).then(|| f64::from(metrics::beat_f(&tr, &es) >= WINDOW_OK_F));
            json!({"t": c, "clarity": clarity, "ok": ok})
        })
        .collect();
    let meter = (est.len() >= 4).then(|| {
        let feats = back::beat_features(front, nc, &r, &params);
        let mut down = truth.downbeats.clone();
        down.sort_by(f64::total_cmp);
        let y: Vec<f64> = est
            .iter()
            .map(|&b| f64::from(near(&down, b, DOWNBEAT_WINDOW)))
            .collect();
        json!({"t": est, "f": feats, "y": y, "chart_meter": r.meter.beats_per_bar, "n_truth_downbeats": down.len()})
    });
    let octave = r.octave.as_ref().map(|o| {
        json!({
            "feel": o.song_feel,
            "bpm_prior": o.bpm[o.j_prior],
            "bpm_final": o.bpm[o.j_final],
            "bpm_flat": o.bpm[o.j_flat],
            "fast_valid": o.fast_valid,
            "slow_valid": o.slow_valid,
            "fired": o.feel_fast_fired,
            "slow_taken": o.slow_taken,
            "r_slow": o.r_slow,
            "r_fast": o.r_fast,
        })
    });
    let mut sound: Vec<f64> = truth.notes.clone();
    if let Some(d) = &truth.drums {
        sound.extend(d.iter().flatten().copied());
    }
    sound.sort_by(f64::total_cmp);
    let strength: Vec<Value> = if sound.is_empty() {
        vec![]
    } else {
        est.iter()
            .map(|&b| {
                let i = ((b * FPS) as usize).min(r.odf.len().saturating_sub(1));
                json!([
                    r.odf.get(i).copied().unwrap_or(0.0),
                    f64::from(near(&sound, b, SOUND_WINDOW))
                ])
            })
            .collect()
    };
    let doc = json!({
        "key": key, "dataset": dataset, "group": group,
        "duration": samples as f64 / chart_analyzer::front::SR as f64,
        "truth": {"meter": truth.meter, "bpm": truth.bpm, "n_beats": refs.len(),
                  "n_downbeats": truth.downbeats.len()},
        "tempo": {"bpm": r.tempo.bpm, "song_pulse": r.song_pulse, "feel": r.song_feel},
        "pulse": windows, "meter": meter, "octave": octave, "strength": strength,
        "onsets": {"drums": truth.drums, "notes": truth.notes},
    });
    fs::write(dir.join(format!("{name}.json")), serde_json::to_vec(&doc)?)?;
    if truth.drums.is_some() || !truth.notes.is_empty() {
        let voiced = voiced_fine(&r.loudness, nf);
        let mut raw: Vec<u8> = (nf as u32).to_le_bytes().to_vec();
        for curve in [
            &front.raw_low,
            &front.raw_mid,
            &front.raw_high,
            &front.raw_harmonic,
        ] {
            for &v in &curve[..nf] {
                raw.extend((v as f32).to_le_bytes());
            }
        }
        raw.extend(voiced.iter().map(|&v| u8::from(v)));
        fs::write(dir.join(format!("{name}.raw")), raw)?;
    }
    Ok(())
}
