//! K-weighted loudness (stage 3 of the visualizer analysis work): the K-weighted mean square per
//! coarse frame, made as the samples stream in ([`KPower`], which `front` runs beside the other
//! stages), and from it the short-term loudness, the swell and the loudness range.
//!
//! K-weighting is the filter of ITU-R BS.1770-4: a high shelf and a high pass. The two biquads
//! are the coefficients of pyloudnorm's `DeMan` filter class, which re-derives them from the
//! analog prototype by the bilinear transform at any sample rate (here 22050 Hz). At this rate
//! the shelf is warped near the Nyquist frequency. The input is the mono mean of the channels
//! (`decode`), so an absolute LUFS here is not comparable with BS.1770's (which sums the
//! channels' powers); slopes and ranges do not depend on a constant offset.

use crate::front::{CFPS, CHOP, SR};
use crate::np::percentile;
use std::f64::consts::PI;

/// The high shelf's gain (dB), Q and corner frequency (Hz) of pyloudnorm's `DeMan` class.
pub const SHELF_GAIN_DB: f64 = 3.99984385397;
pub const SHELF_Q: f64 = 0.7071752369554193;
pub const SHELF_HZ: f64 = 1681.974450955532;
/// The exponent that sets the shelf's mid gain (`Vb = Vh ^ this`) in the `DeMan` design.
pub const SHELF_MID_EXPONENT: f64 = 0.499666774155;
/// The high pass's Q and corner frequency (Hz) of the `DeMan` class.
pub const HIGH_PASS_Q: f64 = 0.5003270373253953;
pub const HIGH_PASS_HZ: f64 = 38.13547087613982;
/// The offset of BS.1770's loudness: `L = -0.691 + 10 log10(mean square)`.
pub const LUFS_OFFSET: f64 = -0.691;
/// The short-term loudness's window (s), EBU Tech 3341.
pub const SHORT_TERM_S: f64 = 3.0;
/// The absolute gate (LUFS), EBU Tech 3342; a loudness below it is read as this.
pub const FLOOR_LUFS: f64 = -70.0;
/// The loudness range's relative gate (LU below the gated mean), EBU Tech 3342.
pub const LRA_RELATIVE_GATE_LU: f64 = -20.0;
/// The loudness range's percentiles, EBU Tech 3342.
pub const LRA_LOW_PERCENTILE: f64 = 10.0;
pub const LRA_HIGH_PERCENTILE: f64 = 95.0;

/// One biquad in transposed direct form II, `f64` state and arithmetic (as `scipy.signal.lfilter`).
#[derive(Clone)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// `high_shelf_DeMan` of pyloudnorm at `rate` Hz.
fn shelf(rate: f64) -> Biquad {
    let k = (PI * SHELF_HZ / rate).tan();
    let vh = 10f64.powf(SHELF_GAIN_DB / 20.0);
    let vb = vh.powf(SHELF_MID_EXPONENT);
    let a0 = 1.0 + k / SHELF_Q + k * k;
    Biquad {
        b: [
            (vh + vb * k / SHELF_Q + k * k) / a0,
            2.0 * (k * k - vh) / a0,
            (vh - vb * k / SHELF_Q + k * k) / a0,
        ],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / SHELF_Q + k * k) / a0],
        z: [0.0; 2],
    }
}

/// `high_pass_DeMan` of pyloudnorm at `rate` Hz.
fn high_pass(rate: f64) -> Biquad {
    let k = (PI * HIGH_PASS_HZ / rate).tan();
    let a0 = 1.0 + k / HIGH_PASS_Q + k * k;
    Biquad {
        b: [1.0, -2.0, 1.0],
        a: [
            2.0 * (k * k - 1.0) / a0,
            (1.0 - k / HIGH_PASS_Q + k * k) / a0,
        ],
        z: [0.0; 2],
    }
}

/// The K-weighting filter: the shelf, then the high pass.
#[derive(Clone)]
pub struct KWeighting {
    shelf: Biquad,
    high_pass: Biquad,
}

impl KWeighting {
    pub fn new(rate: f64) -> KWeighting {
        KWeighting {
            shelf: shelf(rate),
            high_pass: high_pass(rate),
        }
    }

    pub fn process(&mut self, x: f64) -> f64 {
        self.high_pass.process(self.shelf.process(x))
    }
}

