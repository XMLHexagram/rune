//! `Params::meter_margin` scales the reported meter confidence and nothing that is decided: the
//! slow grid (C3), the sections' snap to downbeats and the odd-meter plan read the raw score margin
//! (`back::meter_and_downbeats_raw`), not the clamped probability. So a sweep of the report scale
//! alone changes the confidence numbers (`motion.meter.confidence`, each segment's `confidence`)
//! and no other byte of the bundle (beats, downbeats, sections, segments, tempo, `slow_taken`).

#[path = "support/odd_meter_synth.rs"]
mod synth;

use chart_analyzer::Params;
use chart_analyzer::back::back_bundle_with;
use chart_analyzer::front::front_with;
use serde_json::Value;
use synth::*;

/// The bundle as JSON with the two report-scaled confidences taken out.
fn decided(s: &Song, p: &Params) -> (Value, Vec<f64>) {
    let (pcm, _) = render(s);
    let b = back_bundle_with(&front_with(&pcm, p), None, p);
    let mut v = serde_json::to_value(&b).unwrap();
    let mut reported = vec![b.motion.meter.confidence];
    reported.extend(b.motion.meter_segments.iter().map(|s| s.confidence));
    let motion = v.get_mut("motion").unwrap();
    motion["meter"]["confidence"] = Value::Null;
    for seg in motion["meter_segments"].as_array_mut().unwrap() {
        seg["confidence"] = Value::Null;
    }
    (v, reported)
}

#[test]
fn only_the_report_scale_changes_when_meter_margin_is_swept() {
    let songs = [
        song(vec![stretch(4, 4, 14)], 120.0),
        song(vec![stretch(4, 4, 8), stretch(3, 4, 8)], 110.0),
        song(vec![stretch(4, 4, 8), stretch(7, 8, 10)], 120.0),
    ];
    let mut some_confidence_moved = false;
    for odd in [false, true] {
        for s in &songs {
            let base = Params {
                enable_odd_meter: odd,
                ..Params::default()
            };
            let (want, shown) = decided(s, &base);
            for meter_margin in [0.15, 1.2] {
                let p = Params {
                    meter_margin,
                    ..base.clone()
                };
                let (got, now) = decided(s, &p);
                assert_eq!(got, want, "odd {odd}, meter_margin {meter_margin}");
                some_confidence_moved |= now != shown;
            }
        }
    }
    assert!(
        some_confidence_moved,
        "the sweep must move the reported confidence somewhere, or this proves nothing"
    );
}
