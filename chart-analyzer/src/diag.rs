//! Diagnostics: numbers measured beside an analysis, for the choices of the plan's stage 1
//! (the octave tie threshold and the reference of the within-band percussive share). Nothing in
//! the analysis reads them: [`crate::back::back_with_diag`] gives the same chart as
//! [`crate::back::back_with`].

use serde::Serialize;

use crate::chart::Chart;
use crate::front::{EPS32, FPS, Front};
use crate::np::{median, round_to};
use crate::params::Params;
use crate::tempo::OctaveEvidence;

/// The bands of the percussive streams, in the order of `Front`'s `share_*`: low, mid, high.
pub const BANDS: [&str; 3] = ["low", "mid", "high"];

/// The within-band percussive share `P_b / (P_b + H_b)` at the events of one stream, in each of
/// the three bands.
///
/// An event's frame is the fine frame it was picked at: its time `t` (rounded to 3 decimals)
/// times `FPS`, rounded to the nearest frame. `frame` is the share of that one frame; `window`
/// is the ratio of the sums of `P_b` and `H_b` over the frames a pick window (the stream's own
/// `pick_gaps`) either side of it. Both are rounded to 4 decimals.
#[derive(Clone, Debug, Default, Serialize)]
pub struct EventShares {
    pub events: usize,
    /// Per band: the share of every event, in the stream's event order.
    pub frame: [Vec<f64>; 3],
    pub window: [Vec<f64>; 3],
    /// The strength of every event, as the chart has it (2 decimals).
    pub strength: Vec<f64>,
    /// The median of the mid band's frame share over the frames within `REGION` seconds either
    /// side of the event (frames with sound only: `P + H >= EPS32`), 4 decimals; 0 when there
    /// are none.
    pub region_mid: Vec<f64>,
}

/// Half the length (s) of the region `region_mid` takes its median over.
pub const REGION: f64 = 8.0;

/// The share of each band over the whole song: the median over the fine frames whose
/// `P_b + H_b` is at least `EPS32` (the code's own epsilon; silent frames have no share), and how
/// many frames that left out.
#[derive(Clone, Debug, Default, Serialize)]
pub struct SongShares {
    pub median: [f64; 3],
    pub silent_frames: [usize; 3],
    pub frames: usize,
}

/// Everything the diagnostics measure.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Diagnostics {
    pub duration: f64,
    /// The octave evidence; `None` for a song too short to have a tempo.
    pub octave: Option<OctaveEvidence>,
    pub song: SongShares,
    /// The percussive streams' events (low, mid, high), each with the shares of all three bands.
    pub low: EventShares,
    pub mid: EventShares,
    pub high: EventShares,
    /// The same at the harmonic stream's events: what a phantom drum would read.
    pub harmonic: EventShares,
}

/// `(P_b, H_b)` per fine frame for band `b` (0 low, 1 mid, 2 high) of the first `nf` frames.
fn band(f: &Front, b: usize, nf: usize) -> (&[f64], &[f64]) {
    match b {
        0 => (&f.share_low[..nf], &f.h_low[..nf]),
        1 => (&f.share_mid[..nf], &f.h_mid[..nf]),
        _ => (&f.share_high[..nf], &f.h_high[..nf]),
    }
}

/// The share of a pair of energies, `f32` as the energies are.
fn share(p: f64, h: f64) -> f64 {
    let (p, h) = (p as f32, h as f32);
    f64::from(p / (p + h + EPS32))
}

fn song_shares(f: &Front, nf: usize) -> SongShares {
    let mut out = SongShares {
        frames: nf,
        ..SongShares::default()
    };
    for b in 0..3 {
        let (p, h) = band(f, b, nf);
        let shares: Vec<f64> = (0..nf)
            .filter(|&t| (p[t] as f32 + h[t] as f32) >= EPS32)
            .map(|t| share(p[t], h[t]))
            .collect();
        out.silent_frames[b] = nf - shares.len();
        out.median[b] = if shares.is_empty() {
            0.0
        } else {
            round_to(median(&shares), 4)
        };
    }
    out
}

/// The mid band's frame share, `None` where the frame has no sound (`P + H < EPS32`).
fn mid_shares(f: &Front, nf: usize) -> Vec<Option<f64>> {
    let (p, h) = band(f, 1, nf);
    (0..nf)
        .map(|t| ((p[t] as f32 + h[t] as f32) >= EPS32).then(|| share(p[t], h[t])))
        .collect()
}

