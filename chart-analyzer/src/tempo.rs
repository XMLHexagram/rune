//! Tempo and beats, ported from the "tempo", "how fast it sounds" and "beats" sections of
//! the prototype: the autocorrelation of the onset strength over 8 s windows, scored with the
//! lag's multiples and a prior; how fast the music sounds; the tempo path through the song
//! (Viterbi); and the beats by dynamic programming (Ellis 2007).

use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::collections::HashMap;
use std::mem;
use std::sync::{Arc, OnceLock, RwLock};

use crate::front::{EPS, FPS};
use crate::np::{argmax, argmin, hanning, mean, round_half_even, std};
use crate::params::Params;

/// The windows of `window_acfs`: the normalised autocorrelation of each, its centre time and its
/// activity (the standard deviation of the onset strength in it).
pub struct Windows {
    pub acfs: Vec<Vec<f64>>,
    pub centers: Vec<f64>,
    pub act: Vec<f64>,
}

/// The number of samples in the tempo window.
pub fn tempo_window(p: &Params) -> usize {
    (p.tempo_win * FPS) as usize
}

type RealFftForward = Arc<dyn RealToComplex<f64>>;
type RealFftPair = (RealFftForward, Arc<dyn ComplexToReal<f64>>);

fn cached_r2c_plan(n: usize) -> RealFftForward {
    static PLANS: OnceLock<RwLock<HashMap<usize, RealFftForward>>> = OnceLock::new();
    let cache = PLANS.get_or_init(|| RwLock::new(HashMap::new()));
    if let Some(plan) = cache.read().unwrap().get(&n) {
        return Arc::clone(plan);
    }
    let plan = RealFftPlanner::<f64>::new().plan_fft_forward(n);
    let mut guard = cache.write().unwrap();
    Arc::clone(guard.entry(n).or_insert(plan))
}

fn cached_acf_plans(n: usize) -> RealFftPair {
    static PLANS: OnceLock<RwLock<HashMap<usize, RealFftPair>>> = OnceLock::new();
    let cache = PLANS.get_or_init(|| RwLock::new(HashMap::new()));
    if let Some((fwd, inv)) = cache.read().unwrap().get(&n) {
        return (Arc::clone(fwd), Arc::clone(inv));
    }
    let mut planner = RealFftPlanner::<f64>::new();
    let pair = (planner.plan_fft_forward(n), planner.plan_fft_inverse(n));
    let mut guard = cache.write().unwrap();
    let entry = guard.entry(n).or_insert(pair);
    (Arc::clone(&entry.0), Arc::clone(&entry.1))
}

/// `window_acfs(odf)`: the autocorrelation of the onset strength over 8 s windows a second
/// apart, up to four beats of the slowest tempo.
pub fn window_acfs(odf: &[f64], p: &Params) -> Windows {
    let (w, step) = (tempo_window(p), (p.tempo_step * FPS) as usize);
    let max_lag = (4.0 * 60.0 / p.min_bpm * FPS) as usize + 4;
    let mut out = Windows {
        acfs: vec![],
        centers: vec![],
        act: vec![],
    };
    let mut cached_n = 0usize;
    let mut cached_plans: Option<RealFftPair> = None;
    let mut input = Vec::new();
    let mut spectrum = Vec::new();
    let mut power = Vec::new();
    let mut ac = Vec::new();
    let mut fwd_scratch = Vec::new();
    let mut inv_scratch = Vec::new();
    let last_start = odf.len().saturating_sub(w) + 1;
    for s in (0..last_start.max(1)).step_by(step) {
        let seg = &odf[s..(s + w).min(odf.len())];
        let m = mean(seg);
        let n = 2 * seg.len();
        if n != cached_n || cached_plans.is_none() {
            let (fwd, inv) = cached_acf_plans(n);
            spectrum.resize(fwd.complex_len(), Complex::new(0.0, 0.0));
            power.resize(fwd.complex_len(), Complex::new(0.0, 0.0));
            fwd_scratch.resize(fwd.get_scratch_len(), Complex::new(0.0, 0.0));
            inv_scratch.resize(inv.get_scratch_len(), Complex::new(0.0, 0.0));
            cached_plans = Some((fwd, inv));
            cached_n = n;
        }
        let (forward, inverse) = cached_plans.as_ref().unwrap();
        input.clear();
        input.extend(seg.iter().map(|v| v - m));
        input.resize(n, 0.0);
        let act = std(&input[..seg.len()]);
        forward
            .process_with_scratch(&mut input, &mut spectrum, &mut fwd_scratch)
            .unwrap_or_default();
        // The power spectrum, whose inverse is the autocorrelation.
        for (dst, c) in power.iter_mut().zip(&spectrum) {
            *dst = Complex::new(c.norm_sqr(), 0.0);
        }
        ac.resize(n, 0.0);
        inverse
            .process_with_scratch(&mut power, &mut ac, &mut inv_scratch)
            .unwrap_or_default();
        // Divided, not multiplied by `1 / n`: the modern tempo keeps its numbers to the last bit.
        ac.iter_mut().for_each(|v| *v /= n as f64);
        let acf_len = max_lag + 1;
        let zero = ac.first().copied().unwrap_or(0.0);
        let mut row = vec![0.0; acf_len];
        if zero > EPS {
            let denom = zero + EPS;
            for (dst, &v) in row.iter_mut().zip(&ac) {
                *dst = v / denom;
            }
        }
        out.acfs.push(row);
        out.centers.push((s as f64 + seg.len() as f64 / 2.0) / FPS);
        out.act.push(act);
    }
    out
}

