//! The Fourier tempogram and the pulse of a song, for the diagnostics of stage 2 of the visualizer
//! analysis plan (plan-v4 section 4 stage 2 and 7.6). Nothing in the analysis reads them: they
//! are measured beside it, over today's onset strength, to find out what a per-passage pulse
//! would say before one is designed.
//!
//! - The **tempogram** (Grosche and Mueller 2011, "Extracting predominant local pulse information
//!   from music recordings", IEEE TASLP 19(6); librosa's `fourier_tempogram` for the conventions)
//!   is the magnitude of a windowed discrete Fourier transform of the onset strength, over the
//!   analyzer's tempo range on a grid of whole bpm. It is evaluated directly at those
//!   frequencies, with no FFT and no zero padding.
//! - The **pulse** of a frame is the share of the in-band magnitude that sits at the frame's
//!   predominant tempo (its strongest bin) and its harmonics (2 and 3 times the tempo, when they
//!   are in the band). A clean pulse train scores the same at 60 bpm (three harmonics in band) as
//!   at 150 bpm (one).
//!
//! Each frame is divided by its own total in-band magnitude and by nothing else, so a quiet
//! passage is as visible as a loud one.

use std::f64::consts::TAU;

use chart_analyzer::front::FPS;
use chart_analyzer::np::{hanning, mean};
use chart_analyzer::params::Params;

/// The tempo grid's step (bpm): whole bpm (plan-v4 7.6).
pub const BPM_STEP: f64 = 1.0;
/// How many multiples of the tempo, the tempo itself included, the pulse counts (plan-v4 7.6:
/// `w`, `2w` and `3w`).
pub const HARMONICS: usize = 3;
/// The half width of the neighbourhood the band variant of the pulse sums around each harmonic,
/// in frequency resolutions of the window: one resolution is `1 / tempo_win` Hz (7.5 bpm for 8 s),
/// the Rayleigh limit; the 3 dB width of the main lobe of a Hann window is 1.44 of them.
pub const LOBE_BINS: f64 = 1.0;
/// The relative width either side of a tempo, over which [`Tempogram::share_at`] takes the
/// strongest bin: 4 %, the tolerance of tempo accuracy 1 (Gouyon et al. 2006).
pub const TEMPO_TOLERANCE: f64 = 0.04;

/// The magnitude spectrum of the onset strength at every tempo of the grid, one row per frame.
pub struct Tempogram {
    /// The grid: `min_bpm` up to `max_bpm` in steps of [`BPM_STEP`].
    pub bpm: Vec<f64>,
    /// The frames' centre times (s).
    pub times: Vec<f64>,
    /// `share[frame][j]`: the magnitude at `bpm[j]` over the frame's total in-band magnitude
    /// (all zero for a frame with no energy).
    pub share: Vec<Vec<f64>>,
}

/// The pulse of every frame of a tempogram.
#[derive(Clone, Debug, Default)]
pub struct Pulse {
    pub times: Vec<f64>,
    /// The magnitude at the predominant tempo (the strongest bin) and at its multiples that are in
    /// the band, over the total in-band magnitude, each taken at its own grid point.
    pub pulse: Vec<f64>,
    /// The same with the magnitudes of the bins within [`LOBE_BINS`] either side of each of those
    /// tempi summed, so that a pulse is counted over the width its window smears it to.
    pub pulse_band: Vec<f64>,
    /// The predominant tempo (bpm) of each frame.
    pub predominant: Vec<f64>,
}

