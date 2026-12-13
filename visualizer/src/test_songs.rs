//! Songs the tests of the signal layer play: a chart the analyzer would write, built by hand.

use chart_analyzer::chart::{Beat, Chart, LeadSpan, Section};

/// A 90 s song with drums all through: 120 beats a minute in 4/4, a kick on each beat, a snare
/// on the second and fourth, hats on the eighths, notes of its own, four sections (A B A B)
/// that rise and fall, and a drum weight of 1 (song and curve). The plans of the built-in
/// scenes over it are pinned in `builtin`'s tests.
pub(crate) fn analyzer_chart() -> Chart {
    let duration = 90.0;
    let mut chart = Chart::empty(duration);
    chart.tempo.bpm = 120.0;
    chart.tempo.confidence = 0.9;
    chart.tempo.feel = 4.0;
    chart.meter.confidence = 0.9;
    let beats = (duration * 2.0) as i64;
    chart.beats = (0..beats)
        .map(|i| Beat {
            t: i as f64 * 0.5,
            bar: i / 4,
            pos: i % 4,
            strength: if i % 4 == 0 { 1.0 } else { 0.7 },
            confidence: 0.9,
        })
        .collect();
    let events = |step: f64, from: f64, strength: f64| -> Vec<[f64; 2]> {
        (0..)
            .map(|i| from + i as f64 * step)
            .take_while(|t| *t < duration)
            .map(|t| [t, strength])
            .collect()
    };
    chart.streams.low.events = events(0.5, 0.0, 0.9);
    chart.streams.mid.events = events(1.0, 0.5, 0.8);
    chart.streams.high.events = events(0.25, 0.25, 0.4);
    chart.streams.harmonic.events = events(0.75, 0.1, 0.6);
    chart.streams.phrase.events = vec![[0.0, 0.8], [22.5, 0.8], [45.0, 0.8], [67.5, 0.8]];
    let energies = [0.35, 0.75, 0.4, 0.95];
    chart.sections = (0..4)
        .map(|i| Section {
            start: f64::from(i) * 22.5,
            end: f64::from(i + 1) * 22.5,
            label: if i % 2 == 0 { "A" } else { "B" }.to_string(),
            energy: energies[i as usize],
            repeat: (i / 2) as u32,
            confidence: 0.8,
        })
        .collect();
    chart.lead = vec![
        LeadSpan {
            start: 0.0,
            end: 45.0,
            stream: Some("low".to_string()),
        },
        LeadSpan {
            start: 45.0,
            end: 90.0,
            stream: Some("harmonic".to_string()),
        },
    ];
    let frames = (duration / chart.curves.hop) as usize;
    let level = |i: usize| energies[(i * 4 / frames).min(3)];
    chart.curves.loudness = (0..frames).map(level).collect();
    chart.curves.brightness = vec![0.5; frames];
    chart.curves.percussive = (0..frames).map(|i| 0.3 + level(i) * 0.5).collect();
    chart.curves.beat_conf = vec![0.8; frames];
    chart.curves.feel = vec![4.0; frames];
    chart.curves.harmonic_change = vec![0.3; frames];
    chart.curves.note_density = vec![2.0; frames];
    chart.curves.swell = vec![0.0; frames];
    chart.curves.drum_weight = vec![1.0; frames];
    chart.drum_weight = 1.0;
    chart.lra = 6.0;
    chart
}

/// [`analyzer_chart`] as the visualizer reads it.
pub(crate) fn drum_chart() -> crate::Chart {
    crate::Chart::from_analysis(analyzer_chart())
}