/// The K-weighted mean square of each coarse frame, made as the samples come: frame `t` is the
/// mean over the samples within half a hop of its centre `t * CHOP` (the first frame has half a
/// hop of them, the last what is left). It lies inside the frame's own window, so no frame has
/// heard past a cut. The result does not depend on how the samples are cut into pushes.
pub struct KPower {
    filter: KWeighting,
    /// The index of the next sample, the frame it belongs to, and the sum and count so far.
    next: usize,
    frame: usize,
    sum: f64,
    count: usize,
    out: Vec<f64>,
}

impl Default for KPower {
    fn default() -> Self {
        Self::new()
    }
}

impl KPower {
    pub fn new() -> KPower {
        KPower {
            filter: KWeighting::new(SR as f64),
            next: 0,
            frame: 0,
            sum: 0.0,
            count: 0,
            out: Vec::new(),
        }
    }

    fn flush(&mut self) {
        if self.count > 0 {
            self.out.push(self.sum / self.count as f64);
        }
        self.sum = 0.0;
        self.count = 0;
    }

    /// The next samples of the song.
    pub fn push(&mut self, x: &[f32]) {
        for &s in x {
            let y = self.filter.process(f64::from(s));
            let frame = (self.next + CHOP / 2) / CHOP;
            if frame != self.frame {
                self.flush();
                self.frame = frame;
            }
            self.sum += y * y;
            self.count += 1;
            self.next += 1;
        }
    }

    /// The song is over: the mean squares of the first `frames` frames (the coarse frames of the
    /// song, `ceil((samples + 1) / CHOP)`; the samples can reach one frame past them, which is
    /// dropped, or stop short of them, which is padded with 0).
    pub fn finish(mut self, frames: usize) -> Vec<f64> {
        self.flush();
        self.out.resize(frames, 0.0);
        self.out
    }
}

/// A mean square as a loudness (LUFS), at least [`FLOOR_LUFS`].
pub fn lufs(mean_square: f64) -> f64 {
    if mean_square > 0.0 {
        (LUFS_OFFSET + 10.0 * mean_square.log10()).max(FLOOR_LUFS)
    } else {
        FLOOR_LUFS
    }
}

/// Half the short-term window in frames; the window holds `2 * half + 1` frames, centred.
fn half_window() -> usize {
    (SHORT_TERM_S / 2.0 * CFPS).round() as usize
}

/// The short-term loudness (LUFS) at each coarse frame, from the frames' K-weighted mean squares:
/// the mean square over the 3 s window centred on it, the part of the window outside the song
/// left out; floored at [`FLOOR_LUFS`].
pub fn short_term(k_power: &[f64]) -> Vec<f64> {
    let n = k_power.len();
    let half = half_window();
    let mut prefix = Vec::with_capacity(n + 1);
    prefix.push(0.0);
    for &p in k_power {
        prefix.push(prefix[prefix.len() - 1] + p);
    }
    (0..n)
        .map(|i| {
            let (lo, hi) = (i.saturating_sub(half), (i + half + 1).min(n));
            lufs((prefix[hi] - prefix[lo]) / (hi - lo) as f64)
        })
        .collect()
}

/// The swell (LU per second): the short-term loudness 1.5 s ahead minus that 1.5 s back, over the
/// time between them; 0 where either is outside the song or at the floor.
pub fn swell(short_term: &[f64]) -> Vec<f64> {
    let n = short_term.len();
    let d = half_window();
    let seconds = 2.0 * d as f64 / CFPS;
    (0..n)
        .map(|i| {
            if i < d || i + d >= n {
                return 0.0;
            }
            let (ahead, back) = (short_term[i + d], short_term[i - d]);
            if ahead <= FLOOR_LUFS || back <= FLOOR_LUFS {
                0.0
            } else {
                (ahead - back) / seconds
            }
        })
        .collect()
}

