//! The beat-free curves of the chart (stage 3 of the visualizer analysis work): the harmonic
//! change and the note density. They do not depend on a beat, so they work for music without one.
//! (The swell and the loudness range are in `loudness`, the per-frame drum weight in `drum`.)
//! All are on the coarse grid of `curves.hop`, and every value is finite.

use std::f64::consts::PI;

use crate::drum::merge_events;
use crate::front::{CFPS, CHOP, EPS32, SR};
use crate::ndimage::gaussian_filter1d;

/// The radii of the three circles of the tonal centroid (fifths, minor thirds, major thirds):
/// Harte, Sandler and Gasser 2006, section 3.1.
pub const TONAL_RADII: [f64; 3] = [1.0, 1.0, 0.5];
/// The angles per pitch class of the same three circles: 7π/6, 3π/2 and 2π/3 (equation 3).
pub const TONAL_ANGLES: [f64; 3] = [7.0 * PI / 6.0, 3.0 * PI / 2.0, 2.0 * PI / 3.0];
/// The σ of the Gaussian that smooths the tonal centroid, in the paper's frames (section 3.2).
pub const HCDF_SIGMA_FRAMES: f64 = 8.0;
/// The paper's frame length (s): a 743 ms constant-Q window overlapped by 7/8, "an effective
/// frame length of 93 ms" (section 3). It converts the σ to seconds.
pub const HCDF_FRAME_S: f64 = 0.093;
/// The window (s) the note density counts events over: the short-term window of EBU Tech 3341,
/// so that all three curves share one time scale.
pub const NOTE_WINDOW_S: f64 = 3.0;
/// Events of the harmonic and mid streams closer than this (s) are one (the evaluation's merge).
pub const NOTE_MERGE_S: f64 = 0.03;

/// The tonal centroid (Harte et al. 2006, equation 1) of a chroma vector: the vector over its L1
/// norm, mapped to the six dimensions. 0 where the chroma is empty.
fn tonal_centroid(chroma: &[f64; 12]) -> [f64; 6] {
    let norm: f64 = chroma.iter().map(|v| v.abs()).sum();
    let mut zeta = [0.0; 6];
    if norm < f64::from(EPS32) {
        return zeta;
    }
    for (l, &c) in chroma.iter().enumerate() {
        for k in 0..3 {
            let angle = l as f64 * TONAL_ANGLES[k];
            zeta[2 * k] += TONAL_RADII[k] * angle.sin() * c / norm;
            zeta[2 * k + 1] += TONAL_RADII[k] * angle.cos() * c / norm;
        }
    }
    zeta
}

/// The harmonic change detection function (Harte et al. 2006): the tonal centroid of each coarse
/// chroma frame, each of its six dimensions smoothed by a Gaussian of the paper's σ (8 frames of
/// 93 ms, so 0.744 s), then the Euclidean distance between the frames either side of each frame
/// per second (equation 4, over the time between them, so that it does not depend on the hop). At
/// the two ends the neighbour is the frame itself. The chroma is the front end's: of the full
/// mix, log-compressed and L2-normalised.
pub fn harmonic_change(chroma: &[[f64; 12]]) -> Vec<f64> {
    let n = chroma.len();
    let zeta: Vec<[f64; 6]> = chroma.iter().map(tonal_centroid).collect();
    let sigma = HCDF_SIGMA_FRAMES * HCDF_FRAME_S * CFPS;
    let smooth: Vec<Vec<f64>> = (0..6)
        .map(|d| {
            let dim: Vec<f64> = zeta.iter().map(|z| z[d]).collect();
            gaussian_filter1d(&dim, sigma)
        })
        .collect();
    let hop = CHOP as f64 / SR as f64;
    (0..n)
        .map(|i| {
            let (lo, hi) = (i.saturating_sub(1), (i + 1).min(n - 1));
            if hi == lo {
                return 0.0;
            }
            let d2: f64 = smooth.iter().map(|s| (s[hi] - s[lo]).powi(2)).sum();
            d2.sqrt() / ((hi - lo) as f64 * hop)
        })
        .collect()
}

