//! Wave C C2d (TASK-4.39): the signal-layer flash limiter. At most 3 flash-capable events (a cue,
//! an impact or a note) in any sliding 1.0 s of wall time, whatever the input does.

use visualizer::wave_c_probe::{
    FLASH_COUNT, FLASH_WINDOW, MusicValues, Rhythm, SignalInput, Signals,
};

const DT: f64 = 0.02;

/// Runs `frames` frames; `mids(i)` and `kick(i)` are the live inputs of frame `i`. Returns the
/// wall times of every flash-capable event the signals told.
fn events(frames: usize, mids: impl Fn(usize) -> f32, kick: impl Fn(usize) -> f64) -> Vec<f64> {
    let mut signals = Signals::default();
    let mut out = Vec::new();
    for i in 0..frames {
        let t = i as f64 * DT;
        let rhythm = Rhythm {
            kick: kick(i),
            ..Default::default()
        };
        let mut m = MusicValues {
            mids: mids(i),
            hits: u32::from(kick(i) > 0.5),
            ..Default::default()
        };
        signals.tick(
            &SignalInput {
                trusted: false,
                chart: None,
                rhythm: &rhythm,
                song_time: t,
                wall_dt: DT,
            },
            &mut m,
        );
        for _ in 0..(m.notes + m.cues + m.impacts) {
            out.push(t);
        }
    }
    out
}

/// The most events in any half-open window of `FLASH_WINDOW` seconds.
fn busiest(times: &[f64]) -> usize {
    times
        .iter()
        .map(|&t| {
            times
                .iter()
                .filter(|&&u| u >= t && u < t + FLASH_WINDOW)
                .count()
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn a_dense_burst_never_flashes_more_than_three_times_in_a_second() {
    // A rise of the mids every 0.1 s (the least gap of two notes).
    let pulse = |i: usize| if (i / 5).is_multiple_of(2) { 0.0 } else { 1.0 };
    let kick = |i: usize| if i.is_multiple_of(25) { 1.0 } else { 0.0 };
    let times = events(1500, pulse, kick);
    // The window and the count of the success criterion.
    assert_eq!((FLASH_WINDOW, FLASH_COUNT), (1.0, 3));
    assert!(times.len() >= 60, "the burst makes events: {}", times.len());
    assert!(
        busiest(&times) <= FLASH_COUNT,
        "busiest {}",
        busiest(&times)
    );
}

#[test]
fn ordinary_music_is_not_touched() {
    // A note every 1 s (a rise, then a fall): well under the limit, so every note is told.
    let pulse = |i: usize| if (i / 25).is_multiple_of(2) { 0.0 } else { 1.0 };
    let times = events(1500, pulse, |_| 0.0);
    assert!(times.len() >= 10, "{}", times.len());
    assert!(busiest(&times) <= 2, "{}", busiest(&times));
}

/// The frozen fits of C2d-1 (`tests/data/wave_c2d_fits.json`): no group of the density constants is
/// accepted, and the IEC pair of the levels is non-inferior (so `LEVEL_ATTACK` and `LEVEL_RELEASE`
/// are the IEC values, `PARAMS.md`), the others are not taken.
#[test]
fn the_frozen_fits_hold_the_verdicts_the_ledger_rests_on() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/wave_c2d_fits.json"
    ))
    .unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    for g in doc["holm"].as_array().unwrap() {
        assert_eq!(g["accepted"], false, "{g}");
    }
    let iec = &doc["iec"];
    assert_eq!(
        iec["iec:LEVEL_ATTACK=0.035,LEVEL_RELEASE=0.125"]["noninferior"],
        true
    );
    assert_eq!(iec["iec:LEVEL_ATTACK=0.035"]["noninferior"], false);
}