/// The loudness range (LU) of the short-term loudness `ls`: EBU Tech 3342. The values above the
/// absolute gate are kept, then those at most 20 LU below their power mean; the range is the 95th
/// percentile minus the 10th of what is left. 0 when nothing is left.
pub fn loudness_range(ls: &[f64]) -> f64 {
    let above: Vec<f64> = ls.iter().copied().filter(|&l| l > FLOOR_LUFS).collect();
    if above.is_empty() {
        return 0.0;
    }
    let power = above.iter().map(|l| 10f64.powf(l / 10.0)).sum::<f64>() / above.len() as f64;
    let gate = 10.0 * power.log10() + LRA_RELATIVE_GATE_LU;
    let kept: Vec<f64> = above.into_iter().filter(|&l| l >= gate).collect();
    (percentile(&kept, LRA_HIGH_PERCENTILE) - percentile(&kept, LRA_LOW_PERCENTILE)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn tone(hz: f64, amp: f64, seconds: f64) -> Vec<f32> {
        (0..(seconds * SR as f64) as usize)
            .map(|i| (amp * (TAU * hz * i as f64 / SR as f64).sin()) as f32)
            .collect()
    }

    fn power_of(x: &[f32]) -> f64 {
        let mut k = KPower::new();
        k.push(x);
        let p = k.finish((x.len() + 1).div_ceil(CHOP));
        // Skip the first second: the filters settle.
        let from = SR / CHOP;
        p[from..].iter().sum::<f64>() / (p.len() - from) as f64
    }

    #[test]
    fn k_weighting_has_its_known_gains() {
        // The curve of BS.1770: about -0.7 dB at 100 Hz of the shelf's gain missing, 0 dB near
        // 1 kHz (+0.7 dB), +4 dB at 10 kHz, and the high pass takes the bass off. Measured as the
        // gain of a sine in power, against the sine's own power amp^2/2.
        let gain_db = |hz: f64| 10.0 * (power_of(&tone(hz, 0.5, 4.0)) / 0.125).log10();
        let g1000 = gain_db(1000.0);
        assert!((g1000 - 0.7).abs() < 0.2, "1 kHz {g1000}");
        let g10000 = gain_db(10000.0);
        assert!((g10000 - 4.0).abs() < 1.0, "10 kHz {g10000}");
        let g20 = gain_db(20.0);
        assert!(g20 < -4.0, "20 Hz {g20}");
    }

    #[test]
    fn frames_do_not_depend_on_how_the_samples_are_pushed() {
        let x = tone(300.0, 0.3, 2.0);
        let frames = (x.len() + 1).div_ceil(CHOP);
        let mut whole = KPower::new();
        whole.push(&x);
        let whole = whole.finish(frames);
        for chunk in [1, 7, 551, 1102, 5000] {
            let mut k = KPower::new();
            x.chunks(chunk).for_each(|c| k.push(c));
            assert_eq!(k.finish(frames), whole, "chunk {chunk}");
        }
        assert_eq!(whole.len(), 41);
    }

    #[test]
    fn a_steady_tone_reads_its_own_level_and_no_swell() {
        let x = tone(1000.0, 0.5, 20.0);
        let mut k = KPower::new();
        k.push(&x);
        let ls = short_term(&k.finish(x.len() / CHOP + 1));
        // 0.5 amplitude: mean square 0.125, plus the shelf's 0.7 dB at 1 kHz.
        let mid = ls[ls.len() / 2];
        let want = LUFS_OFFSET + 10.0 * 0.125f64.log10() + 0.7;
        assert!((mid - want).abs() < 0.3, "{mid} against {want}");
        assert!(swell(&ls).iter().all(|s| s.abs() < 0.01));
        assert!(loudness_range(&ls) < 0.1);
    }

    #[test]
    fn silence_is_at_the_floor_with_no_swell_and_no_range() {
        let ls = short_term(&[0.0; 200]);
        assert!(ls.iter().all(|&l| l == FLOOR_LUFS));
        assert!(swell(&ls).iter().all(|&s| s == 0.0));
        assert_eq!(loudness_range(&ls), 0.0);
        assert!(short_term(&[]).is_empty() && swell(&[]).is_empty());
    }

    #[test]
    fn the_range_gates_a_quiet_tail() {
        // 10 s at -23 LUFS and 10 s at -60 LUFS: the quiet half is more than 20 LU under the
        // power mean of the two, so it is gated out and the range is 0.
        let mut ls = vec![-23.0; 200];
        ls.extend(vec![-60.0; 200]);
        assert!(loudness_range(&ls) < 1e-9);
        // At -40 it is inside the gate: the range is 17 LU between the 10th and 95th percentile.
        let mut ls = vec![-23.0; 200];
        ls.extend(vec![-40.0; 200]);
        assert!((loudness_range(&ls) - 17.0).abs() < 1e-9);
    }
}
