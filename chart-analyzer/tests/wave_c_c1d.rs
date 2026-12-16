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
        ("min_bpm", p.min_bpm),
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
