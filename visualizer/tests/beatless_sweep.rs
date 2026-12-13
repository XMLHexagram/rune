//! The beatless hint (`SemanticPrior::beatless_hint`) through the real chart: the analysis keeps
//! the beat grid where the signal put it and only lowers the beats' confidence and the beat
//! curve, so what the scenes read of the beat (`ChartState::beat_confidence`, `pulse`) fades
//! smoothly with the hint while the beats, the tempo and the scene clock do not move.

#[path = "../../chart-analyzer/tests/support/odd_meter_synth.rs"]
mod synth;

use chart_analyzer::back::back_with_prior;
use chart_analyzer::front::{Front, front_with};
use chart_analyzer::{Params, PriorValue, SemanticPrior};
use synth::*;
use visualizer::{Chart, ChartEvent, ChartEventKind};

fn chart_with_hint(front: &Front, hint: Option<f64>) -> Chart {
    let p = Params::default();
    let prior = hint.map(|h| SemanticPrior {
        beatless_hint: Some(PriorValue {
            value: h,
            confidence: 1.0,
        }),
        ..SemanticPrior::default()
    });
    Chart::from_analysis(back_with_prior(front, None, prior.as_ref(), &p))
}

fn beat_times(chart: &Chart) -> Vec<f32> {
    let mut out: Vec<ChartEvent> = vec![];
    chart.events_in(0.0, 1e6, &mut out);
    out.iter()
        .filter(|e| e.kind == ChartEventKind::Beat)
        .map(|e| e.time)
        .collect()
}

#[test]
fn the_grid_stays_and_the_beat_response_fades_smoothly_with_the_hint() {
    let (pcm, _) = render(&song(vec![stretch(4, 4, 18)], 120.0));
    let p = Params::default();
    let front = front_with(&pcm, &p);
    let base = chart_with_hint(&front, None);
    let grid = beat_times(&base);
    assert!(grid.len() > 20, "a grid to look at: {}", grid.len());
    let t = f64::from(grid[grid.len() / 2]) + 0.1;
    let s0 = base.at(t);
    assert!(s0.bpm > 0.0 && s0.beat_confidence > 0.0 && s0.pulse > 0.0);

    // A hint of 0 is the chart of no prior, to the byte.
    let zero = chart_with_hint(&front, Some(0.0));
    assert_eq!(zero.encode().unwrap(), base.encode().unwrap());

    let (mut prev_conf, mut prev_pulse) = (f64::INFINITY, f64::INFINITY);
    let mut seen = vec![];
    for i in 0..=10 {
        let hint = f64::from(i) / 10.0;
        let chart = chart_with_hint(&front, Some(hint));
        assert_eq!(beat_times(&chart), grid, "the grid at hint {hint}");
        let s = chart.at(t);
        assert_eq!((s.bpm, s.beat, s.bar), (s0.bpm, s0.beat, s0.bar), "{hint}");
        assert!(s.beat_confidence <= prev_conf, "confidence at {hint}");
        assert!(s.pulse <= prev_pulse, "pulse at {hint}");
        assert!((0.0..=1.0).contains(&s.beat_confidence));
        (prev_conf, prev_pulse) = (s.beat_confidence, s.pulse);
        seen.push(s.beat_confidence);
    }
    assert!(
        seen[10] < 0.5 * seen[0],
        "the response is much lower at a hint of 1: {seen:?}"
    );
    // Smooth: no step between neighbours is larger than a third of the full range.
    let range = seen[0] - seen[10];
    assert!(
        seen.windows(2).all(|w| w[0] - w[1] <= range / 3.0),
        "{seen:?}"
    );
}

/// The strength of each beat as a scene reads it (`events_in`).
fn beat_strengths(chart: &Chart) -> Vec<f32> {
    let mut out: Vec<ChartEvent> = vec![];
    chart.events_in(0.0, 1e6, &mut out);
    out.iter()
        .filter(|e| e.kind == ChartEventKind::Beat)
        .map(|e| e.strength)
        .collect()
}

#[test]
fn the_beat_events_never_rise_with_the_hint_and_keep_the_floor() {
    let (pcm, _) = render(&song(vec![stretch(4, 4, 18)], 120.0));
    let front = front_with(&pcm, &Params::default());
    let mut prev = beat_strengths(&chart_with_hint(&front, None));
    assert!(prev.len() > 20);
    let first = prev.clone();
    for i in 0..=10 {
        let now = beat_strengths(&chart_with_hint(&front, Some(f64::from(i) / 10.0)));
        assert_eq!(now.len(), prev.len());
        // Smoothly lower, never higher, and never under the 0.1 floor a beat event has always had
        // (`Chart::events_in`: the floor is the same with and without a prior, so a chart of no
        // prior stays what it was).
        for (a, b) in now.iter().zip(&prev) {
            assert!(a <= b && *a >= 0.1, "{a} {b}");
        }
        prev = now;
    }
    assert!(
        prev.iter().sum::<f32>() < 0.7 * first.iter().sum::<f32>(),
        "the strong beats fade towards the floor at a hint of 1"
    );
}