/// The lags (in frames) the tempo is searched over.
fn tempo_lags(p: &Params) -> Vec<usize> {
    ((60.0 / p.max_bpm * FPS) as usize..=(60.0 / p.min_bpm * FPS) as usize).collect()
}

/// `tempo_scores(acfs)`: for every window and every lag, the autocorrelation at the lag and its
/// multiples, each the strongest within a few frames (the longer the multiple the wider). The
/// lags are returned with the scores.
pub fn tempo_scores(acfs: &[Vec<f64>], p: &Params) -> (Vec<usize>, Vec<Vec<f64>>) {
    let lags = tempo_lags(p);
    let mut out = vec![vec![0.0; lags.len()]; acfs.len()];
    for &(m, wgt) in &p.multiples {
        let s = if m > 1.0 {
            (0.5 * (m - 1.0)) as usize
        } else {
            0
        };
        for (j, &lag) in lags.iter().enumerate() {
            let c = round_half_even(m * lag as f64) as usize;
            for (row, acf) in out.iter_mut().zip(acfs) {
                let window = &acf[c.saturating_sub(s)..(c + s + 1).min(acf.len())];
                row[j] += wgt * window.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            }
        }
    }
    (lags, out)
}

/// How fast the music sounds per window, the windows' centres and their activity.
pub struct Feel {
    pub values: Vec<f64>,
    pub centers: Vec<f64>,
    pub act: Vec<f64>,
}

/// `feel(flux)`. How fast the music sounds, every `feel_step` seconds: the log-frequency
/// centroid (Hz) of the modulation spectrum (0.5 to 12 Hz) of the spectrum's raw change over
/// `feel_win` seconds. Sparse, slow music changes once or twice a second, dense fast music five
/// to seven times; unlike a tempo it has no octave to get wrong. Measured on the songs of the
/// visualizer's playlist: ballads and classical 3 to 4, pop about 5.3, drum and bass, dubstep,
/// hardcore and metal 6 to 7.4.
pub fn feel(flux: &[f64], p: &Params) -> Feel {
    let w = (p.feel_win * FPS) as usize;
    let step = (p.feel_step * FPS) as usize;
    // np.fft.rfftfreq(w, 1 / FPS)
    let val = 1.0 / (w as f64 * (1.0 / FPS));
    let freqs: Vec<(usize, f64)> = (0..=w / 2)
        .map(|k| (k, k as f64 * val))
        .filter(|&(_, f)| f >= p.feel_band.0 && f <= p.feel_band.1)
        .collect();
    let win = hanning(w);
    let fft = cached_r2c_plan(w);
    let mut seg = Vec::with_capacity(w);
    let mut input = vec![0.0; w];
    let mut spectrum = fft.make_output_vec();
    let mut scratch = fft.make_scratch_vec();
    let mut out = Feel {
        values: vec![],
        centers: vec![],
        act: vec![],
    };
    for s0 in (0..(flux.len().saturating_sub(w) + 1).max(1)).step_by(step) {
        seg.clear();
        seg.extend_from_slice(&flux[s0..(s0 + w).min(flux.len())]);
        seg.resize(w, 0.0);
        let m = mean(&seg);
        seg.iter_mut()
            .zip(&win)
            .for_each(|(v, h)| *v = (*v - m) * h);
        input.copy_from_slice(&seg);
        fft.process_with_scratch(&mut input, &mut spectrum, &mut scratch)
            .unwrap_or_default();
        let (mut weighted, mut total) = (0.0, 0.0);
        for &(k, f) in &freqs {
            let p = spectrum[k].norm_sqr();
            weighted += p * f.ln();
            total += p;
        }
        out.values.push((weighted / (total + EPS)).exp());
        out.centers.push((s0 as f64 + w as f64 / 2.0) / FPS);
        out.act.push(std(&seg));
    }
    out
}

