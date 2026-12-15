//! A real-time onset tracker, so that scenes can move with the music's drums and loudness: the
//! onsets of three drum-like bands and the loudness of the last second against the last twenty.
//!
//! The method is the textbook one (Müller, *Fundamentals of Music Processing*, ch. 6):
//!
//! 1. **Onsets.** A short-time spectrum every 10 ms, log-compressed. The positive change of each
//!    bin from two hops before, against the louder of its neighbours then (SuperFlux, Böck and
//!    Widmer 2013), summed over three bands: kick (30 to 160 Hz), snare and the rest (160 Hz to
//!    4 kHz) and hats (5 to 16 kHz). Each band is divided by its own running average, so a quiet
//!    track and a loud one look alike.
//! 2. **Energy.** The power of the last second against that of the last twenty.
//!
//! There is no tempo and no beat clock here. Production takes the beat only from the song's chart
//! ([`crate::chart::trusted_rhythm`]: without a chart the tempo, beat and confidence are 0), so a
//! tempo tracker would compute values that are always thrown away (Owner decision O6, 2026-12-14;
//! the record is `P5-PARAMS.md#o6`).
//!
//! Everything is driven by the samples pushed, not the wall clock, so it pauses with the music
//! and runs the same in tests.

use std::f32::consts::TAU;
use std::sync::Arc;

use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};

/// What the tracker knows at the last sample pushed.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rhythm {
    /// Beats per minute, 0 until a tempo is found. The tracker does not set it (0): the scenes' value
    /// is the chart's, put there by [`crate::chart::trusted_rhythm`].
    pub bpm: f64,
    /// Beats since the song started: whole beats counted, the fraction is the phase (0 on the
    /// beat). It only ever grows. Not set by the tracker (0); the chart's, as `bpm`.
    pub beat: f64,
    /// How sure the beat is, 0 to 1. Not set by the tracker (0); the chart's, as `bpm`.
    pub confidence: f64,
    /// Onsets of the three bands, 0 to 1: 1 on a hit as strong as the strongest of the last few
    /// seconds, decaying within about 0.1 s.
    pub kick: f64,
    pub snare: f64,
    pub hat: f64,
    /// Loudness of the last second against the last 20 seconds: about 1, more in a chorus or a
    /// drop, less in a break. 0 in silence.
    pub energy: f64,
}

/// Onset strengths per second.
const HOPS_PER_SECOND: f64 = 100.0;
/// The window of the spectrum, in seconds (rounded up to a power of two in samples).
const WINDOW_SECONDS: f64 = 0.02;
/// SuperFlux compares with the spectrum this many hops before.
const FLUX_LAG: usize = 2;
/// Band edges in Hz.
const BANDS: [(f64, f64); 3] = [(30.0, 160.0), (160.0, 4_000.0), (5_000.0, 16_000.0)];
/// `ln(1 + COMPRESSION * amplitude)`.
const COMPRESSION: f32 = 1_000.0;
/// Average flux per bin below which a band counts as silent rather than very soft.
const FLUX_FLOOR: f32 = 0.02;
/// Time constant of a band's running average flux, in seconds.
const FLUX_AVERAGE_SECONDS: f64 = 3.0;

/// Decay of the band onsets handed out, in seconds, and of their peak, which scales them.
const ONSET_DECAY_SECONDS: f64 = 0.06;
const PEAK_DECAY_SECONDS: f64 = 5.0;
/// The least peak, in units of the band's average flux: steady music does not make every
/// small change a full hit.
const MIN_PEAK: f32 = 3.0;
/// Time constants of the loudness averages, in seconds, and the power below which it is silent.
const ENERGY_SHORT_SECONDS: f64 = 1.0;
const ENERGY_LONG_SECONDS: f64 = 20.0;
const SILENT_POWER: f64 = 1e-7;

pub struct BeatTracker {
    sample_rate: u32,
    hop: usize,
    /// Hops per second (`sample_rate / hop`).
    rate: f64,

