//! What `live_eval` and `rhythm_bench` share: dev tracks as the player's samples, and the frame
//! patterns the player's live path sees (Phase 5a, design §5.4 and §6.2).
//!
//! A track is decoded to 22,050 Hz mono (the analysis decoder), then resampled by linear
//! interpolation to the rate asked (44.1 or 48 kHz) and cut in frames of `1/fps` second. The
//! resampling is for load and for timing, not for fidelity: both tools only need samples of the
//! right rate and size. A pattern changes how the frames are cut:
//!
//! - `steady`: every frame holds `rate / fps` samples;
//! - `backlog`: one frame in 90 holds 0.6 s (more than the quarter second the scene keeps), as
//!   after a stall;
//! - `empty`: in each run of 90 frames, frames 41 to 43 hold nothing, as when the audio callback
//!   has not run.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use anyhow::{Context, Result};
use chart_analyzer::decode;
use fsio::FsIo;

/// The rate the analysis decoder gives.
pub const DECODED_RATE: u32 = 22_050;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    Steady,
    Backlog,
    Empty,
}

impl Pattern {
    pub fn name(self) -> &'static str {
        match self {
            Pattern::Steady => "steady",
            Pattern::Backlog => "backlog",
            Pattern::Empty => "empty",
        }
    }
}

/// One cell of a run: the rate, the frame rate and the pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    pub rate: u32,
    pub fps: u32,
    pub pattern: Pattern,
}

impl Setting {
    pub fn key(self) -> String {
        format!("{}hz_{}fps_{}", self.rate, self.fps, self.pattern.name())
    }
}

/// The settings of design §6.2: both rates at each frame rate, steady; and the backlog and the
/// empty-frame patterns at 44.1 kHz and 60 fps.
pub fn settings() -> Vec<Setting> {
    let mut all = vec![];
    for rate in [44_100, 48_000] {
        for fps in [20, 30, 60] {
            all.push(Setting {
                rate,
                fps,
                pattern: Pattern::Steady,
            });
        }
    }
    for pattern in [Pattern::Backlog, Pattern::Empty] {
        all.push(Setting {
            rate: 44_100,
            fps: 60,
            pattern,
        });
    }
    all
}

/// The track as mono samples at 22,050 Hz.
pub fn decode_track(path: &Path) -> Result<Vec<f32>> {
    let mut pcm = Vec::new();
    decode::decode_with(&FsIo::new(), path, &AtomicBool::new(false), &mut |s| {
        pcm.extend_from_slice(s)
    })
    .with_context(|| path.display().to_string())?;
    Ok(pcm)
}

/// `x` (at [`DECODED_RATE`]) at `rate` Hz by linear interpolation.
pub fn resample(x: &[f32], rate: u32) -> Vec<f32> {
    if rate == DECODED_RATE || x.is_empty() {
        return x.to_vec();
    }
    let step = f64::from(DECODED_RATE) / f64::from(rate);
    let n = (x.len() as f64 / step) as usize;
    (0..n)
        .map(|i| {
            let at = i as f64 * step;
            let k = at as usize;
            let frac = (at - k as f64) as f32;
            let a = x[k.min(x.len() - 1)];
            let b = x[(k + 1).min(x.len() - 1)];
            a + (b - a) * frac
        })
        .collect()
}

/// The frames of `len` samples as ranges, cut as `setting` says.
pub fn frames(len: usize, setting: Setting) -> Vec<std::ops::Range<usize>> {
    let per = (setting.rate / setting.fps) as usize;
    let mut out = vec![];
    let (mut at, mut step) = (0usize, 0usize);
    while at < len {
        let take = match (setting.pattern, step % 90) {
            (Pattern::Backlog, 40) => (f64::from(setting.rate) * 0.6) as usize,
            (Pattern::Empty, 41..=43) => 0,
            _ => per,
        }
        .min(len - at);
        out.push(at..at + take);
        at += take;
        step += 1;
    }
    out
}

/// The `q`-quantile (0 to 1) of `sorted` ascending, nearest rank.
pub fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_patterns_cover_the_samples_once() {
        for s in settings() {
            let r = frames(123_456, s);
            assert_eq!(r.first().map(|f| f.start), Some(0));
            assert_eq!(r.last().map(|f| f.end), Some(123_456));
            assert!(r.windows(2).all(|w| w[0].end == w[1].start), "{}", s.key());
        }
    }

    #[test]
    fn backlog_frames_pass_a_quarter_second_and_empty_frames_are_empty() {
        let n = 44_100 * 20;
        let backlog = frames(
            n,
            Setting {
                rate: 44_100,
                fps: 60,
                pattern: Pattern::Backlog,
            },
        );
        assert!(backlog.iter().any(|f| f.len() > 44_100 / 4));
        let empty = frames(
            n,
            Setting {
                rate: 44_100,
                fps: 60,
                pattern: Pattern::Empty,
            },
        );
        assert!(empty.iter().filter(|f| f.is_empty()).count() >= 5);
    }

    #[test]
    fn resampling_keeps_the_duration_and_a_ramp() {
        let x: Vec<f32> = (0..22_050).map(|i| i as f32).collect();
        let y = resample(&x, 44_100);
        assert!((y.len() as i64 - 44_100).abs() <= 1);
        assert_eq!(y[0], 0.0);
        assert!((y[2] - 1.0).abs() < 1e-3);
        assert_eq!(quantile(&[1.0, 2.0, 3.0, 4.0], 0.5), 2.0);
        assert_eq!(quantile(&[1.0, 2.0, 3.0, 4.0], 0.99), 4.0);
    }
}