/// The beat period of every window, the windows' centres and their pulse clarity.
pub struct Tempo {
    pub periods: Vec<usize>,
    pub clarity: Vec<f64>,
    pub centers: Vec<f64>,
    /// The beat period of every window along the slow candidate's path (the octave below the
    /// song's choice, no tempo prior), when the candidate is valid and its whole-song score is at
    /// least `1 + w_song` times the choice's (see [`slow_candidate`]); `None` otherwise.
    pub slow_periods: Option<Vec<usize>>,
    /// The pulse clarity of every window at the periods of `slow_periods`.
    pub slow_clarity: Option<Vec<f64>>,
}

/// What decided the octave of the song's tempo: the diagnostics' record (see
/// [`crate::diag`]); nothing reads it to decide anything.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct OctaveEvidence {
    /// The bpm of every candidate lag and the whole song's score at it (`total`, before the
    /// prior).
    pub bpm: Vec<f64>,
    pub total: Vec<f64>,
    /// The lag index the prior picks (before `feel_fast`), the one it ends with (today's choice:
    /// the chart's tempo octave) and the one without the prior (`argmax(total)`).
    pub j_prior: usize,
    pub j_final: usize,
    pub j_flat: usize,
    /// Whether the `feel_fast` rule moved the choice to the double.
    pub feel_fast_fired: bool,
    /// Whether the slow grid replaced the fast one (set by `back::rhythm`; `j_final` stays
    /// today's choice).
    pub slow_taken: bool,
    pub song_feel: f64,
    /// The lag index nearest to twice and to half the period of `j_final`, their bpm and whether
    /// each is within `double_tolerance` of the exact octave (a lag at the end of the range may
    /// not be).
    pub j_slow: usize,
    pub j_fast: usize,
    pub slow_valid: bool,
    pub fast_valid: bool,
    /// `total[j_slow] / total[j_final]` and `total[j_fast] / total[j_final]`.
    pub r_slow: f64,
    pub r_fast: f64,
}

/// Whether the slow octave is a candidate: it is a valid octave of the song's choice and its
/// whole-song score is at least `1 + w_song` times the choice's: a tie where the song has no
/// drums, twice the score where it has them (a drum track's tempo is the faster one far more
/// often than not). The numbers are not tuned: 1 is a tie, and `w_song` is the weight of the
/// drums (class C, no new constant).
pub fn slow_candidate(e: &OctaveEvidence, w_song: f64) -> bool {
    e.slow_valid && e.r_slow >= 1.0 + w_song
}

/// `tempo(odf, song_feel, w_song)`. The beat period of every 8 s window (a second apart), the windows'
/// centres and their pulse clarity. The periods are the best path through the windows' tempo
/// scores (Viterbi), so the tempo may change through the song. `song_feel` is how fast the song
/// sounds, `w_song` how much it has drums (see `drum`).
pub fn tempo(odf: &[f64], song_feel: f64, w_song: f64, p: &Params) -> Tempo {
    tempo_diag(odf, song_feel, w_song, p).0
}