    // Spectrum
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    /// The last `window.len()` mono samples, oldest first at `ring_pos`.
    ring: Vec<f32>,
    ring_pos: usize,
    /// Samples since the last hop, and their power.
    pending: usize,
    pending_power: f64,
    frame: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    /// Log spectra of the last `FLUX_LAG + 1` hops, the newest at `spectra_pos`.
    spectra: Vec<Vec<f32>>,
    spectra_pos: usize,
    bins: [(usize, usize); 3],
    hops: u64,

    // Onsets
    flux_average: [f32; 3],
    /// The last few normalised fluxes of each band, for its local threshold.
    recent: [[f32; 8]; 3],
    peak: [f32; 3],
    onset: [f64; 3],

    // Loudness
    power_short: f64,
    power_long: f64,
}

impl BeatTracker {
    pub fn new(sample_rate: u32) -> Self {
        let sample_rate = sample_rate.max(8_000);
        let hop = (f64::from(sample_rate) / HOPS_PER_SECOND).round() as usize;
        let size = ((f64::from(sample_rate) * WINDOW_SECONDS) as usize).next_power_of_two();
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(size);
        let window = (0..size)
            .map(|i| {
                let x = TAU * i as f32 / size as f32;
                0.5 - 0.5 * x.cos()
            })
            .collect::<Vec<_>>();
        let bin_hz = f64::from(sample_rate) / size as f64;
        let nyquist_bin = size / 2;
        let bins = BANDS.map(|(lo, hi)| {
            let lo = ((lo / bin_hz).round() as usize).clamp(1, nyquist_bin);
            let hi = ((hi / bin_hz).round() as usize).clamp(lo + 1, nyquist_bin + 1);
            (lo, hi)
        });
        let rate = f64::from(sample_rate) / hop as f64;
        Self {
            sample_rate,
            hop,
            rate,
            spectrum: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            frame: vec![0.0; size],
            fft,
            ring: vec![0.0; size],
            ring_pos: 0,
            pending: 0,
            pending_power: 0.0,
            spectra: vec![vec![0.0; nyquist_bin + 1]; FLUX_LAG + 1],
            spectra_pos: 0,
            window,
            bins,
            hops: 0,
            flux_average: [0.0; 3],
            recent: [[0.0; 8]; 3],
            peak: [MIN_PEAK; 3],
            onset: [0.0; 3],
            power_short: 0.0,
            power_long: 0.0,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Feed interleaved samples.
    pub fn push(&mut self, interleaved: &[f32], channels: usize) {
        let channels = channels.max(1);
        for frame in interleaved.chunks_exact(channels) {
            let mono = frame.iter().sum::<f32>() / channels as f32;
            self.ring[self.ring_pos] = mono;
            self.ring_pos = (self.ring_pos + 1) % self.ring.len();
            self.pending += 1;
            self.pending_power += f64::from(mono * mono);
            if self.pending == self.hop {
                self.step();
            }
        }
    }

    /// The rhythm at the last sample pushed: the onsets and the energy; `bpm`, `beat` and
    /// `confidence` are 0 (see the head of the file).
    pub fn rhythm(&self) -> Rhythm {
        let energy = if self.power_long > SILENT_POWER {
            (self.power_short / self.power_long).sqrt().min(4.0)
        } else {
            0.0
        };
        Rhythm {
            kick: self.onset[0],
            snare: self.onset[1],
            hat: self.onset[2],
            energy,
            ..Rhythm::default()
        }
    }

    /// One hop: spectrum, onsets, loudness.
    fn step(&mut self) {
        let power = self.pending_power / self.pending as f64;
        self.pending = 0;
        self.pending_power = 0.0;
        self.hops += 1;
        let short = 1.0 / (ENERGY_SHORT_SECONDS * self.rate);
        let long = 1.0 / (ENERGY_LONG_SECONDS * self.rate);
        self.power_short += (power - self.power_short) * short;
        self.power_long = if self.power_long == 0.0 {
            power
        } else {
            self.power_long + (power - self.power_long) * long
        };

        let flux = self.flux();
        // The plain mean of everything so far until there is enough for the running average.
        let average = (1.0 / (FLUX_AVERAGE_SECONDS * self.rate)).max(1.0 / self.hops as f64) as f32;
        let onset_decay = (-1.0 / (ONSET_DECAY_SECONDS * self.rate)).exp();
        let peak_decay = (-1.0 / (PEAK_DECAY_SECONDS * self.rate)).exp() as f32;
        for (b, flux) in flux.into_iter().enumerate() {
            self.flux_average[b] += (flux - self.flux_average[b]) * average;
            let relative = flux / self.flux_average[b].max(FLUX_FLOOR);
            // A hit stands out from the band's last few hops.
            let recent = &mut self.recent[b];
            let local = recent.iter().sum::<f32>() / recent.len() as f32;
            recent.rotate_right(1);
            recent[0] = relative;
            let hit = (relative - local - 1.0).max(0.0);
            // The peak grows by at most double per hop, so that the first hits after silence do
            // not make the next seconds' look small.
            let peak = self.peak[b];
            self.peak[b] = (peak * peak_decay).max(hit.min(2.0 * peak)).max(MIN_PEAK);
            let level = f64::from((hit / self.peak[b]).min(1.0));
            self.onset[b] = (self.onset[b] * onset_decay).max(level);
        }
    }

    /// SuperFlux of each band: the average positive change per bin.
    fn flux(&mut self) -> [f32; 3] {
        let size = self.ring.len();
        for (i, (out, w)) in self.frame.iter_mut().zip(&self.window).enumerate() {
            *out = self.ring[(self.ring_pos + i) % size] * w;
        }
        if self
            .fft
            .process_with_scratch(&mut self.frame, &mut self.spectrum, &mut self.scratch)
            .is_err()
        {
            return [0.0; 3];
        }
        // Amplitude of a sine of the bin's frequency: |X| * 2 / sum(window) = |X| * 4 / size.
        let scale = 4.0 / size as f32;
        self.spectra_pos = (self.spectra_pos + 1) % self.spectra.len();
        let now = self.spectra_pos;
        let before = (now + 1) % self.spectra.len();
        for (y, x) in self.spectra[now].iter_mut().zip(&self.spectrum) {
            *y = (1.0 + COMPRESSION * x.norm() * scale).ln();
        }
        if self.hops <= FLUX_LAG as u64 {
            return [0.0; 3];
        }
        let (current, previous) = (&self.spectra[now], &self.spectra[before]);
        let last = previous.len() - 1;
        self.bins.map(|(lo, hi)| {
            let mut sum = 0.0;
            for k in lo..hi {
                let reference = previous[k - 1]
                    .max(previous[k])
                    .max(previous[(k + 1).min(last)]);
                sum += (current[k] - reference).max(0.0);
            }
            sum / (hi - lo) as f32
        })
    }

    /// Start over for another song at the same sample rate: the sample ring, the part of a hop
    /// pushed, the spectra, the flux averages, the peaks, the onsets and both power averages all go,
    /// so that the next samples give what a tracker made for them gives, bit for bit. The player
    /// does this when `playback.generation` changes (a new song); without it the 20 s power average
    /// and the band averages of the last song would still be about a third of the new song's after
    /// 20 s.
    pub fn restart(&mut self) {
        *self = Self::new(self.sample_rate);
    }
}

#[cfg(test)]
mod tests_support {

    use super::*;
    use std::f64::consts::TAU;

    pub const RATE: u32 = 44_100;
    /// Samples per push, a frame of video at 60 fps.
    pub const CHUNK: usize = 735;

    /// A kick drum: a falling sine with a click, `seconds` long, on the beats of `bpm(t)`.
    pub fn drums(seconds: f64, bpm: impl Fn(f64) -> f64, hats: bool) -> (Vec<f32>, Vec<f64>) {
        let total = (seconds * f64::from(RATE)) as usize;
        let mut out = vec![0.0f32; total];
        let mut beats = Vec::new();
        let mut t = 0.25;
        let mut seed = 1u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32 * 2.0 - 1.0
        };
        while t < seconds {
            beats.push(t);
            let period = 60.0 / bpm(t);
            let start = (t * f64::from(RATE)) as usize;
            for i in 0..(0.25 * f64::from(RATE)) as usize {
                if start + i >= total {
                    break;
                }
                let s = i as f64 / f64::from(RATE);
                let freq = 50.0 + 100.0 * (-s * 30.0).exp();
                let body = (TAU * freq * s).sin() * (-s * 12.0).exp();
                let click = f64::from(noise()) * (-s * 400.0).exp() * 0.3;
                out[start + i] += (0.6 * (body + click)) as f32;
            }
            if hats {
                let off = ((t + period / 2.0) * f64::from(RATE)) as usize;
                for i in 0..(0.05 * f64::from(RATE)) as usize {
                    if off + i < total {
                        let s = i as f32 / RATE as f32;
                        out[off + i] += noise() * (-s * 90.0).exp() * 0.15;
                    }
                }
            }
            t += period;
        }
        (out, beats)
    }

    /// Run `samples` through a tracker in video-frame chunks, returning the rhythm after each
    /// chunk with the time of its last sample.
    pub fn track(samples: &[f32]) -> Vec<(f64, Rhythm)> {
        let mut tracker = BeatTracker::new(RATE);
        let mut out = Vec::new();
        let mut done = 0;
        for chunk in samples.chunks(CHUNK) {
            tracker.push(chunk, 1);
            done += chunk.len();
            out.push((done as f64 / f64::from(RATE), tracker.rhythm()));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::BeatTracker;
    use super::tests_support::*;
    use std::f64::consts::TAU;

    /// What a tracker gives after each chunk, as bits: the onsets and the energy (the rest is 0).
    fn feed(tracker: &mut BeatTracker, samples: &[f32], sizes: &[usize]) -> Vec<[u64; 7]> {
        let mut out = Vec::new();
        let (mut at, mut i) = (0, 0);
        while at < samples.len() {
            let end = (at + sizes[i % sizes.len()]).min(samples.len());
            tracker.push(&samples[at..end], 1);
            at = end;
            i += 1;
            let r = tracker.rhythm();
            out.push([
                r.bpm.to_bits(),
                r.beat.to_bits(),
                r.confidence.to_bits(),
                r.kick.to_bits(),
                r.snare.to_bits(),
                r.hat.to_bits(),
                r.energy.to_bits(),
            ]);
        }
        out
    }

    /// A change of song at the same sample rate (`playback.generation`, `lib.rs`): after
    /// `restart` the second song's whole output is that of a tracker made for it, bit for bit,
    /// however the first ended: here in the middle of a hop, after empty frames, with a loud song
    /// behind a quiet one. Without the restart the 20 s power average of the first song is still
    /// there (the test says so, so that it can fail).
    #[test]
    fn a_new_song_at_the_same_rate_starts_the_tracker_over() {
        // Frames of different sizes, with empty ones: nothing lines up with a hop (441 samples).
        const SIZES: [usize; 8] = [735, 0, 1_100, 17, 735, 0, 0, 2_205];
        let (loud, _) = drums(12.0, |_| 128.0, true);
        let first = &loud[..12 * RATE as usize - 250];
        let (quiet, _) = drums(9.0, |_| 90.0, false);
        let second: Vec<f32> = quiet.iter().map(|x| x * 0.1).collect();

        let fresh = feed(&mut BeatTracker::new(RATE), &second, &SIZES);

        let mut played = BeatTracker::new(RATE);
        feed(&mut played, first, &SIZES);
        assert!(played.pending > 0, "the first song ends inside a hop");
        assert!(played.power_long > 0.0);
        played.restart();
        assert_eq!(feed(&mut played, &second, &SIZES), fresh);

        // A song that ends on an empty frame, and one restart after another.
        let mut again = BeatTracker::new(RATE);
        feed(&mut again, first, &SIZES);
        again.push(&[], 1);
        again.restart();
        again.restart();
        assert_eq!(feed(&mut again, &second, &SIZES), fresh);

        // The restart is what makes it so: the same samples after no restart are not B's.
        let mut stale = BeatTracker::new(RATE);
        feed(&mut stale, first, &SIZES);
        assert_ne!(feed(&mut stale, &second, &SIZES), fresh);
    }

    /// The tracker gives onsets and energy and nothing of a tempo: `bpm`, `beat` and `confidence`
    /// are 0 on any input (the scenes' values are the chart's, `trusted_rhythm`), and the onsets and
    /// the energy are there.
    #[test]
    fn the_tracker_has_onsets_and_energy_and_no_tempo() {
        let (samples, _) = drums(10.0, |_| 120.0, true);
        let run = track(&samples);
        for (_, r) in &run {
            assert_eq!(
                [r.bpm.to_bits(), r.beat.to_bits(), r.confidence.to_bits()],
                [0.0f64.to_bits(); 3],
                "{r:?}"
            );
        }
        assert!(run.iter().any(|(_, r)| r.kick > 0.5 && r.energy > 0.0));
    }

    #[test]
    fn is_silent_on_silence_and_steady_on_noise() {
        let silence = vec![0.0f32; 10 * RATE as usize];
        let (_, last) = *track(&silence).last().unwrap();
        assert_eq!(
            [last.kick, last.snare, last.hat, last.energy],
            [0.0, 0.0, 0.0, 0.0]
        );

        let mut seed = 7u32;
        let noise: Vec<f32> = (0..10 * RATE as usize)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((seed >> 8) as f32 / (1 << 24) as f32 * 2.0 - 1.0) * 0.3
            })
            .collect();
        let (_, last) = *track(&noise).last().unwrap();
        assert!((last.energy - 1.0).abs() < 0.2, "{last:?}");
    }

    #[test]
    fn kicks_show_on_the_kick_band() {
        let (samples, beats) = drums(6.0, |_| 120.0, false);
        let run = track(&samples);
        // Right after a kick (two or three frames on, the window being 23 ms) the kick band is up.
        for &b in beats.iter().filter(|&&b| b > 2.0 && b < 5.5) {
            let (_, r) = run.iter().find(|(t, _)| *t > b + 0.04).unwrap();
            assert!(r.kick > 0.5, "kick at {b:.2}: {r:?}");
        }
        let (_, between) = run.iter().find(|(t, _)| *t > beats[6] + 0.3).unwrap();
        assert!(between.kick < 0.1, "{between:?}");
    }

    /// `SILENT_POWER` decides the energy where a song comes out of digital silence: the tracker's
    /// `energy` is 0 while the long power average is under it and `sqrt(short / long)` (at most
    /// 4) once it is over, so the series steps from exactly 0 to a positive value at the hop
    /// where the average crosses it: by about 0.2 in a 6 s fade-in and about 0.1 in a song that
    /// starts at once (the energy of a steady song is about 1). The threshold changes the live output on normal audio, so it is not
    /// a guard: the row is `none (no truth: silence)`.
    #[test]
    fn silent_power_decides_the_energy_at_a_fade_in() {
        let run = |fade: f64| {
            let mut tracker = BeatTracker::new(44_100);
            let mut energy = vec![];
            for second in 0..8 {
                for chunk in 0..100 {
                    let t0 = f64::from(second) + f64::from(chunk) / 100.0;
                    let gain = if fade > 0.0 {
                        ((t0 - 1.0) / fade).clamp(0.0, 1.0)
                    } else {
                        f64::from(u8::from(t0 >= 1.0))
                    };
                    let block: Vec<f32> = (0..441)
                        .map(|i| {
                            let t = t0 + f64::from(i) / 44_100.0;
                            (gain * 0.5 * (TAU * 220.0 * t).sin()) as f32
                        })
                        .collect();
                    tracker.push(&block, 1);
                    energy.push(tracker.rhythm().energy);
                }
            }
            assert!(energy[..100].iter().all(|&e| e == 0.0), "digital silence");
            energy
                .windows(2)
                .map(|w| w[1] - w[0])
                .fold(0.0f64, f64::max)
        };
        let slow = run(6.0);
        assert!(
            slow > 0.1,
            "SILENT_POWER: the energy steps by {slow} in a fade-in"
        );
        let sudden = run(0.0);
        assert!(
            sudden > 0.05,
            "SILENT_POWER: the energy steps by {sudden} at once"
        );
    }
}