/// The note density (events per second) at each of `n` coarse frames: the `harmonic` and `mid`
/// events (`[t, strength]`, sorted), merged within [`NOTE_MERGE_S`], counted over the window of
/// [`NOTE_WINDOW_S`] centred on the frame and divided by the part of the window inside the song
/// (`duration` s). On a song with drums the mid events are drum hits too, so it counts note and
/// mid-percussive activity.
pub fn note_density(harmonic: &[[f64; 2]], mid: &[[f64; 2]], n: usize, duration: f64) -> Vec<f64> {
    let mut all: Vec<[f64; 2]> = harmonic.iter().chain(mid).copied().collect();
    all.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let times: Vec<f64> = merge_events(&all, NOTE_MERGE_S)
        .iter()
        .map(|e| e[0])
        .collect();
    let half = NOTE_WINDOW_S / 2.0;
    (0..n)
        .map(|i| {
            let t = i as f64 / CFPS;
            let (lo, hi) = ((t - half).max(0.0), (t + half).min(duration));
            if hi <= lo {
                return 0.0;
            }
            let count = times.partition_point(|&e| e <= hi) - times.partition_point(|&e| e < lo);
            count as f64 / (hi - lo)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pitch(classes: &[usize]) -> [f64; 12] {
        let mut c = [0.0; 12];
        classes.iter().for_each(|&k| c[k] = 1.0);
        c
    }

    #[test]
    fn the_centroid_of_a_fifth_is_nearer_than_that_of_a_tritone() {
        // C and G are a fifth apart, C and F# a tritone: the fifth's two centroids are closer.
        let d = |a: usize, b: usize| {
            let (x, y) = (tonal_centroid(&pitch(&[a])), tonal_centroid(&pitch(&[b])));
            x.iter()
                .zip(&y)
                .map(|(p, q)| (p - q).powi(2))
                .sum::<f64>()
                .sqrt()
        };
        assert!(d(0, 7) < d(0, 4) && d(0, 4) < d(0, 3) && d(0, 3) < d(0, 6));
    }

    #[test]
    fn an_empty_chroma_has_a_zero_centroid() {
        assert_eq!(tonal_centroid(&[0.0; 12]), [0.0; 6]);
        assert!(harmonic_change(&[[0.0; 12]; 50]).iter().all(|&v| v == 0.0));
        assert!(harmonic_change(&[]).is_empty());
        assert_eq!(harmonic_change(&[pitch(&[0])]), vec![0.0]);
    }

    #[test]
    fn a_chord_change_peaks_at_the_change() {
        let mut chroma = vec![pitch(&[0, 4, 7]); 200];
        chroma.extend(vec![pitch(&[5, 9, 0]); 200]);
        let xi = harmonic_change(&chroma);
        let top = (0..xi.len())
            .max_by(|&a, &b| xi[a].total_cmp(&xi[b]))
            .unwrap();
        assert!((top as i64 - 200).abs() <= 1, "peak at {top}");
        assert!(xi[50] < 1e-6 && xi[350] < 1e-6);
    }

    #[test]
    fn the_density_counts_the_window_inside_the_song() {
        // 2 events a second for 10 s: the density reads 2 everywhere, the ends too.
        let events: Vec<[f64; 2]> = (0..20).map(|k| [0.25 + 0.5 * k as f64, 1.0]).collect();
        let d = note_density(&events, &[], 200, 10.0);
        for (i, v) in d.iter().enumerate() {
            assert!((v - 2.0).abs() <= 0.7, "frame {i}: {v}");
        }
        let mean = d.iter().sum::<f64>() / d.len() as f64;
        assert!((mean - 2.0).abs() < 0.05, "{mean}");
        // The same events in both streams, 20 ms apart, are counted once.
        let twin: Vec<[f64; 2]> = events.iter().map(|e| [e[0] + 0.02, 1.0]).collect();
        let twinned = note_density(&events, &twin, 200, 10.0);
        let mean_twin = twinned.iter().sum::<f64>() / twinned.len() as f64;
        assert!((mean_twin - mean).abs() < 0.02, "{mean_twin}");
        assert!(note_density(&[], &[], 10, 5.0).iter().all(|&v| v == 0.0));
    }
}
