//! What `diag_pulse` writes for each track and `diag_pulse_report` reads: one JSON file per track.

#![allow(dead_code)]

use serde::{Deserialize, Serialize};

/// The meter read from the beats of one beat grid.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GridMeter {
    pub beats: usize,
    pub beats_per_bar: u32,
    pub meter_conf: f64,
}

/// The summed tempogram share at the reference tempo and at its half and double (`None` where the
/// tempo is outside the analyzer's tempo range), each as a mean over the tempogram's frames.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OctaveSums {
    pub reference_bpm: f64,
    /// `chart` when the chart has a tempo, `viterbi` when it has none and the tempo is the
    /// octave evidence's (the song's tempo path).
    pub source: String,
    pub frames: usize,
    pub at: Option<f64>,
    pub half: Option<f64>,
    pub double: Option<f64>,
}

/// The percussive streams' events as the chart has them, with the mid band's windowed percussive
/// share at the low stream's events (what the drum measure reads).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Events {
    pub low: Vec<[f64; 2]>,
    pub mid: Vec<[f64; 2]>,
    pub high: Vec<[f64; 2]>,
    pub harmonic: Vec<[f64; 2]>,
    pub low_mid_share: Vec<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Dump {
    pub name: String,
    pub audio: String,
    pub cell: String,
    pub drums: String,
    pub duration: f64,
    pub bpm: f64,
    pub tempo_conf: f64,
    pub meter: u32,
    pub meter_conf: f64,
    /// Measure (iii) (the low stream's) and measure (i) (the mid stream's), before any weight.
    pub drum_measures: [f64; 2],
    pub truth_beats: Vec<f64>,
    pub truth_onsets: Vec<f64>,
    /// The chart's beats: time, confidence, position in the bar.
    pub beats: Vec<[f64; 3]>,
    pub pulse_t: Vec<f64>,
    pub pulse: Vec<f64>,
    pub pulse_band: Vec<f64>,
    pub predominant: Vec<f64>,
    pub octave: OctaveSums,
    /// The octave evidence of the analyzer itself: `r_slow` and whether the slow candidate is valid.
    pub chart_r_slow: Option<f64>,
    pub chart_slow_valid: bool,
    /// The meter read from the beat grid at today's period and at twice it, found with the same
    /// beat tracker (the grid at today's period is today's chart's when it has beats).
    pub fast_grid: Option<GridMeter>,
    pub slow_grid: Option<GridMeter>,
    pub events: Events,
}