/// The shares of the three bands at `events` (`[t, strength]`) with a pick window of `gap` s.
fn event_shares(f: &Front, nf: usize, events: &[[f64; 2]], gap: f64) -> EventShares {
    let mid = mid_shares(f, nf);
    let mut out = EventShares {
        events: events.len(),
        ..EventShares::default()
    };
    if nf == 0 {
        return out;
    }
    let w = 1.max((gap * FPS) as usize);
    let reach = (REGION * FPS) as usize;
    for &[t, strength] in events {
        let at = ((t * FPS).round() as usize).min(nf - 1);
        let near: Vec<f64> = mid[at.saturating_sub(reach)..(at + reach + 1).min(nf)]
            .iter()
            .flatten()
            .copied()
            .collect();
        out.strength.push(strength);
        out.region_mid.push(round_to(median(&near), 4));
    }
    for b in 0..3 {
        let (p, h) = band(f, b, nf);
        for &[t, _] in events {
            let at = ((t * FPS).round() as usize).min(nf - 1);
            out.frame[b].push(round_to(share(p[at], h[at]), 4));
            let (lo, hi) = (at.saturating_sub(w), (at + w + 1).min(nf));
            let (sp, sh) = (p[lo..hi].iter().sum::<f64>(), h[lo..hi].iter().sum::<f64>());
            out.window[b].push(round_to(share(sp, sh), 4));
        }
    }
    out
}

/// The diagnostics of the first `nf` fine frames of `f`, whose chart (with `octave` its tempo's
/// evidence) is `chart`.
pub fn diagnostics(
    f: &Front,
    nf: usize,
    chart: &Chart,
    octave: Option<OctaveEvidence>,
    params: &Params,
) -> Diagnostics {
    let s = &chart.streams;
    let gaps = &params.pick_gaps;
    Diagnostics {
        duration: chart.duration,
        octave,
        song: song_shares(f, nf),
        low: event_shares(f, nf, &s.low.events, gaps[0]),
        mid: event_shares(f, nf, &s.mid.events, gaps[1]),
        high: event_shares(f, nf, &s.high.events, gaps[2]),
        harmonic: event_shares(f, nf, &s.harmonic.events, gaps[3]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::back::{back_with, back_with_diag};
    use crate::front::{SR, front_with};
    use std::f32::consts::TAU;

    /// Clicks every half second on a steady tone, 20 s: it has a tempo and some events.
    fn song() -> Vec<f32> {
        (0..20 * SR)
            .map(|i| {
                let t = i as f32 / SR as f32;
                let tone = (TAU * 440.0 * t).sin() * 0.2;
                let click = if i % (SR / 2) < 60 { 0.8 } else { 0.0 };
                tone + click
            })
            .collect()
    }

    #[test]
    fn the_diagnostics_leave_the_chart_alone() {
        let p = Params::default();
        let f = front_with(&song(), &p);
        let plain = back_with(&f, None, &p);
        let (chart, d) = back_with_diag(&f, None, &p);
        assert_eq!(plain, chart);
        assert!(d.octave.is_some());
        assert_eq!(d.low.events, chart.streams.low.events.len());
        assert_eq!(d.low.strength.len(), d.low.events);
        assert_eq!(d.high.region_mid.len(), d.high.events);
        assert_eq!(
            d.harmonic.frame[0].len(),
            chart.streams.harmonic.events.len()
        );
        for e in [&d.low, &d.mid, &d.high, &d.harmonic] {
            for b in 0..3 {
                assert_eq!(e.frame[b].len(), e.events);
                assert_eq!(e.window[b].len(), e.events);
                assert!(
                    e.frame[b]
                        .iter()
                        .chain(&e.window[b])
                        .all(|s| (0.0..=1.0).contains(s))
                );
            }
        }
        assert!(d.song.median.iter().all(|s| (0.0..=1.0).contains(s)));
    }

    #[test]
    fn the_octave_evidence_names_the_neighbouring_octaves() {
        let p = Params::default();
        let f = front_with(&song(), &p);
        let (_, d) = back_with_diag(&f, None, &p);
        let o = d.octave.expect("a 20 s song has a tempo");
        assert_eq!(o.bpm.len(), o.total.len());
        if o.slow_valid {
            assert!((o.bpm[o.j_final] / o.bpm[o.j_slow] - 2.0).abs() < p.double_tolerance);
        }
        assert!((o.r_slow - o.total[o.j_slow] / o.total[o.j_final]).abs() < 1e-6);
        assert_eq!(o.j_flat, crate::np::argmax(&o.total));
    }

    #[test]
    fn a_short_song_has_no_octave_evidence() {
        let p = Params::default();
        let f = front_with(&song()[..SR], &p);
        let (_, d) = back_with_diag(&f, None, &p);
        assert!(d.octave.is_none());
    }
}
