//! Wave C C1d (`P5-PARAMS.md#wc-c1d`): the rows read off the annotations of `aux-annot.json` are the
//! estimates `tools/wave-c/annot_stats.py` committed in `tests/data/wave_c1d_annot_stats.json` (the
//! `aux-dev` split, the file pinned by `AUX_ANNOT_SHA256`), and the rows whose estimate failed the
//! dev gates keep their old value.

use chart_analyzer::Params;
use serde_json::Value;

const STATS: &str = include_str!("data/wave_c1d_annot_stats.json");

#[test]
fn the_annotation_normalised_rows_are_the_committed_estimates() {
    let stats: Value = serde_json::from_str(STATS).unwrap();
    assert_eq!(stats["split"], "aux-dev");
    let p = Params::default();
    for (name, value) in [
        ("half_second", p.half_second),
        ("seconds_per_section", p.seconds_per_section),
    ] {
        let estimate = stats["values"][name].as_f64().unwrap();
        assert!(
            (value - estimate).abs() <= 0.0005,
            "{name}: the default {value} is not the estimate {estimate}"
        );
    }
}

#[test]
fn a_row_whose_estimate_failed_the_dev_gates_keeps_its_value() {
    let stats: Value = serde_json::from_str(STATS).unwrap();
    let p = Params::default();
    // The estimates exist (they are in the file) and differ from the defaults by far.
    for (name, value) in [
        ("max_bpm", p.max_bpm),
        ("tempo_change", p.tempo_change),
        ("anchor_width", p.anchor_width),
        ("beat_tightness", p.beat_tightness),
    ] {
        let estimate = stats["values"][name].as_f64().unwrap();
        assert!(
            (value - estimate).abs() > 0.1 * value,
            "{name}: the default {value} is the estimate {estimate}"
        );
    }
    assert_eq!(
        (p.max_bpm, p.tempo_change, p.anchor_width, p.beat_tightness),
        (220.0, 30.0, 0.75, 100.0)
    );
}

/// The pre-registered stability (`P5-PARAMS.md#wc-c1d`): a grouped 5-fold cross-validation of aux-dev,
/// a held-in estimate (the other four folds) within 10 % of the value on the whole of aux-dev. A
/// row is applied only if it holds; `min_bpm` (a coverage extreme set by one group) does not, and
/// keeps its value.
#[test]
fn an_applied_row_is_stable_under_the_grouped_cross_validation_and_min_bpm_is_not() {
    let stats: Value = serde_json::from_str(STATS).unwrap();
    let cv = &stats["cv"];
    assert_eq!(cv["folds"], 5);
    let tolerance = cv["tolerance"].as_f64().unwrap();
    assert_eq!(tolerance, 0.10);
    let drift = |name: &str| cv["values"][name]["max_rel_drift"].as_f64().unwrap();
    for name in ["half_second", "seconds_per_section"] {
        assert!(drift(name) <= tolerance, "{name}: drift {}", drift(name));
    }
    assert!(
        drift("min_bpm") > tolerance,
        "min_bpm drift {}",
        drift("min_bpm")
    );
    assert_eq!(
        Params::default().min_bpm,
        50.0,
        "min_bpm is unstable and stays none"
    );
}
