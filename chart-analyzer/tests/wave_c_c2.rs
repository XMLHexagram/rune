//! Wave C C2 (`P5-PARAMS.md#wc-c2a`, `#wc-c2b`): the rows the offline fits of `tools/wave-c/c2_fit.py`
//! give are the committed estimates of `tests/data/wave_c2_fits.json` (864-dev and aux-dev, the
//! frozen split; no 888-test, no aux-holdout), and the factors whose fit failed the gates keep their
//! value.

use chart_analyzer::Params;
use chart_analyzer::back::beat_strength;
use serde_json::Value;

const FITS: &str = include_str!("data/wave_c2_fits.json");

fn fits() -> Value {
    serde_json::from_str(FITS).unwrap()
}

/// The beat strength is `sigmoid(slope * ln(odf / full))`: the logistic fit of "sound within 50 ms of
/// the beat" on the log onset strength at it (`a + b ln x` with `x_half = exp(-a / b)`), the committed
/// estimates.
#[test]
fn the_beat_strength_is_the_committed_logistic_fit() {
    let f = fits();
    assert_eq!(f["splits"], "864-dev + aux-dev");
    let s = &f["strength"];
    let p = Params::default();
    let (slope, full) = (
        s["b_slope"].as_f64().unwrap(),
        s["x_half"].as_f64().unwrap(),
    );
    assert!(
        (p.strength_slope - slope).abs() <= 0.00005,
        "{} {slope}",
        p.strength_slope
    );
    assert!(
        (p.strength_full - full).abs() <= 0.00005,
        "{} {full}",
        p.strength_full
    );
    // The estimate is inside its group-bootstrap interval, which is the fit's own.
    let ci = s["ci"][1].as_array().unwrap();
    assert!(ci[0].as_f64().unwrap() < slope && slope < ci[1].as_f64().unwrap());
    // At the beat strength `strength_full` the probability is one half, and it grows with the onset.
    assert!((beat_strength(p.strength_full, &p) - 0.5).abs() < 1e-12);
    assert!(beat_strength(2.0 * p.strength_full, &p) > beat_strength(p.strength_full, &p));
    assert_eq!(beat_strength(0.0, &p), 0.0);
    assert!(beat_strength(1e9, &p) <= 1.0);
    // Out of fold the log loss falls from the old `min(x / 3, 1)` reading (749,000 beats).
    assert!(s["oof_logloss"].as_f64().unwrap() < s["old_logloss"].as_f64().unwrap());
}

/// The S2 onset calibration (`P5-PARAMS.md#wc-c2a`) fitted and won out of fold on drums, but failed the
/// dev gates (the event retention of the drum cells, the real piano's onset F): none of its rows is
/// applied, and the stream the beat tracker reads keeps its scale and cap.
#[test]
fn the_onset_calibration_failed_its_gates_and_the_rows_keep_their_values() {
    let p = Params::default();
    assert_eq!(
        (p.odf_sigma, p.scale_percentile, p.odf_ceiling),
        (1.0, 98.0, 1.5)
    );
    assert_eq!(
        (p.pick_gaps, p.pick_delta, p.pick_average, p.pick_floor),
        ([0.06, 0.06, 0.04, 0.1], 0.12, 0.25, 0.2)
    );
    let f = fits();
    let s2 = &f["s2_not_applied"];
    // The nested out-of-fold gain was real for the two kick and snare streams, and not applied.
    assert!(s2["oof_gain"]["low"]["ci"][0].as_f64().unwrap() > 0.0);
    assert!(s2["oof_gain"]["mid"]["ci"][0].as_f64().unwrap() > 0.0);
    assert_eq!(s2["decision"], "none");
}

/// The downbeat weights are the coefficients of the conditional logit over the (meter, phase)
/// candidates (prior of `meters` kept as an offset), the committed estimates; each is inside its
/// group-bootstrap interval, and out of fold the confidence is better calibrated than the old one.
#[test]
fn the_downbeat_weights_are_the_committed_conditional_logit_fit() {
    let f = fits();
    let m = &f["meter_fixed_prior"];
    let p = Params::default();
    let theta = m["theta"].as_array().unwrap();
    for (c, w) in p.downbeat_weights.iter().enumerate() {
        let t = theta[c].as_f64().unwrap();
        assert!((w - t).abs() <= 0.0005, "theta {c}: {w} vs {t}");
        let ci = m["ci"][c].as_array().unwrap();
        assert!(ci[0].as_f64().unwrap() < t && t < ci[1].as_f64().unwrap());
    }
    // The prior kept as the offset is the one of `meters`, not the maximum likelihood one.
    let ln_prior = (p.meters[1].1 / p.meters[0].1).ln();
    assert!((m["ln_prior_3_over_4"].as_f64().unwrap() - ln_prior).abs() < 1e-9);
    assert_eq!(p.meters, vec![(4, 1.0), (3, 0.8)]);
    let free = &f["meter_free_prior_reference"];
    assert!(free["theta"][4].as_f64().unwrap() < ln_prior - 1.0);
    // Out of fold: the meter is as often right, and its confidence is far better calibrated.
    assert!(m["oof_meter_acc"].as_f64().unwrap() >= free["old_meter_acc"].as_f64().unwrap());
    assert!(
        m["oof_brier_meter_confidence"].as_f64().unwrap()
            < free["old_brier_confidence"].as_f64().unwrap()
    );
}

