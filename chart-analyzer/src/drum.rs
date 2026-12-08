//! How much a song sounds like it has drums: the song's drum weight `w_song`, 0 to 1, that the
//! analysis gives the percussive streams (stage 1 of the visualizer analysis work).
//!
//! The measure is the median, over the events of one stream, of the share of the percussive part
//! in the mid band, taken over the frames around the event. `Params::drum_stream` says which
//! stream: the low one (measure (iii) of the stage-1 data) or the mid one (measure (i)). With
//! drums, the low hits come with snares and hats in the mid band, and the share is high; with a
//! piano or a pad, a "low hit" is a bass note and the mid band around it is harmonic. The song's
//! measure is mapped to a weight with a ramp from `drum_a` to `drum_b` (see [`Params`]); where
//! they are equal, the ramp is a step at `drum_b`.
//!
//! This is not plan-v4 §7.3's definition (a per-event share against a reference): it is one
//! number for the song. It is computed on the stream's events as they are picked, before the
//! drum weight is applied to them.

use crate::front::{FPS, Front};
use crate::np::{median, round_to};
use crate::params::Params;

/// The band of the share the measure reads: the mid band (0 is low, 1 mid, 2 high).
pub const MEASURE_BAND: usize = 1;

/// The shares of the percussive part in the three bands, `(P, H)` per fine frame, of the first
/// `nf` frames: band 0 low, 1 mid, 2 high.
pub fn band(f: &Front, b: usize, nf: usize) -> (&[f64], &[f64]) {
    match b {
        0 => (&f.share_low[..nf], &f.h_low[..nf]),
        1 => (&f.share_mid[..nf], &f.h_mid[..nf]),
        _ => (&f.share_high[..nf], &f.h_high[..nf]),
    }
}

/// The share of a pair of energies, `f32` as the energies are.
pub fn share(p: f64, h: f64) -> f64 {
    let (p, h) = (p as f32, h as f32);
    f64::from(p / (p + h + crate::front::EPS32))
}

/// The frame of an event at time `t`: its time times `FPS`, rounded to the nearest frame.
pub fn event_frame(t: f64, nf: usize) -> usize {
    ((t * FPS).round() as usize).min(nf.saturating_sub(1))
}

/// For each of `events` (`[t, strength]`), the share of band `b` over the frames `gap` seconds
/// either side of it (the ratio of the sums of `P_b` and `H_b`), rounded to 4 decimals. Empty
/// when there are no frames.
pub fn window_shares(f: &Front, nf: usize, b: usize, events: &[[f64; 2]], gap: f64) -> Vec<f64> {
    if nf == 0 {
        return vec![];
    }
    let w = 1.max((gap * FPS) as usize);
    let (p, h) = band(f, b, nf);
    events
        .iter()
        .map(|&[t, _]| {
            let at = event_frame(t, nf);
            let (lo, hi) = (at.saturating_sub(w), (at + w + 1).min(nf));
            let (sp, sh) = (p[lo..hi].iter().sum::<f64>(), h[lo..hi].iter().sum::<f64>());
            round_to(share(sp, sh), 4)
        })
        .collect()
}

/// The song's measure `m`: the median of the mid band's windowed share at the `events` of one
/// stream, 0 with no events. `gap` is that stream's pick gap.
pub fn song_measure(f: &Front, nf: usize, events: &[[f64; 2]], gap: f64) -> f64 {
    let shares = window_shares(f, nf, MEASURE_BAND, events, gap);
    if shares.is_empty() {
        0.0
    } else {
        median(&shares)
    }
}

/// The ramp from a song's measure `m` to its drum weight: 0 up to `drum_a`, 1 from `drum_b`. With
/// `drum_a == drum_b` it is a step: 1 from `drum_b`, 0 below.
pub fn drum_weight(m: f64, p: &Params) -> f64 {
    if p.drum_a >= p.drum_b {
        return if m >= p.drum_b { 1.0 } else { 0.0 };
    }
    ((m - p.drum_a) / (p.drum_b - p.drum_a)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ramp_ends_are_right() {
        let p = Params::default();
        assert_eq!(drum_weight(0.0, &p), 0.0);
        assert_eq!(drum_weight(p.drum_a, &p), 0.0);
        assert_eq!(drum_weight(p.drum_b, &p), 1.0);
        assert_eq!(drum_weight(0.9, &p), 1.0);
        let mid = drum_weight((p.drum_a + p.drum_b) / 2.0, &p);
        assert!((mid - 0.5).abs() < 1e-12, "{mid}");
    }

    #[test]
    fn equal_ends_make_a_step_at_b() {
        let p = Params {
            drum_a: 0.05,
            drum_b: 0.05,
            ..Params::default()
        };
        assert_eq!(drum_weight(0.0, &p), 0.0);
        assert_eq!(drum_weight(0.0499, &p), 0.0);
        assert_eq!(drum_weight(0.05, &p), 1.0);
        assert_eq!(drum_weight(0.3, &p), 1.0);
    }
}