/// [`tempo`] and the evidence of its octave choice.
pub fn tempo_diag(odf: &[f64], song_feel: f64, w_song: f64, p: &Params) -> (Tempo, OctaveEvidence) {
    let Windows { acfs, centers, act } = window_acfs(odf, p);
    let (lags, scores) = tempo_scores(&acfs, p);
    let bpm: Vec<f64> = lags.iter().map(|&l| 60.0 * FPS / l as f64).collect();
    let prior: Vec<f64> = bpm
        .iter()
        .map(|b| (-0.5 * (b / p.prior_bpm).log2().powi(2)).exp())
        .collect();
    // The whole song decides which octave the tempo lives in (summing every window's scores, so
    // the faster reading wins when it fits about as well, see `prior_bpm`); the path may wander
    // from it, a real change of tempo (134 to 100 bpm is 0.42 octave) easily, a whole octave
    // hardly.
    let act_sum: f64 = act.iter().sum();
    let total: Vec<f64> = (0..lags.len())
        .map(|j| {
            scores
                .iter()
                .zip(&act)
                .map(|(row, a)| row[j] * a)
                .sum::<f64>()
                / (act_sum + EPS)
        })
        .collect();
    let weighted: Vec<f64> = total.iter().zip(&prior).map(|(t, p)| t * p).collect();
    let mut j = argmax(&weighted);
    let (j_prior, j_flat) = (j, argmax(&total));
    let mut feel_fast_fired = false;
    if song_feel >= p.feel_fast && bpm[j] < p.fast_below {
        let half = lags[j] as f64 / 2.0;
        let double = argmin(
            &lags
                .iter()
                .map(|&l| (l as f64 - half).abs())
                .collect::<Vec<_>>(),
        );
        if (bpm[double] / bpm[j] - 2.0).abs() < p.double_tolerance {
            j = double;
            feel_fast_fired = true;
        }
    }
    let octave = octave_evidence(
        &lags,
        &bpm,
        &total,
        [j_prior, j, j_flat],
        feel_fast_fired,
        song_feel,
        p,
    );
    let path = tempo_path(&scores, &act, &bpm, Some(&prior), j, p);
    // The slow candidate's path leaves the prior out: it acted in the song-level choice (it is
    // centred above 120 bpm so that the faster reading wins a tie), and applied again per window
    // it would undo a choice that went against it.
    let slow_periods = slow_candidate(&octave, w_song).then(|| {
        tempo_path(&scores, &act, &bpm, None, octave.j_slow, p)
            .iter()
            .map(|&q| lags[q])
            .collect()
    });
    let periods: Vec<usize> = path.iter().map(|&p| lags[p]).collect();
    // Pulse clarity per window: how strongly the onsets repeat at its period, its half or its
    // double (swung or sparse beats repeat best at one of them).
    let at = |a: &[f64], l: usize| {
        a[l.saturating_sub(2).min(a.len())..(l + 3).min(a.len())]
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let clarity_at = |periods: &[usize]| -> Vec<f64> {
        acfs.iter()
            .zip(periods)
            .map(|(a, &l)| at(a, l / 2).max(at(a, l)).max(at(a, 2 * l)))
            .collect()
    };
    let clarity = clarity_at(&periods);
    let slow_clarity = slow_periods.as_deref().map(clarity_at);
    (
        Tempo {
            periods,
            clarity,
            centers,
            slow_periods,
            slow_clarity,
        },
        octave,
    )
}

/// The tempo path through the windows: the best path (Viterbi) through their evidence about the
/// lags, anchored to the octave of `home` (a lag index). A window's evidence of a lag is its score
/// times the anchor, and times the tempo prior when there is one. The anchor is how the path
/// stays in the octave.
fn tempo_path(
    scores: &[Vec<f64>],
    act: &[f64],
    bpm: &[f64],
    prior: Option<&[f64]>,
    home: usize,
    p: &Params,
) -> Vec<usize> {
    let home = bpm[home].log2();
    let anchor: Vec<f64> = bpm
        .iter()
        .map(|b| (-0.5 * ((b.log2() - home) / p.anchor_width).powi(2)).exp())
        .collect();
    // Each window's evidence as log-probabilities over the lags; quiet windows say less.
    let act_max = act.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let emit: Vec<Vec<f64>> = scores
        .iter()
        .zip(act)
        .map(|(row, a)| {
            let ev: Vec<f64> = (0..bpm.len())
                .map(|j| row[j] * prior.map_or(1.0, |q| q[j]) * anchor[j])
                .collect();
            let top = ev.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let weight = a / (act_max + EPS);
            ev.iter()
                .map(|e| (e / (top + EPS)).max(p.evidence_floor).ln() * weight)
                .collect()
        })
        .collect();
    viterbi(
        &emit,
        &bpm.iter().map(|b| b.log2()).collect::<Vec<_>>(),
        p.tempo_change,
    )
}

/// The octave record of `tempo_diag`: `js` are the lag indices of the prior's choice, the final
/// one and the one without the prior.
fn octave_evidence(
    lags: &[usize],
    bpm: &[f64],
    total: &[f64],
    js: [usize; 3],
    feel_fast_fired: bool,
    song_feel: f64,
    p: &Params,
) -> OctaveEvidence {
    let [j_prior, j_final, j_flat] = js;
    let near = |target: f64| {
        argmin(
            &lags
                .iter()
                .map(|&l| (l as f64 - target).abs())
                .collect::<Vec<_>>(),
        )
    };
    let j_slow = near(2.0 * lags[j_final] as f64);
    let j_fast = near(lags[j_final] as f64 / 2.0);
    let ratio = |j: usize| total[j] / (total[j_final] + EPS);
    OctaveEvidence {
        bpm: bpm.to_vec(),
        total: total.to_vec(),
        j_prior,
        j_final,
        j_flat,
        feel_fast_fired,
        slow_taken: false,
        song_feel,
        j_slow,
        j_fast,
        slow_valid: (bpm[j_final] / bpm[j_slow] - 2.0).abs() < p.double_tolerance,
        fast_valid: (bpm[j_fast] / bpm[j_final] - 2.0).abs() < p.double_tolerance,
        r_slow: ratio(j_slow),
        r_fast: ratio(j_fast),
    }
}

/// The best path through the windows' `emit` log-probabilities (windows by lags), paying
/// `tempo_change` per octave squared of change between consecutive windows; `log_bpm` is the
/// octave of every lag.
fn viterbi(emit: &[Vec<f64>], log_bpm: &[f64], tempo_change: f64) -> Vec<usize> {
    let n = log_bpm.len();
    let mut best = emit[0].clone();
    let mut back = vec![vec![0usize; n]; emit.len()];
    let mut next = vec![0.0; n];
    for w in 1..emit.len() {
        for to in 0..n {
            // The first of the equal best predecessors, as np.argmax.
            let (mut arg, mut top) = (0, f64::NEG_INFINITY);
            for from in 0..n {
                let cand = best[from] - tempo_change * (log_bpm[from] - log_bpm[to]).powi(2);
                if cand > top {
                    (arg, top) = (from, cand);
                }
            }
            back[w][to] = arg;
            next[to] = top + emit[w][to];
        }
        mem::swap(&mut best, &mut next);
    }
    let mut path = vec![0; emit.len()];
    path[emit.len() - 1] = argmax(&best);
    for w in (1..emit.len()).rev() {
        path[w - 1] = back[w][path[w]];
    }
    path
}

/// `dp_beats(odf, period)`: beats (frame numbers) by Ellis's dynamic programming; `period` is
/// the beat period at every frame.
pub fn dp_beats(odf: &[f64], period: &[f64], tightness: f64) -> Vec<usize> {
    let n = odf.len();
    let mut score = odf.to_vec();
    let mut back = vec![usize::MAX; n];
    for t in 0..n {
        let p = period[t];
        let lo = round_half_even(p / 2.0) as usize;
        if t < lo {
            continue;
        }
        let hi = (round_half_even(2.0 * p) as usize).min(t);
        let (mut best, mut best_cand) = (f64::NEG_INFINITY, 0);
        for off in lo..=hi {
            let cand = t - off;
            let v = score[cand] - tightness * (off as f64 / p).ln().powi(2);
            if v > best {
                (best, best_cand) = (v, cand);
            }
        }
        if best > 0.0 {
            score[t] += best;
            back[t] = best_cand;
        }
    }
    let tail = n.saturating_sub((2.0 * period[n - 1]) as usize);
    let mut t = tail + argmax(&score[tail..]);
    let mut beats = vec![t];
    while back[t] != usize::MAX {
        t = back[t];
        beats.push(t);
    }
    beats.reverse();
    beats
}

/// `near_max(x, idx, r)`: the largest value of `x` within `r` frames of each index.
pub fn near_max(x: &[f64], idx: &[usize], r: usize) -> Vec<f64> {
    idx.iter()
        .map(|&i| {
            let i = i.min(x.len() - 1);
            x[i.saturating_sub(r)..(i + r + 1).min(x.len())]
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The octave evidence of a song whose candidates are `lags` (frames), whose whole-song scores
    /// are `total` and whose choice is the lag index 0.
    fn evidence(lags: &[usize], total: &[f64]) -> OctaveEvidence {
        let bpm: Vec<f64> = lags.iter().map(|&l| 60.0 * FPS / l as f64).collect();
        octave_evidence(lags, &bpm, total, [0, 0, 0], false, 5.0, &Params::default())
    }

    #[test]
    fn the_slow_octave_is_a_candidate_from_one_plus_the_drum_weight() {
        // Lags of 120, 100, 75 and 60 bpm: 120 is the choice, 60 its slow octave.
        let lags = [50, 60, 80, 100];
        let at = |r_slow: f64| evidence(&lags, &[1.0, 0.5, 0.4, r_slow]);
        // No drums: a tie takes it, a worse score does not.
        assert!(slow_candidate(&at(1.001), 0.0));
        assert!(!slow_candidate(&at(0.99), 0.0));
        // Drums: it has to score twice the choice.
        assert!(!slow_candidate(&at(1.9), 1.0));
        assert!(slow_candidate(&at(2.001), 1.0));
        assert!(!slow_candidate(&at(1.4), 0.5));
        assert!(slow_candidate(&at(1.501), 0.5));
        // The octave has to be there: with no candidate at half the tempo it is not valid.
        let e = evidence(&[50, 60, 80, 90], &[1.0, 0.5, 0.4, 9.0]);
        assert!(!slow_candidate(&e, 0.0));
    }
}