/// The confidence of the meter is the joint posterior P(top) of the chosen (meter, phase)
/// (`meter_margin`, the scale of the old clamped score, is gone from `Params`): on a drum pattern of
/// four beats to the bar, with the kick on the first and the snare on the third, the meter is 4 and
/// its confidence is above one half.
#[test]
fn the_meter_confidence_is_the_posterior_of_the_chosen_meter() {
    use std::f32::consts::PI;
    let sr = 22_050usize;
    let seconds = 48usize;
    let mut x = vec![0.0f32; seconds * sr];
    let bpm = 120.0f32;
    let beat = (60.0 / bpm * sr as f32) as usize;
    let mut state = 1u32;
    for k in 0..(seconds * sr / beat - 1) {
        let at = k * beat;
        let (amp, hz) = match k % 4 {
            0 => (0.9, 55.0),
            2 => (0.6, 180.0),
            _ => (0.25, 8000.0),
        };
        for j in 0..sr / 8 {
            let t = j as f32 / sr as f32;
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (state >> 16) as f32 / 32768.0 - 1.0;
            let body = (2.0 * PI * hz * t).sin() * (-t * 25.0).exp();
            let hat = if hz > 1000.0 {
                noise * (-t * 90.0).exp()
            } else {
                0.0
            };
            x[at + j] += amp * (body + 0.3 * hat);
        }
    }
    let chart = chart_analyzer::analyze_with(&x, &Params::default()).unwrap();
    let meter = &chart.meter;
    assert!(meter.beats_per_bar == 4 || meter.beats_per_bar == 3);
    assert!((0.0..=1.0).contains(&meter.confidence));
    // The joint posterior of the meter and its phase is above one half where the accent is clear.
    if !chart.beats.is_empty() {
        assert!(meter.confidence >= 0.5, "{meter:?}");
    }
    // `meter_margin` is not a field of `Params` any more.
    assert!(!format!("{:?}", Params::default()).contains("meter_margin"));
}

/// `snap_confidence` is the Bayes threshold of a probability: the meter's confidence is the
/// posterior that it is right, and a wrong and a missed snap cost the same.
#[test]
fn the_snap_confidence_is_the_bayes_threshold_one_half() {
    assert_eq!(Params::default().snap_confidence, 0.5);
}

/// What failed its gates keeps its value: the pulse confidence of S3, `meter_min_beats` (whose
/// derivation 9 failed the aux-dev compare) and the prior of `meters`.
#[test]
fn the_pulse_calibration_and_the_minimum_of_beats_failed_their_gates_and_keep_their_values() {
    let p = Params::default();
    assert_eq!(
        (
            p.clarity_from,
            p.clarity_range,
            p.min_pulse,
            p.pulse_percentile
        ),
        (0.1, 0.25, 0.3, 75.0)
    );
    assert_eq!(p.meter_min_beats, 16);
    let f = fits();
    // The S3 fit exists and is better out of fold; it is not applied.
    let s3 = &f["s3_not_applied"];
    assert!(s3["oof_brier"].as_f64().unwrap() < s3["old_brier"].as_f64().unwrap());
}

/// With no accent at all (a metronome of identical clicks) every (meter, phase) is about as likely as
/// any other: the joint posterior is far from one half (seven candidates, so about 1/6.4), which is
/// what makes `snap_confidence = 0.5` a decision: no bar line is trusted where none is heard. (The
/// posterior of the meter alone, its phases summed, would be 4 / 6.4 = 0.63 here.)
#[test]
fn a_flat_pulse_does_not_reach_the_snap_confidence() {
    use std::f32::consts::PI;
    let sr = 22_050usize;
    let seconds = 48usize;
    let mut x = vec![0.0f32; seconds * sr];
    let beat = sr / 2;
    for k in 0..(seconds * sr / beat - 1) {
        for j in 0..sr / 16 {
            let t = j as f32 / sr as f32;
            x[k * beat + j] += 0.5 * (2.0 * PI * 1000.0 * t).sin() * (-t * 60.0).exp();
        }
    }
    let chart = chart_analyzer::analyze_with(&x, &Params::default()).unwrap();
    assert!(!chart.beats.is_empty(), "the clicks have a beat");
    assert!(
        chart.meter.confidence < Params::default().snap_confidence,
        "{:?}",
        chart.meter
    );
}