/// The tempogram of `odf` (the onset strength, `FPS` frames a second): Hann windows of
/// `tempo_win` seconds `tempo_step` seconds apart (the windows of the tempo estimate), the
/// window's mean taken off, the DFT at every whole bpm from `min_bpm` to `max_bpm`. Empty for a
/// song shorter than one window.
pub fn tempogram(odf: &[f64], p: &Params) -> Tempogram {
    let w = (p.tempo_win * FPS) as usize;
    let step = ((p.tempo_step * FPS) as usize).max(1);
    let n_bpm = ((p.max_bpm - p.min_bpm) / BPM_STEP).floor() as usize + 1;
    let bpm: Vec<f64> = (0..n_bpm)
        .map(|j| p.min_bpm + BPM_STEP * j as f64)
        .collect();
    let mut out = Tempogram {
        bpm: bpm.clone(),
        times: vec![],
        share: vec![],
    };
    if odf.len() < w || w < 2 {
        return out;
    }
    let win = hanning(w);
    // `cos`/`sin` of `2 pi f n / FPS` at every tempo and sample of a window.
    let (mut cos, mut sin) = (Vec::with_capacity(n_bpm * w), Vec::with_capacity(n_bpm * w));
    for &b in &bpm {
        let omega = TAU * b / 60.0 / FPS;
        for n in 0..w {
            let a = omega * n as f64;
            cos.push(a.cos());
            sin.push(a.sin());
        }
    }
    let mut x = vec![0.0; w];
    for s in (0..=(odf.len() - w)).step_by(step) {
        let seg = &odf[s..s + w];
        let m = mean(seg);
        for ((x, v), h) in x.iter_mut().zip(seg).zip(&win) {
            *x = (v - m) * h;
        }
        let mag: Vec<f64> = (0..n_bpm)
            .map(|j| {
                let (c, s) = (&cos[j * w..(j + 1) * w], &sin[j * w..(j + 1) * w]);
                let re: f64 = x.iter().zip(c).map(|(a, b)| a * b).sum();
                let im: f64 = x.iter().zip(s).map(|(a, b)| a * b).sum();
                re.hypot(im)
            })
            .collect();
        let total: f64 = mag.iter().sum();
        out.times.push((s as f64 + w as f64 / 2.0) / FPS);
        out.share.push(if total > 0.0 {
            mag.iter().map(|v| v / total).collect()
        } else {
            vec![0.0; n_bpm]
        });
    }
    out
}

impl Tempogram {
    /// The grid index of the tempo `b`, if it is on the grid.
    fn index(&self, b: f64) -> Option<usize> {
        let (lo, hi) = (*self.bpm.first()?, *self.bpm.last()?);
        let j = ((b - lo) / BPM_STEP).round();
        (j >= 0.0 && b >= lo - BPM_STEP / 2.0 && b <= hi + BPM_STEP / 2.0).then_some(j as usize)
    }

    /// The share of the in-band magnitude at the tempo `b`, summed over the frames: in each frame
    /// the strongest bin within [`TEMPO_TOLERANCE`] of `b`. `None` when `b` is outside the grid
    /// (the tempogram says nothing there). Divide by the number of frames for a mean.
    pub fn share_at(&self, b: f64) -> Option<f64> {
        self.index(b)?;
        let (first, last) = (*self.bpm.first()?, *self.bpm.last()?);
        let lo = ((b * (1.0 - TEMPO_TOLERANCE)).max(first) - first) / BPM_STEP;
        let hi = ((b * (1.0 + TEMPO_TOLERANCE)).min(last) - first) / BPM_STEP;
        let (lo, hi) = (lo.ceil() as usize, hi.floor() as usize);
        Some(
            self.share
                .iter()
                .map(|row| row[lo..=hi.max(lo)].iter().copied().fold(0.0, f64::max))
                .sum(),
        )
    }

