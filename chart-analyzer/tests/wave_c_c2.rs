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