    /// The pulse of every frame.
    pub fn pulse(&self, p: &Params) -> Pulse {
        let n = self.bpm.len();
        let lobe = (LOBE_BINS / p.tempo_win * 60.0 / BPM_STEP).round() as usize;
        let mut out = Pulse {
            times: self.times.clone(),
            ..Pulse::default()
        };
        for row in &self.share {
            let total: f64 = row.iter().sum();
            if total <= 0.0 {
                out.pulse.push(0.0);
                out.pulse_band.push(0.0);
                out.predominant.push(0.0);
                continue;
            }
            // The first of equal maxima, as `argmax` does.
            let j = row
                .iter()
                .enumerate()
                .fold(
                    (0, f64::NEG_INFINITY),
                    |a, (j, &v)| if v > a.1 { (j, v) } else { a },
                )
                .0;
            let ks: Vec<usize> = (1..=HARMONICS)
                .filter_map(|h| self.index(self.bpm[j] * h as f64))
                .collect();
            let at: f64 = ks.iter().map(|&k| row[k]).sum();
            let near: f64 = ks
                .iter()
                .map(|&k| {
                    row[k.saturating_sub(lobe)..=(k + lobe).min(n - 1)]
                        .iter()
                        .sum::<f64>()
                })
                .sum();
            out.pulse.push(at / total);
            out.pulse_band.push((near / total).min(1.0));
            out.predominant.push(self.bpm[j]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gaussian bumps (sigma 20 ms) `period` seconds apart: the shape of an onset strength.
    fn train(bpm: f64, secs: f64) -> Vec<f64> {
        let period = 60.0 / bpm;
        (0..(secs * FPS) as usize)
            .map(|i| {
                let t = i as f64 / FPS;
                let d = (t / period + 0.5).fract() - 0.5;
                (-0.5 * (d * period / 0.02).powi(2)).exp()
            })
            .collect()
    }

    fn mean_pulse(x: &[f64], which: fn(&Pulse) -> &Vec<f64>) -> f64 {
        let p = Params::default();
        let pulse = tempogram(x, &p).pulse(&p);
        mean(which(&pulse))
    }

    #[test]
    fn the_grid_is_whole_bpm_over_the_tempo_range() {
        let p = Params::default();
        let tg = tempogram(&train(100.0, 20.0), &p);
        assert_eq!(tg.bpm.first(), Some(&p.min_bpm));
        assert_eq!(tg.bpm.last(), Some(&p.max_bpm));
        assert_eq!(tg.bpm.len(), 171);
        // 20 s with an 8 s window a second apart: 13 windows, the first centred at 4 s.
        assert_eq!(tg.times.len(), 13);
        assert!((tg.times[0] - 4.0).abs() < 0.01);
        assert!(
            tg.share
                .iter()
                .all(|r| (r.iter().sum::<f64>() - 1.0).abs() < 1e-9)
        );
    }

    #[test]
    fn a_song_shorter_than_one_window_has_no_frames() {
        let p = Params::default();
        assert!(tempogram(&train(100.0, 5.0), &p).times.is_empty());
    }

    #[test]
    fn the_predominant_tempo_of_a_clean_pulse_is_its_tempo() {
        let p = Params::default();
        for bpm in [60.0, 75.0, 100.0, 150.0, 200.0] {
            let pulse = tempogram(&train(bpm, 30.0), &p).pulse(&p);
            // Within 4 %: the lobe of a harmonic just outside the band can pull the sum a few bpm.
            for &b in &pulse.predominant {
                assert!((b - bpm).abs() <= 0.04 * bpm, "{bpm}: {b}");
            }
        }
    }

    /// Plan-v4 7.6: a clean 60 bpm pulse and a clean 150 bpm pulse score the same.
    #[test]
    fn clean_pulses_at_60_and_150_bpm_score_the_same() {
        for which in [
            (|p: &Pulse| &p.pulse) as fn(&Pulse) -> &Vec<f64>,
            |p: &Pulse| &p.pulse_band,
        ] {
            let (slow, fast) = (
                mean_pulse(&train(60.0, 40.0), which),
                mean_pulse(&train(150.0, 40.0), which),
            );
            assert!(slow > 0.0 && fast > 0.0);
            assert!(
                (slow / fast - 1.0).abs() < 0.1,
                "60 bpm {slow}, 150 bpm {fast}"
            );
        }
    }

    #[test]
    fn noise_scores_far_below_a_pulse() {
        let mut state = 12345u32;
        let noise: Vec<f64> = (0..40 * 100)
            .map(|_| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                f64::from(state >> 8) / f64::from(1u32 << 24)
            })
            .collect();
        let pulse = mean_pulse(&train(100.0, 40.0), |p| &p.pulse_band);
        let hiss = mean_pulse(&noise, |p| &p.pulse_band);
        assert!(hiss < 0.6 * pulse, "{hiss} against {pulse}");
    }

    #[test]
    fn the_share_at_a_tempo_is_largest_at_the_right_octave() {
        let p = Params::default();
        let tg = tempogram(&train(100.0, 30.0), &p);
        let (at, half) = (tg.share_at(100.0).unwrap(), tg.share_at(50.0).unwrap());
        assert!(at > half, "{at} against {half}");
        // 260 bpm is out of the band: the tempogram says nothing.
        assert!(tg.share_at(260.0).is_none());
    }
}
