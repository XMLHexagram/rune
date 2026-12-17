//! `diag_pulse_report`: reads what `diag_pulse` wrote (dev tracks and synthetic songs) with the
//! `tracks.jsonl` of the run the charts come from, and writes the tables of stage 2.0-P: the pulse
//! against the truth, beat regions simulated offline, the octave evidence of the tempogram, and
//! the phantom drums relabelled as harmonic events. **Dev split only** (the dumps hold no test
//! track). Nothing is analysed again, and nothing is chosen: the tables are measurements.
//!
//! ```text
//! diag_pulse_report --dumps DIR --tracks tracks.jsonl --out DIR [--workers N]
//! ```
//!
//! It writes `tables.md` (the tables; the reading is written by hand in `REPORT.md` above them),
//! `regions-by-cell.md` and `regions-pulse-point.md` (the region sweep by cell, and on the literal
//! `pulse`) and `plots/*.svg`.

#[allow(dead_code)]
#[path = "support/data.rs"]
mod data;
#[path = "support/metrics.rs"]
mod metrics;
#[allow(dead_code)]
#[path = "support/pulse.rs"]
mod pulse;
#[path = "support/pulse_dump.rs"]
mod pulse_dump;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use anyhow::{Context, Result, bail};
use chart_analyzer::Params;
use chart_analyzer::front::FPS;
use pulse::tempogram;
use pulse_dump::Dump;
use serde_json::Value;

/// A track: its dump, its row in `tracks.jsonl` (none for a synthetic song) and its tempo class.
struct Tr {
    d: Dump,
    row: Option<Value>,
    truth_bpm: Option<f64>,
    class: String,
    synthetic: bool,
}

impl Tr {
    fn num(&self, key: &str) -> Option<f64> {
        self.row.as_ref()?.get(key)?.as_f64()
    }
}

// ---- small statistics ---------------------------------------------------------------------

fn mean(v: &[f64]) -> Option<f64> {
    (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
}

/// The nearest-rank quantile of an unsorted slice.
fn quantile(v: &[f64], q: f64) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let k = ((q * s.len() as f64).ceil() as usize).clamp(1, s.len());
    Some(s[k - 1])
}

fn f3(v: Option<f64>) -> String {
    v.map_or("–".into(), |x| format!("{x:.3}"))
}

fn f2(v: Option<f64>) -> String {
    v.map_or("–".into(), |x| format!("{x:.2}"))
}

fn qrow(v: &[f64]) -> String {
    [0.05, 0.25, 0.5, 0.75, 0.95]
        .iter()
        .map(|&q| f3(quantile(v, q)))
        .collect::<Vec<_>>()
        .join(" | ")
}

/// The ROC AUC of `pos` against `neg` as `(value, weight)` pairs: the weighted chance that a
/// positive is above a negative, ties counting half.
fn auc(pos: &[(f64, f64)], neg: &[(f64, f64)]) -> Option<f64> {
    let (wp, wn): (f64, f64) = (pos.iter().map(|p| p.1).sum(), neg.iter().map(|p| p.1).sum());
    if wp <= 0.0 || wn <= 0.0 {
        return None;
    }
    let mut neg = neg.to_vec();
    neg.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut cum = vec![0.0];
    for p in &neg {
        cum.push(cum.last().copied().unwrap_or(0.0) + p.1);
    }
    let mut score = 0.0;
    for &(v, w) in pos {
        let lo = neg.partition_point(|p| p.0 < v);
        let hi = neg.partition_point(|p| p.0 <= v);
        score += w * (cum[lo] + 0.5 * (cum[hi] - cum[lo]));
    }
    Some(score / (wp * wn))
}

/// Frames of one track as `(value, weight)`, the weights summing to 1 per track (`equal`) or 1 each.
fn frames_of(values: &[f64], equal: bool) -> Vec<(f64, f64)> {
    let w = if equal {
        1.0 / values.len().max(1) as f64
    } else {
        1.0
    };
    values.iter().map(|&v| (v, w)).collect()
}

// ---- loading --------------------------------------------------------------------------------

fn load(dumps: &Path, tracks: &Path) -> Result<Vec<Tr>> {
    let mut rows: BTreeMap<String, Value> = BTreeMap::new();
    for line in fs::read_to_string(tracks)?
        .lines()
        .filter(|l| !l.trim().is_empty())
    {
        let v: Value = serde_json::from_str(line)?;
        if v["split"] == "dev"
            && let Some(a) = v["audio"].as_str()
        {
            rows.insert(a.to_string(), v);
        }
    }
    let mut out = vec![];
    for e in fs::read_dir(dumps)? {
        let path = e?.path();
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let mut d: Dump = serde_json::from_slice(&fs::read(&path)?)
            .with_context(|| path.display().to_string())?;
        // The owner's ruling by listening (2026-12-08) over the tag the dump recorded.
        d.drums = data::recorded_drums(&d.audio, &d.drums).to_string();
        let synthetic = d.audio.starts_with("synthetic/");
        let row = if synthetic {
            None
        } else {
            Some(
                rows.get(&d.audio)
                    .cloned()
                    .with_context(|| format!("{} is not a dev row of tracks.jsonl", d.audio))?,
            )
        };
        let (truth_bpm, class) = match &row {
            Some(r) => (
                r["truth_bpm"].as_f64(),
                r["tempo_class"].as_str().unwrap_or("").to_string(),
            ),
            None => {
                let t = metrics::truth_tempo(&d.truth_beats);
                let c = t.map_or(String::new(), |t| {
                    metrics::tempo_class(d.bpm, t).name().into()
                });
                (t, c)
            }
        };
        out.push(Tr {
            d,
            row,
            truth_bpm,
            class,
            synthetic,
        });
    }
    out.sort_by(|a, b| (&a.d.cell, &a.d.name).cmp(&(&b.d.cell, &b.d.name)));
    if out.iter().filter(|t| !t.synthetic).count() != rows.len() {
        bail!(
            "{} dev dumps for {} dev rows: run diag_pulse to the end first",
            out.iter().filter(|t| !t.synthetic).count(),
            rows.len()
        );
    }
    Ok(out)
}

fn by_cell(trs: &[Tr]) -> BTreeMap<String, Vec<&Tr>> {
    let mut m: BTreeMap<String, Vec<&Tr>> = BTreeMap::new();
    for t in trs.iter().filter(|t| !t.synthetic) {
        m.entry(t.d.cell.clone()).or_default().push(t);
    }
    m
}

fn curve(t: &Tr, band: bool) -> &[f64] {
    if band { &t.d.pulse_band } else { &t.d.pulse }
}

/// The frames of a track inside the span of its annotated beats.
fn span_frames(t: &Tr, band: bool) -> Vec<f64> {
    let (Some(&a), Some(&b)) = (t.d.truth_beats.first(), t.d.truth_beats.last()) else {
        return vec![];
    };
    t.d.pulse_t
        .iter()
        .zip(curve(t, band))
        .filter(|(t, _)| **t >= a && **t <= b)
        .map(|(_, &v)| v)
        .collect()
}

// ---- plots ------------------------------------------------------------------------------------

/// A line chart of series over time as an SVG: `series` are `(name, colour, times, values)`.
fn svg(
    title: &str,
    duration: f64,
    series: &[(&str, &str, &[f64], &[f64])],
    marks: &[f64],
) -> String {
    let (w, h, l, b) = (860.0, 260.0, 44.0, 30.0);
    let (pw, ph) = (w - l - 12.0, h - b - 28.0);
    let x = |t: f64| l + pw * t / duration.max(1.0);
    let y = |v: f64| 28.0 + ph * (1.0 - v.clamp(0.0, 1.0));
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" font-family=\"sans-serif\" font-size=\"11\">\
         <rect width=\"{w}\" height=\"{h}\" fill=\"white\"/><text x=\"{l}\" y=\"16\" font-size=\"13\">{title}</text>"
    );
    for g in 0..=4 {
        let v = f64::from(g) / 4.0;
        let (x2, yy) = (w - 12.0, y(v));
        let _ = write!(
            s,
            "<line x1=\"{l}\" x2=\"{x2}\" y1=\"{yy:.1}\" y2=\"{yy:.1}\" stroke=\"#ddd\"/><text x=\"4\" y=\"{:.1}\">{v:.2}</text>",
            yy + 4.0
        );
    }
    let step = (duration / 10.0).ceil().max(1.0);
    let mut t = 0.0;
    while t <= duration {
        let _ = write!(
            s,
            "<text x=\"{:.1}\" y=\"{}\" text-anchor=\"middle\">{t:.0} s</text>",
            x(t),
            h - 10.0
        );
        t += step;
    }
    for &m in marks {
        let _ = write!(
            s,
            "<line x1=\"{0:.1}\" x2=\"{0:.1}\" y1=\"28\" y2=\"{1:.1}\" stroke=\"#c33\" stroke-dasharray=\"4 3\"/>",
            x(m),
            28.0 + ph
        );
    }
    for (i, (name, colour, ts, vs)) in series.iter().enumerate() {
        let pts: Vec<String> = ts
            .iter()
            .zip(*vs)
            .map(|(t, v)| format!("{:.1},{:.1}", x(*t), y(*v)))
            .collect();
        let _ = write!(
            s,
            "<polyline fill=\"none\" stroke=\"{colour}\" stroke-width=\"1.6\" points=\"{}\"/>\
             <text x=\"{}\" y=\"16\" fill=\"{colour}\">{name}</text>",
            pts.join(" "),
            w - 230.0 + 110.0 * i as f64
        );
    }
    s.push_str("</svg>\n");
    s
}

// ---- regions ----------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Cfg {
    /// The levels as the brief names them, and the levels applied (the nominal ones times the
    /// curve's scale).
    nominal_on: f64,
    nominal_off: f64,
    on: f64,
    off: f64,
    min_beats: f64,
}

/// The brief's grid: on 0.2 to 0.6, off from on - 0.2 to on, minimum length 4, 8 and 16 beats, with
/// the levels multiplied by `scale` (1 for the curve whose range they fit).
fn configs(scale: f64) -> Vec<Cfg> {
    let mut v = vec![];
    for on in [0.2, 0.3, 0.4, 0.5, 0.6] {
        for off in [on - 0.2, on - 0.1, on] {
            let off = (off * 10.0_f64).round() / 10.0;
            for min_beats in [4.0, 8.0, 16.0] {
                v.push(Cfg {
                    nominal_on: on,
                    nominal_off: off,
                    on: on * scale,
                    off: off * scale,
                    min_beats,
                });
            }
        }
    }
    v
}

/// What a clean pulse reads on `pulse` against `pulse_band` (0.064 against 0.845 in section 1):
/// the factor that maps the brief's levels onto the literal pulse's range.
const POINT_SCALE: f64 = 0.075;

/// The most the grids of the two sides of a gap may disagree for it to be bridged (s): the
/// evaluation's beat window.
const GRID_AGREE: f64 = metrics::BEAT_WINDOW;
/// The longest gap bridged, in bars (plan-v4 7.6).
const MAX_GAP_BARS: f64 = 4.0;

fn beats_in(bt: &[f64], a: f64, b: f64) -> &[f64] {
    let lo = bt.partition_point(|&t| t < a);
    let hi = bt.partition_point(|&t| t <= b);
    &bt[lo..hi.max(lo)]
}

/// The median of the last (or first) four intervals of `beats`.
fn edge_period(beats: &[f64], tail: bool) -> Option<f64> {
    if beats.len() < 2 {
        return None;
    }
    let ibi: Vec<f64> = beats.windows(2).map(|w| w[1] - w[0]).collect();
    let part = if tail {
        &ibi[ibi.len().saturating_sub(4)..]
    } else {
        &ibi[..ibi.len().min(4)]
    };
    metrics::median(part)
}

/// Whether the grids extrapolated from both sides of the gap between regions `a` and `b` agree.
fn grids_agree(bt: &[f64], a: (f64, f64), b: (f64, f64)) -> bool {
    let (ba, bb) = (beats_in(bt, a.0, a.1), beats_in(bt, b.0, b.1));
    let (Some(ta), Some(tb)) = (ba.last().copied(), bb.first().copied()) else {
        return false;
    };
    let (Some(pa), Some(pb)) = (edge_period(ba, true), edge_period(bb, false)) else {
        return false;
    };
    if pa <= 0.0 || pb <= 0.0 {
        return false;
    }
    let gap = tb - ta;
    let ea = (ta + (gap / pa).round().max(1.0) * pa - tb).abs();
    let eb = (tb - (gap / pb).round().max(1.0) * pb - ta).abs();
    ea <= GRID_AGREE && eb <= GRID_AGREE
}

/// The regions of a track for one configuration: hysteresis over the pulse curve (on at or above
/// `on`, off below `off`, frames at their centres, a region running half a hop either side of its
/// frames, to the song's edge where it holds the first or last frame), gaps of up to
/// [`MAX_GAP_BARS`] bars bridged where today's beats' grids agree, then the regions shorter than
/// `min_beats` at today's tempo dropped.
fn regions(d: &Dump, pulse: &[f64], c: Cfg) -> Vec<(f64, f64)> {
    let t = &d.pulse_t;
    if t.is_empty() || d.octave.reference_bpm <= 0.0 {
        return vec![];
    }
    let hop = if t.len() > 1 { t[1] - t[0] } else { 1.0 };
    let mut runs: Vec<(usize, usize)> = vec![];
    let mut start: Option<usize> = None;
    for (k, &v) in pulse.iter().enumerate() {
        match start {
            None if v >= c.on => start = Some(k),
            Some(s) if v < c.off => {
                runs.push((s, k - 1));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        runs.push((s, pulse.len() - 1));
    }
    let last = pulse.len() - 1;
    let mut regs: Vec<(f64, f64)> = runs
        .iter()
        .map(|&(a, b)| {
            (
                if a == 0 { 0.0 } else { t[a] - hop / 2.0 },
                if b == last {
                    d.duration
                } else {
                    t[b] + hop / 2.0
                },
            )
        })
        .collect();
    let bt: Vec<f64> = d.beats.iter().map(|b| b[0]).collect();
    let bar = f64::from(d.meter.max(1)) * 60.0 / d.octave.reference_bpm;
    let mut merged: Vec<(f64, f64)> = vec![];
    for r in regs.drain(..) {
        match merged.last_mut() {
            Some(prev) if r.0 - prev.1 <= MAX_GAP_BARS * bar && grids_agree(&bt, *prev, r) => {
                prev.1 = r.1;
            }
            _ => merged.push(r),
        }
    }
    merged.retain(|r| (r.1 - r.0) * d.octave.reference_bpm / 60.0 >= c.min_beats);
    merged
}

/// What one configuration does to one track.
#[derive(Clone, Default)]
struct Res {
    /// AMLt of today's beats inside the regions against the truth beats inside them, the mean of
    /// the regions weighted by their truth beats; `None` with no region or no truth.
    aml: Option<f64>,
    /// Confident (>= 0.5) beats outside the regions that miss the truth (all of them where the
    /// track has no beats in truth).
    wrong_out: f64,
    /// Confident beats inside the regions that miss the truth (all of them where there are none).
    wrong_in: f64,
    /// The share of today's beats that lie outside the regions.
    frac_out: f64,
    /// Today's beats, and those outside the regions.
    beats: f64,
    beats_out: f64,
    /// Region boundaries (not counting the song's ends) per minute.
    trans: f64,
    /// The share of the song inside regions.
    coverage: f64,
}

fn res_of(t: &Tr, regs: &[(f64, f64)]) -> Res {
    let d = &t.d;
    let est: Vec<f64> = d.beats.iter().map(|b| b[0]).collect();
    let has_truth = d.truth_beats.len() >= 2;
    let hits = if has_truth {
        metrics::beat_hits(&d.truth_beats, &est)
    } else {
        vec![false; est.len()]
    };
    let inside = |x: f64| regs.iter().any(|r| x >= r.0 && x <= r.1);
    let (mut wrong_out, mut wrong_in, mut out) = (0.0, 0.0, 0.0);
    for (i, b) in d.beats.iter().enumerate() {
        let inn = inside(b[0]);
        if !inn {
            out += 1.0;
        }
        if b[1] >= 0.5 && !hits[i] {
            if inn {
                wrong_in += 1.0
            } else {
                wrong_out += 1.0
            }
        }
    }
    let (mut num, mut den) = (0.0, 0.0);
    if has_truth {
        for r in regs {
            let (e, tr) = (beats_in(&est, r.0, r.1), beats_in(&d.truth_beats, r.0, r.1));
            if tr.len() < 2 {
                continue;
            }
            let a = if e.len() < 2 {
                0.0
            } else {
                metrics::continuity(tr, e).aml_t
            };
            num += a * tr.len() as f64;
            den += tr.len() as f64;
        }
    }
    let edges = regs.iter().filter(|r| r.0 > 0.0).count()
        + regs.iter().filter(|r| r.1 < d.duration).count();
    Res {
        aml: (den > 0.0).then(|| num / den),
        wrong_out,
        wrong_in,
        frac_out: if est.is_empty() {
            0.0
        } else {
            out / est.len() as f64
        },
        beats: est.len() as f64,
        beats_out: out,
        trans: edges as f64 / (d.duration / 60.0).max(1e-9),
        coverage: regs.iter().fold(0.0, |a, r| a + r.1 - r.0) / d.duration.max(1e-9),
    }
}

/// Each configuration over each track: `out[track][config]`. Run on `workers` threads.
fn sweep(trs: &[&Tr], cfgs: &[Cfg], band: bool, workers: usize) -> Vec<Vec<Res>> {
    let out: Mutex<Vec<Vec<Res>>> = Mutex::new(vec![vec![]; trs.len()]);
    let next = AtomicUsize::new(0);
    thread::scope(|s| {
        for _ in 0..workers.max(1) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&t) = trs.get(i) else { break };
                    let v: Vec<Res> = cfgs
                        .iter()
                        .map(|&c| res_of(t, &regions(&t.d, curve(t, band), c)))
                        .collect();
                    if let Ok(mut o) = out.lock() {
                        o[i] = v;
                    }
                }
            });
        }
    });
    out.into_inner().unwrap_or_default()
}

// ---- main -----------------------------------------------------------------------------------

struct Args {
    dumps: PathBuf,
    tracks: PathBuf,
    out: PathBuf,
    workers: usize,
}

fn parse(argv: &[String]) -> Result<Args> {
    let (mut dumps, mut tracks, mut out, mut workers) = (None, None, None, 1);
    let mut it = argv.iter().cloned();
    while let Some(k) = it.next() {
        let mut val = |what: &str| it.next().with_context(|| format!("{k} needs {what}"));
        match k.as_str() {
            "--dumps" => dumps = Some(PathBuf::from(val("a directory")?)),
            "--tracks" => tracks = Some(PathBuf::from(val("a file")?)),
            "--out" => out = Some(PathBuf::from(val("a directory")?)),
            "--workers" => workers = val("a number")?.parse()?,
            other => bail!("unknown argument {other}; see the top of diag_pulse_report.rs"),
        }
    }
    Ok(Args {
        dumps: dumps.context("--dumps is needed")?,
        tracks: tracks.context("--tracks is needed")?,
        out: out.context("--out is needed")?,
        workers,
    })
}

fn main() -> Result<()> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let a = parse(&argv)?;
    let trs = load(&a.dumps, &a.tracks)?;
    fs::create_dir_all(a.out.join("plots"))?;
    let mut md = String::new();
    let mut cells_md = String::new();
    sections(&trs, &a, &mut md, &mut cells_md)?;
    fs::write(a.out.join("tables.md"), md)?;
    fs::write(a.out.join("regions-by-cell.md"), cells_md)?;
    println!("report written to {}", a.out.display());
    Ok(())
}

// ---- section: method and calibration ------------------------------------------------------

struct Lcg(u32);

impl Lcg {
    /// Uniform in `-0.5..0.5`.
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(self.0 >> 8) / f64::from(1u32 << 24) - 0.5
    }
}

/// Gaussian bumps (sigma 20 ms) at `bpm` with timing jitter `jitter` s (uniform, peak to peak),
/// the shape of an onset strength; `None` makes uniform noise instead.
fn synthetic_odf(bpm: Option<f64>, jitter: f64, secs: f64, rng: &mut Lcg) -> Vec<f64> {
    let n = (secs * FPS) as usize;
    let Some(bpm) = bpm else {
        return (0..n).map(|_| rng.next() + 0.5).collect();
    };
    let period = 60.0 / bpm;
    let onsets: Vec<f64> = (0..(secs / period) as usize + 1)
        .map(|k| k as f64 * period + jitter * rng.next())
        .collect();
    let mut x = vec![0.0; n];
    for o in onsets {
        let c = (o * FPS) as i64;
        for i in (c - 6).max(0)..(c + 7).min(n as i64) {
            let d = (i as f64 / FPS - o) / 0.02;
            x[i as usize] += (-0.5 * d * d).exp();
        }
    }
    x
}

fn sec_method(md: &mut String) {
    let p = Params::default();
    let _ = writeln!(
        md,
        "## 1. The pulse, its constants and what it reads on signals of known shape\n\n\
         Code: `chart-analyzer/src/pulse.rs` (diagnostics only: nothing in the analysis reads it), \
         `examples/diag_pulse.rs` (the dump), `examples/diag_pulse_report.rs` (these tables).\n\n\
         | constant | value | source |\n|---|---|---|\n\
         | input | today's `back::onset_strength` (std-normalised), 100.23 frames/s | task brief |\n\
         | window | `Params::tempo_win` = 8 s, Hann (`np.hanning`, symmetric), window mean taken off first | librosa 0.11.0 `fourier_tempogram` has `win_length=384` frames and `window=\"hann\"` (`feature/rhythm.py:185-187`, checked in the GitHub source); at librosa's default hop 512 and 22050 Hz 384 frames are 8.9 s, so 8 s is the same order and it is the analyzer's own tempo window; no tuning |\n\
         | hop | `Params::tempo_step` = 1 s (the windows of the tempo estimate) | librosa's hop is 1 frame (`rhythm.py:270`, `stft(..., hop_length=1)`); 1 s is a choice for the cost and to line up with the tempo windows (class none) |\n\
         | frames | centred on `start + 4 s`, first at 4 s; none for a song under 8 s. Outside the first and last centre a curve is read as the nearest frame's | `window_acfs`' convention (`tempo.rs`) |\n\
         | tempo grid | 50 to 220 bpm (`Params::min_bpm`, `max_bpm`) in 1-bpm steps (171 points), direct DFT at those frequencies | plan-v4 7.6 (Grosche & Mueller 2011 evaluate the tempogram directly at the tempi; the paper itself was not opened here) |\n\
         | normalisation | each frame's magnitudes divided by their own in-band sum; nothing else | task brief (plan-v4 2a) |\n\
         | compression | none. librosa's `log1p(1e6 *)` is in `beat.plp` (`beat.py:434`), a monotone map applied before the argmax, so it cannot change the predominant tempo; it is not in `fourier_tempogram` | checked in librosa 0.11.0 |\n\
         | predominant tempo | the strongest bin | task brief |\n\
         | `pulse` | magnitude at the predominant tempo and at 2x, 3x it (those inside 50 to 220 bpm), each at its own grid point, over the in-band sum | plan-v4 7.6, task brief |\n\
         | `pulse_band` | the same, each magnitude replaced by the sum of the bins within one frequency resolution (1/8 s = 7.5 bpm, taken as 8 bins) either side | a variant added here: see the calibration below for why |\n\
         | octave sums | per frame the strongest bin within 4 % of a tempo, divided by the frame's in-band sum, then the mean over frames | 4 % is the Acc1 tolerance of Gouyon et al. 2006 |\n"
    );
    let mut rng = Lcg(5);
    let _ = writeln!(
        md,
        "\n**Calibration** (40 s of a synthetic onset strength through the same code; mean over the frames). \
         Plan-v4 7.6 asks a clean 60 and a clean 150 bpm pulse to score the same \
         (unit test `pulse::tests::clean_pulses_at_60_and_150_bpm_score_the_same`). The rows below also show the \
         scale: a clean pulse reads far below 1 on `pulse` (a single bin of a window whose main lobe is 15 bpm wide), \
         and noise is not 0.\n\n| signal | `pulse` | `pulse_band` | predominant tempo (median) |\n|---|---|---|---|"
    );
    let cases: Vec<(String, Option<f64>, f64)> = vec![
        ("clean pulse 60 bpm".into(), Some(60.0), 0.0),
        ("clean pulse 100 bpm".into(), Some(100.0), 0.0),
        ("clean pulse 150 bpm".into(), Some(150.0), 0.0),
        ("clean pulse 200 bpm".into(), Some(200.0), 0.0),
        ("pulse 100 bpm, jitter 30 ms p-p".into(), Some(100.0), 0.03),
        ("pulse 100 bpm, jitter 100 ms p-p".into(), Some(100.0), 0.1),
        ("pulse 100 bpm, jitter 200 ms p-p".into(), Some(100.0), 0.2),
        ("uniform noise".into(), None, 0.0),
    ];
    for (name, bpm, jitter) in cases {
        let odf = synthetic_odf(bpm, jitter, 40.0, &mut rng);
        let pulse = tempogram(&odf, &p).pulse(&p);
        let _ = writeln!(
            md,
            "| {name} | {} | {} | {} |",
            f3(mean(&pulse.pulse)),
            f3(mean(&pulse.pulse_band)),
            f3(quantile(&pulse.predominant, 0.5))
        );
    }
}

// ---- section: the pulse against the truth (task 2) ----------------------------------------

fn is_negative(t: &Tr) -> bool {
    t.d.cell == "corpus/rubato" || (t.synthetic && t.d.name == "pad")
}

fn sec_pulse(trs: &[Tr], out: &Path, md: &mut String) -> Result<()> {
    let _ = writeln!(
        md,
        "\n## 2. The pulse against the truth (dev)\n\n\
         **Positives** are the frames of a track whose centre lies inside the span of its annotated beats \
         (first to last truth beat). **Negatives** are all frames of the tracks with no beats: the 2 dev \
         `corpus/rubato` pieces (the prototype's free-rhythm piano, `n_beats_truth` 0) and the synthetic `pad`. There is no \
         synthetic free-rhythm piano in `synthetic_genres.rs`; `rubato_piano` there has a (swaying) beat grid, so it is a positive row. \
         The AUC is per frame, one track weighing the same (`AUC track`) or every frame the same (`AUC frame`). \
         A positive cell's AUC is its frames against the pooled negative frames.\n"
    );
    let negs: Vec<&Tr> = trs.iter().filter(|t| is_negative(t)).collect();
    for (band, name) in [(true, "pulse_band"), (false, "pulse")] {
        let _ = writeln!(
            md,
            "\n### `{name}`\n\n| cell | tracks | frames | p5 | p25 | p50 | p75 | p95 | AUC track | AUC frame |\n|---|---|---|---|---|---|---|---|---|---|"
        );
        let neg_pairs = |equal: bool| -> Vec<(f64, f64)> {
            negs.iter()
                .flat_map(|t| frames_of(curve(t, band), equal))
                .collect()
        };
        for (cell, ts) in by_cell(trs) {
            let with: Vec<&&Tr> = ts.iter().filter(|t| t.d.truth_beats.len() >= 2).collect();
            if with.is_empty() {
                continue;
            }
            let all: Vec<f64> = with.iter().flat_map(|t| span_frames(t, band)).collect();
            let pos = |equal: bool| -> Vec<(f64, f64)> {
                with.iter()
                    .flat_map(|t| frames_of(&span_frames(t, band), equal))
                    .collect()
            };
            let _ = writeln!(
                md,
                "| {cell} | {} | {} | {} | {} | {} |",
                with.len(),
                all.len(),
                qrow(&all),
                f3(auc(&pos(true), &neg_pairs(true))),
                f3(auc(&pos(false), &neg_pairs(false)))
            );
        }
        let _ = writeln!(md, "| *negatives* | | | | | | | | | |");
        let mut rows: Vec<(String, Vec<&Tr>)> = vec![
            (
                "corpus/rubato (dev, no beats)".into(),
                negs.iter().filter(|t| !t.synthetic).copied().collect(),
            ),
            (
                "synthetic pad (no beats)".into(),
                negs.iter().filter(|t| t.synthetic).copied().collect(),
            ),
            (
                "smd/piano-onsets (no beat truth)".into(),
                trs.iter()
                    .filter(|t| t.d.cell.starts_with("smd/"))
                    .collect(),
            ),
            (
                "corpus/real (no truth)".into(),
                trs.iter().filter(|t| t.d.cell == "corpus/real").collect(),
            ),
        ];
        for n in [
            "chord_changes",
            "loudness_ramp",
            "note_rate_steps",
            "rubato_piano",
            "soft_legato",
            "piano60",
            "piano72",
            "piano96",
            "waltz72",
            "pianissimo",
            "drums_and_piano",
            "drums_only",
            "mixed",
            "piano_then_drums",
        ] {
            rows.push((
                format!("synthetic {n}"),
                trs.iter()
                    .filter(|t| t.synthetic && t.d.name == n)
                    .collect(),
            ));
        }
        for (name, ts) in rows {
            if ts.is_empty() {
                continue;
            }
            let all: Vec<f64> = ts.iter().flat_map(|t| curve(t, band).to_vec()).collect();
            let _ = writeln!(
                md,
                "| {name} | {} | {} | {} | | |",
                ts.len(),
                all.len(),
                qrow(&all)
            );
        }
    }
    // Beethoven 7 and piano_then_drums.
    let plots = out.join("plots");
    if let Some(t) = trs.iter().find(|t| t.d.name.contains("beethoven7")) {
        let _ = writeln!(
            md,
            "\n### Beethoven 7\n\n`{}` (`corpus/real`, dev, the prototype corpus `tools/chart/real/`; no truth, so only the chart and the curve). \
             Today's chart: bpm {}, {} beats, {} with confidence >= 0.5, tempo confidence {} (the song gate `min_pulse` is 0.3). \
             Plot: `plots/beethoven7.svg`.\n\n![](plots/beethoven7.svg)\n",
            t.d.audio,
            t.d.bpm,
            t.d.beats.len(),
            t.d.beats.iter().filter(|b| b[1] >= 0.5).count(),
            t.d.tempo_conf
        );
        fs::write(
            plots.join("beethoven7.svg"),
            pulse_svg(t, "Beethoven 7, pulse"),
        )?;
        window_table(md, t, 10.0);
    }
    if let Some(t) = trs
        .iter()
        .find(|t| t.synthetic && t.d.name == "piano_then_drums")
    {
        let _ = writeln!(
            md,
            "\n### `piano_then_drums` (synthetic, 24 s: a piano line to 15 s, then the piano with drums)\n\n![](plots/piano_then_drums.svg)\n\n| centre (s) | `pulse` | `pulse_band` | predominant bpm | beats in the 8 s window |\n|---|---|---|---|---|"
        );
        fs::write(
            plots.join("piano_then_drums.svg"),
            pulse_svg(t, "piano_then_drums, pulse (drums from 15 s)"),
        )?;
        for (k, &c) in t.d.pulse_t.iter().enumerate() {
            let n = beats_in(
                &t.d.beats.iter().map(|b| b[0]).collect::<Vec<_>>(),
                c - 4.0,
                c + 4.0,
            )
            .len();
            let _ = writeln!(
                md,
                "| {c:.1} | {:.3} | {:.3} | {:.0} | {n} |",
                t.d.pulse[k], t.d.pulse_band[k], t.d.predominant[k]
            );
        }
    }
    for n in ["mixed", "pad", "rubato_piano"] {
        if let Some(t) = trs.iter().find(|t| t.synthetic && t.d.name == n) {
            fs::write(
                plots.join(format!("{n}.svg")),
                pulse_svg(t, &format!("{n}, pulse")),
            )?;
        }
    }
    Ok(())
}

fn pulse_svg(t: &Tr, title: &str) -> String {
    let beats_t: Vec<f64> = t.d.beats.iter().map(|b| b[0]).collect();
    let conf: Vec<f64> = t.d.beats.iter().map(|b| b[1]).collect();
    let marks: Vec<f64> = if t.d.name == "piano_then_drums" {
        vec![15.0]
    } else {
        vec![]
    };
    svg(
        title,
        t.d.duration,
        &[
            ("pulse_band", "#1a6fd1", &t.d.pulse_t, &t.d.pulse_band),
            ("pulse", "#d1701a", &t.d.pulse_t, &t.d.pulse),
            ("beat confidence", "#9a9a9a", &beats_t, &conf),
        ],
        &marks,
    )
}

/// The pulse of a track in blocks of `block` seconds.
fn window_table(md: &mut String, t: &Tr, block: f64) {
    let _ = writeln!(
        md,
        "| from (s) | `pulse` mean | `pulse_band` mean | predominant bpm (median) | beats | beats with conf >= 0.5 |\n|---|---|---|---|---|---|"
    );
    let mut s = 0.0;
    while s < t.d.duration {
        let ids: Vec<usize> = (0..t.d.pulse_t.len())
            .filter(|&k| t.d.pulse_t[k] >= s && t.d.pulse_t[k] < s + block)
            .collect();
        let pick = |v: &[f64]| mean(&ids.iter().map(|&k| v[k]).collect::<Vec<_>>());
        let pred: Vec<f64> = ids.iter().map(|&k| t.d.predominant[k]).collect();
        let bs: Vec<&[f64; 3]> =
            t.d.beats
                .iter()
                .filter(|b| b[0] >= s && b[0] < s + block)
                .collect();
        let _ = writeln!(
            md,
            "| {s:.0} | {} | {} | {} | {} | {} |",
            f3(pick(&t.d.pulse)),
            f3(pick(&t.d.pulse_band)),
            quantile(&pred, 0.5).map_or("–".into(), |v| format!("{v:.0}")),
            bs.len(),
            bs.iter().filter(|b| b[1] >= 0.5).count()
        );
        s += block;
    }
}

// ---- section: regions (task 3) ------------------------------------------------------------

/// The groups the region tables are read in. A group's number is the mean of its cells' means (each
/// cell weighs the same).
fn group_of(t: &Tr) -> Option<&'static str> {
    if is_negative(t) {
        return Some("no beats");
    }
    // The synthetic songs are 20 s: too short for regions; only the pad is a negative.
    if t.synthetic || t.d.truth_beats.len() < 2 {
        return None;
    }
    let c = &t.d.cell;
    Some(if c.starts_with("asap/") {
        "ASAP piano"
    } else if c == "gtzan/classical" {
        "GTZAN classical"
    } else if t.d.drums == "yes" {
        "drum = yes"
    } else {
        "drums unknown"
    })
}

const GROUPS: [&str; 5] = [
    "drum = yes",
    "ASAP piano",
    "GTZAN classical",
    "drums unknown",
    "no beats",
];

/// The mean of `f` over a group's tracks: per cell first, then over the cells.
fn cell_balanced(
    items: &[(&Tr, Res)],
    group: &str,
    f: impl Fn(&Tr, &Res) -> Option<f64>,
) -> (Option<f64>, usize) {
    let mut cells: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    let mut n = 0;
    for (t, r) in items.iter().filter(|(t, _)| group_of(t) == Some(group)) {
        if let Some(v) = f(t, r) {
            cells.entry(t.d.cell.as_str()).or_default().push(v);
            n += 1;
        }
    }
    let means: Vec<f64> = cells.values().filter_map(|v| mean(v)).collect();
    (mean(&means), n)
}

/// A group's ratio of `num` to `den`: per cell the sums over its tracks, then the mean over the
/// cells that have a denominator.
fn cell_pooled(
    items: &[(&Tr, Res)],
    group: &str,
    num: impl Fn(&Res) -> f64,
    den: impl Fn(&Res) -> f64,
) -> Option<f64> {
    let mut cells: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for (t, r) in items.iter().filter(|(t, _)| group_of(t) == Some(group)) {
        let e = cells.entry(t.d.cell.as_str()).or_default();
        e.0 += num(r);
        e.1 += den(r);
    }
    let v: Vec<f64> = cells
        .values()
        .filter(|c| c.1 > 0.0)
        .map(|c| c.0 / c.1)
        .collect();
    mean(&v)
}

fn sec_regions(
    trs: &[Tr],
    a: &Args,
    md: &mut String,
    cells_md: &mut String,
    which: &[(bool, &str, f64)],
) {
    let used: Vec<&Tr> = trs.iter().filter(|t| group_of(t).is_some()).collect();
    let _ = writeln!(
        md,
        "\n## 3. Beat regions simulated offline (dev)\n\n\
         **Procedure** (`regions()` in `diag_pulse_report.rs`), per track and configuration:\n\
         1. hysteresis over the pulse curve (frames at their centres, 1 s apart): on at `pulse >= on`, off at `pulse < off`; \
         a region runs half a hop either side of its frames, and to the song's edge where it holds the first or last frame;\n\
         2. gaps of at most {MAX_GAP_BARS} bars (today's meter, today's tempo) between regions are bridged where the grid extrapolated from the last \
         beats of one side (median of its last 4 intervals) lands within {GRID_AGREE} s of the first beat of the other, **and** the \
         grid extrapolated back from the other side lands within {GRID_AGREE} s of the first side's last beat; both sides need 2 beats of today's chart;\n\
         3. regions shorter than `min` beats at today's tempo are dropped. (Bridging runs before the length filter; the plan does not say.)\n\n\
         **Per track**: `AMLt in` is AMLt (`mir_eval`) of today's beats inside each region against the truth beats inside it, weighted by the region's truth beats \
         (tracks with no region are left out of the mean; `with regions` counts the others). `wrong out` is the number of today's beats with confidence >= 0.5 outside the regions that match no truth \
         beat within 70 ms (one-to-one); `wrong total` is the same with the whole song as one region (what the chart has today). `wrong out %` is the share of a track's confident wrong beats that lie outside the regions (`wrong out` over `wrong out` + `wrong in`), `beats out %` the share of all today's beats outside them (both pooled over a cell's tracks, then the mean over cells): a region rule that tells right beats from wrong ones has `wrong out %` above `beats out %`; equal numbers mean it removes beats at random. `trans/min` is region \
         boundaries (not the song's ends) per minute. `cover` is the share of the song inside regions. A group's number is the mean over its cells of the cell's mean. \
         `no beats` tracks (rubato corpus, pad) have no truth, so there `wrong` means every confident beat, and `AMLt` is empty. \
         The base `AMLt` is today's, over the whole song.\n\n\
         **Scale warning**: the on/off levels of the brief are 0.2 to 0.6; the literal `pulse` of the brief reads 0.06 on a clean pulse and 0.01 to 0.04 on real music (section 1 and 2), so the brief's levels never trigger on it (the first `pulse` sweep below shows it). `pulse_band` is the variant whose range the levels fit (section 1: clean 0.85, noise 0.20). So `pulse` is also swept with the brief's levels multiplied by 0.075 (the ratio of the two on a clean pulse, 0.064 over 0.845), the second `pulse` sweep.\n"
    );
    for &(band, name, scale) in which {
        let cfgs = configs(scale);
        let res = sweep(&used, &cfgs, band, a.workers);
        let whole: Vec<(&Tr, Res)> = used
            .iter()
            .map(|&t| (t, res_of(t, &[(0.0, t.d.duration)])))
            .collect();
        let _ = writeln!(
            md,
            "\n### On `{name}`{}\n",
            if scale == 1.0 {
                String::new()
            } else {
                format!(
                    " (the brief's levels times {scale}: the `on` and `off` columns show the brief's level, the curve is compared with that level times {scale})"
                )
            }
        );
        for g in GROUPS {
            let base_aml = cell_balanced(&whole, g, |_, r| r.aml);
            let base_wrong = cell_balanced(&whole, g, |_, r| Some(r.wrong_in));
            let _ = writeln!(
                md,
                "\n**{g}** ({} tracks; today: AMLt {}, wrong total {})\n\n| on | off | min | AMLt in | wrong out | wrong in | wrong out % | beats out % | trans/min | cover % | with regions |\n|---|---|---|---|---|---|---|---|---|---|---|",
                used.iter().filter(|t| group_of(t) == Some(g)).count(),
                f3(base_aml.0),
                f2(base_wrong.0)
            );
            for (ci, c) in cfgs.iter().enumerate() {
                let items: Vec<(&Tr, Res)> = used
                    .iter()
                    .zip(&res)
                    .map(|(&t, r)| (t, r[ci].clone()))
                    .collect();
                let (aml, n_aml) = cell_balanced(&items, g, |_, r| r.aml);
                let (wrong, _) = cell_balanced(&items, g, |_, r| Some(r.wrong_out));
                let (wrong_in, _) = cell_balanced(&items, g, |_, r| Some(r.wrong_in));
                let out = cell_pooled(&items, g, |r| r.beats_out, |r| r.beats).map(|v| v * 100.0);
                let wrong_share =
                    cell_pooled(&items, g, |r| r.wrong_out, |r| r.wrong_out + r.wrong_in)
                        .map(|v| v * 100.0);
                let (trans, _) = cell_balanced(&items, g, |_, r| Some(r.trans));
                let (cover, _) = cell_balanced(&items, g, |_, r| Some(r.coverage * 100.0));
                let (_, n_all) = cell_balanced(&items, g, |_, _| Some(0.0));
                let with = if g == "no beats" {
                    items
                        .iter()
                        .filter(|(t, r)| group_of(t) == Some(g) && r.coverage > 0.0)
                        .count()
                } else {
                    n_aml
                };
                let _ = writeln!(
                    md,
                    "| {:.1} | {:.1} | {} | {} | {} | {} | {} | {} | {} | {} | {}/{} |",
                    c.nominal_on,
                    c.nominal_off,
                    c.min_beats,
                    f3(aml),
                    f2(wrong),
                    f2(wrong_in),
                    f2(wrong_share),
                    f2(out),
                    f2(trans),
                    f2(cover),
                    with,
                    n_all
                );
            }
        }
        if band {
            let _ = writeln!(
                cells_md,
                "# Region sweep by cell, on `{name}` (dev)\n\nSee REPORT.md section 3 for the procedure. One row per cell and configuration: the mean over the cell's tracks.\n"
            );
            let _ = writeln!(
                cells_md,
                "| cell | on | off | min | tracks | AMLt in | AMLt today | wrong out | wrong in | wrong total | out % | trans/min | cover % | with regions |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
            );
            let mut cells: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            for (i, t) in used.iter().enumerate() {
                cells
                    .entry(if is_negative(t) {
                        "no beats (rubato corpus, pad)".into()
                    } else {
                        t.d.cell.clone()
                    })
                    .or_default()
                    .push(i);
            }
            for (cell, idx) in cells {
                let base = mean(
                    &idx.iter()
                        .filter_map(|&i| whole[i].1.aml)
                        .collect::<Vec<_>>(),
                );
                let base_wrong =
                    mean(&idx.iter().map(|&i| whole[i].1.wrong_in).collect::<Vec<_>>());
                for (ci, c) in cfgs.iter().enumerate() {
                    let get = |f: &dyn Fn(&Res) -> Option<f64>| {
                        mean(
                            &idx.iter()
                                .filter_map(|&i| f(&res[i][ci]))
                                .collect::<Vec<_>>(),
                        )
                    };
                    let with = idx.iter().filter(|&&i| res[i][ci].coverage > 0.0).count();
                    let _ = writeln!(
                        cells_md,
                        "| {cell} | {:.1} | {:.1} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {}/{} |",
                        c.nominal_on,
                        c.nominal_off,
                        c.min_beats,
                        idx.len(),
                        f3(get(&|r| r.aml)),
                        f3(base),
                        f2(get(&|r| Some(r.wrong_out))),
                        f2(get(&|r| Some(r.wrong_in))),
                        f2(base_wrong),
                        f2(get(&|r| Some(r.frac_out * 100.0))),
                        f2(get(&|r| Some(r.trans))),
                        f2(get(&|r| Some(r.coverage * 100.0))),
                        with,
                        idx.len()
                    );
                }
            }
        }
    }
}

// ---- section: the octave (task 4) ---------------------------------------------------------

/// The tempogram's evidence for the slow octave of a track.
struct Oct<'a> {
    t: &'a Tr,
    r_half: Option<f64>,
    r_double: Option<f64>,
}

fn octaves(trs: &[Tr]) -> Vec<Oct<'_>> {
    trs.iter()
        .filter_map(|t| {
            let o = &t.d.octave;
            let at = o.at.filter(|&a| a > 0.0)?;
            Some(Oct {
                t,
                r_half: o.half.map(|h| h / at),
                r_double: o.double.map(|h| h / at),
            })
        })
        .collect()
}

/// `fixed / broken / other` of the tracks `rule` fires on among `items`: a fire is fixed where
/// the chart was double the truth (the half is then the truth), broken where it was right, other
/// where it was anything else (or has no truth).
fn fires(items: &[&Oct<'_>], rule: &dyn Fn(&Oct<'_>) -> bool) -> (usize, usize, usize) {
    let (mut f, mut b, mut o) = (0, 0, 0);
    for it in items.iter().filter(|i| rule(i)) {
        match it.t.class.as_str() {
            "double" => f += 1,
            "ok" => b += 1,
            _ => o += 1,
        }
    }
    (f, b, o)
}

fn sec_octave(trs: &[Tr], md: &mut String) {
    let all = octaves(trs);
    let real: Vec<&Oct<'_>> = all.iter().filter(|o| !o.t.synthetic).collect();
    let synth: Vec<&Oct<'_>> = all.iter().filter(|o| o.t.synthetic).collect();
    let _ = writeln!(
        md,
        "\n## 4. Octave evidence from the tempogram (dev)\n\n\
         For a track: `S(b)` is the tempogram's summed share at tempo `b` (section 1: the mean over frames of the strongest bin within 4 % of `b`, each frame divided by its in-band sum). \
         The reference `b` is the chart's bpm (the Viterbi path's bpm where the chart has none). `r_half = S(b/2) / S(b)`, `r_double = S(2b) / S(b)`; \
         the tempogram only covers 50 to 220 bpm, so a half under 50 or a double over 220 has no value (`–`). The rule examined is *slow when `r_half >= tau`*. \
         Class is the stage-0 tempo class of the chart against the truth (`double`: the chart is twice the truth, so the half is the truth). \
         Tracks without truth tempo (SMD, `corpus/real`, rubato) have no class; their fires count as `other`.\n\n\
         ### 4.1 `r_half` by drum tag and tempo class (real dev tracks)\n\n| drums | class | tracks | p5 | p25 | p50 | p75 | p95 |\n|---|---|---|---|---|---|---|---|"
    );
    for drums in ["yes", "no", "unknown"] {
        for class in ["ok", "double", "half", "other", ""] {
            let v: Vec<f64> = real
                .iter()
                .filter(|o| o.t.d.drums == drums && o.t.class == class)
                .filter_map(|o| o.r_half)
                .collect();
            if v.is_empty() {
                continue;
            }
            let _ = writeln!(
                md,
                "| {drums} | {} | {} | {} |",
                if class.is_empty() {
                    "(no truth)"
                } else {
                    class
                },
                v.len(),
                qrow(&v)
            );
        }
    }
    let _ = writeln!(
        md,
        "\n### 4.2 The synthetic songs\n\n| song | truth bpm | chart bpm | class | reference bpm | S(b) | S(b/2) | S(2b) | r_half | r_double | analyzer's own r_slow |\n|---|---|---|---|---|---|---|---|---|---|---|"
    );
    for o in &all {
        if !o.t.synthetic {
            continue;
        }
        let d = &o.t.d;
        let _ = writeln!(
            md,
            "| {} | {} | {} | {} | {:.1} | {} | {} | {} | {} | {} | {} |",
            d.name,
            f2(o.t.truth_bpm),
            d.bpm,
            if o.t.class.is_empty() {
                "–"
            } else {
                &o.t.class
            },
            d.octave.reference_bpm,
            f3(d.octave.at),
            f3(d.octave.half),
            f3(d.octave.double),
            f3(o.r_half),
            f3(o.r_double),
            f3(d.chart_r_slow)
        );
    }
    // The pianos the rule is to fix: doubled and no drums.
    let pianos_real: Vec<&Oct<'_>> = real
        .iter()
        .filter(|o| o.t.d.drums == "no" && o.t.class == "double")
        .copied()
        .collect();
    let pianos_synth: Vec<&Oct<'_>> = synth
        .iter()
        .filter(|o| o.t.d.drums == "no" && o.t.class == "double")
        .copied()
        .collect();
    let _ = writeln!(
        md,
        "\n### 4.3 The rule *slow when `r_half >= tau`*\n\n\
         Doubled pianos = tracks tagged no drums whose class is `double`: {} real dev tracks and {} synthetic songs ({}). \
         Cells are `fixed / broken / other` fires: `fixed` the chart was double the truth, `broken` the chart was right, `other` any other class or no truth. \
         `yes`, `no`, `unknown` are the drum tags of the real dev tracks ({} / {} / {} tracks with a value).\n\n\
         | tau | doubled pianos fixed, real (of {}) | doubled pianos fixed, synthetic (of {}) | drum = yes | drum = no | drums unknown | synthetic: all fires |\n|---|---|---|---|---|---|---|",
        pianos_real.len(),
        pianos_synth.len(),
        pianos_synth
            .iter()
            .map(|o| o.t.d.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        real.iter()
            .filter(|o| o.t.d.drums == "yes" && o.r_half.is_some())
            .count(),
        real.iter()
            .filter(|o| o.t.d.drums == "no" && o.r_half.is_some())
            .count(),
        real.iter()
            .filter(|o| o.t.d.drums == "unknown" && o.r_half.is_some())
            .count(),
        pianos_real.len(),
        pianos_synth.len()
    );
    for k in 0..=13 {
        let tau = 0.2 + 0.1 * f64::from(k);
        let rule = move |o: &Oct<'_>| o.r_half.is_some_and(|r| r >= tau);
        let by = |tag: &str| -> String {
            let items: Vec<&Oct<'_>> = real
                .iter()
                .filter(|o| o.t.d.drums == tag)
                .copied()
                .collect();
            let (f, b, o) = fires(&items, &rule);
            format!("{f} / {b} / {o}")
        };
        let ps_real = pianos_real.iter().filter(|o| rule(o)).count();
        let ps_syn = pianos_synth.iter().filter(|o| rule(o)).count();
        let syn_all: Vec<String> = synth
            .iter()
            .filter(|o| rule(o))
            .map(|o| o.t.d.name.clone())
            .collect();
        let _ = writeln!(
            md,
            "| {tau:.1} | {ps_real} | {ps_syn} | {} | {} | {} | {} |",
            by("yes"),
            by("no"),
            by("unknown"),
            syn_all.join(", ")
        );
    }
    // The drum tracks that fire first.
    let mut top: Vec<&&Oct<'_>> = real
        .iter()
        .filter(|o| o.t.d.drums == "yes" && o.r_half.is_some())
        .collect();
    top.sort_by(|a, b| {
        b.r_half
            .partial_cmp(&a.r_half)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let _ = writeln!(
        md,
        "\nThe 12 drum = yes tracks with the largest `r_half`:\n\n| track | cell | chart bpm | truth bpm | class | r_half |\n|---|---|---|---|---|---|"
    );
    for o in top.iter().take(12) {
        let _ = writeln!(
            md,
            "| {} | {} | {} | {} | {} | {} |",
            o.t.d.name,
            o.t.d.cell,
            o.t.d.bpm,
            f2(o.t.truth_bpm),
            o.t.class,
            f3(o.r_half)
        );
    }
    // The doubled pianos' own values.
    let mut pr: Vec<&&Oct<'_>> = pianos_real.iter().collect();
    pr.sort_by(|a, b| {
        b.r_half
            .partial_cmp(&a.r_half)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let _ = writeln!(
        md,
        "\nThe real doubled no-drum tracks ({}), by `r_half`:\n\n| track | cell | chart bpm | truth bpm | r_half |\n|---|---|---|---|---|",
        pr.len()
    );
    for o in pr.iter().take(25) {
        let _ = writeln!(
            md,
            "| {} | {} | {} | {} | {} |",
            o.t.d.name,
            o.t.d.cell,
            o.t.d.bpm,
            f2(o.t.truth_bpm),
            f3(o.r_half)
        );
    }
    // Guard: meter confidence at the slow grid against the fast one.
    let _ = writeln!(
        md,
        "\n### 4.4 The meter guard: *slow only if the slow grid's meter confidence >= the fast grid's*\n\n\
         Both confidences are `meter_and_downbeats` on the beats the same tracker finds at today's period (`fast`) and at twice it (`slow`; `back::find_beats` on the period doubled, \
         everything else as today), so the two are made the same way; `chart` is the chart's own meter confidence (0 where the chart has no beats). \
         The octave rule of stage 1 is not applied here: the table shows what the guard says on the tracks where the grid is double the truth (`double`) and where it is right (`ok`).\n\n\
         #### The three Waltz tracks of stage 1\n\n| track | cell | chart bpm | truth bpm | class | chart conf | fast conf | slow conf | slow beats | guard passes | r_half |\n|---|---|---|---|---|---|---|---|---|---|---|"
    );
    let guard = |t: &Tr| -> Option<(f64, f64, usize, bool)> {
        let (f, s) = (t.d.fast_grid.as_ref()?, t.d.slow_grid.as_ref()?);
        Some((
            f.meter_conf,
            s.meter_conf,
            s.beats,
            s.meter_conf >= f.meter_conf,
        ))
    };
    for n in ["Media-103301.wav", "Media-105501.wav", "Media-105710.wav"] {
        for o in real.iter().filter(|o| o.t.d.name == n) {
            if let Some((f, s, sb, g)) = guard(o.t) {
                let _ = writeln!(
                    md,
                    "| {} | {} | {} | {} | {} | {} | {f:.2} | {s:.2} | {sb} | {} | {} |",
                    n,
                    o.t.d.cell,
                    o.t.d.bpm,
                    f2(o.t.truth_bpm),
                    o.t.class,
                    o.t.d.meter_conf,
                    if g { "yes" } else { "**no**" },
                    f3(o.r_half)
                );
            }
        }
    }
    let _ = writeln!(
        md,
        "\n#### The guard on every dev track with a truth tempo, by class and drum tag\n\n| drums | class | tracks | guard passes | passes with r_half >= 0.5 | with r_half >= 0.8 |\n|---|---|---|---|---|---|"
    );
    for drums in ["yes", "no", "unknown"] {
        for class in ["ok", "double", "half", "other"] {
            let items: Vec<&&Oct<'_>> = real
                .iter()
                .filter(|o| o.t.d.drums == drums && o.t.class == class && guard(o.t).is_some())
                .collect();
            if items.is_empty() {
                continue;
            }
            let pass = |r: f64| {
                items
                    .iter()
                    .filter(|o| guard(o.t).is_some_and(|g| g.3) && o.r_half.is_some_and(|x| x >= r))
                    .count()
            };
            let _ = writeln!(
                md,
                "| {drums} | {class} | {} | {} | {} | {} |",
                items.len(),
                items
                    .iter()
                    .filter(|o| guard(o.t).is_some_and(|g| g.3))
                    .count(),
                pass(0.5),
                pass(0.8)
            );
        }
    }
    let _ = writeln!(
        md,
        "\n#### The Waltz and Viennese-waltz tracks whose class is `double`\n\n| track | cell | chart bpm | truth bpm | fast conf | slow conf | guard passes | r_half |\n|---|---|---|---|---|---|---|---|"
    );
    for o in real
        .iter()
        .filter(|o| o.t.d.cell.ends_with("Waltz") && o.t.class == "double")
    {
        if let Some((f, s, _, g)) = guard(o.t) {
            let _ = writeln!(
                md,
                "| {} | {} | {} | {} | {f:.2} | {s:.2} | {} | {} |",
                o.t.d.name,
                o.t.d.cell,
                o.t.d.bpm,
                f2(o.t.truth_bpm),
                if g { "yes" } else { "no" },
                f3(o.r_half)
            );
        }
    }
}

// ---- section: phantom drums relabelled as harmonic events (task 5) ------------------------

#[derive(Clone, Copy)]
enum Win {
    /// The measure over the whole song (what stage 1 has).
    Song,
    /// The measure over this many seconds centred on each event.
    Around(f64),
}

impl Win {
    fn name(self) -> String {
        match self {
            Win::Song => "song".into(),
            Win::Around(s) => format!("{s:.0} s"),
        }
    }
}

/// The drum weight at time `t`: the ramp of the median mid-band share over the low events within
/// the window (0 where there is none: `drum::song_measure` is 0 with no events).
fn weight_at(d: &Dump, w: Win, t: f64, p: &Params) -> f64 {
    let m = match w {
        Win::Song => d.drum_measures[0],
        Win::Around(len) => {
            let lows = &d.events.low;
            let lo = lows.partition_point(|e| e[0] < t - len / 2.0);
            let hi = lows.partition_point(|e| e[0] <= t + len / 2.0);
            metrics::median(&d.events.low_mid_share[lo..hi.max(lo)]).unwrap_or(0.0)
        }
    };
    chart_analyzer::drum::drum_weight(m, p)
}

struct Sim {
    kept: [Vec<[f64; 2]>; 3],
    /// The harmonic stream after the moved events were merged into it.
    harmonic: Vec<[f64; 2]>,
    moved: [usize; 3],
}

/// The events kept and moved when each event's strength is weighted (`strength * w >= pick_floor`
/// keeps it, the approximation `diag_sim` uses: the real `pick` also re-selects the maxima), the
/// moved ones merged into the harmonic stream unless one is within its pick gap.
fn simulate(d: &Dump, w: Option<Win>, p: &Params) -> Sim {
    let streams = [&d.events.low, &d.events.mid, &d.events.high];
    let mut sim = Sim {
        kept: [vec![], vec![], vec![]],
        harmonic: d.events.harmonic.clone(),
        moved: [0; 3],
    };
    let mut moved: Vec<[f64; 2]> = vec![];
    for (i, s) in streams.iter().enumerate() {
        for &e in s.iter() {
            let wt = w.map_or(1.0, |w| weight_at(d, w, e[0], p));
            // `pick` compares in `f32` (`v >= pick_floor`), so does this: an event of strength 0.2 stays at w = 1.
            if ((e[1] * wt) as f32) >= p.pick_floor {
                sim.kept[i].push(e);
            } else {
                sim.moved[i] += 1;
                moved.push(e);
            }
        }
    }
    moved.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let gap = p.pick_gaps[3];
    for e in moved {
        let at = sim.harmonic.partition_point(|h| h[0] < e[0]);
        let near = |k: Option<&[f64; 2]>| k.is_some_and(|h| (h[0] - e[0]).abs() <= gap);
        if !near(at.checked_sub(1).and_then(|k| sim.harmonic.get(k))) && !near(sim.harmonic.get(at))
        {
            sim.harmonic.insert(at, e);
        }
    }
    sim
}

fn times(e: &[[f64; 2]]) -> Vec<f64> {
    e.iter().map(|x| x[0]).collect()
}

/// The onset F of the harmonic stream, of the union of harmonic and mid (`eval`'s rule), and of the
/// union with the mid stream as it is before (the deletion of stage 1 leaves the harmonic stream alone).
fn smd_f(d: &Dump, sim: &Sim, mid_before: &[[f64; 2]]) -> (f64, f64, f64) {
    let f = |est: &[f64]| {
        metrics::onset_f(&d.truth_onsets, est, metrics::ONSET_WINDOW)
            .0
            .f
    };
    let harm = times(&sim.harmonic);
    let union = metrics::merge_close(
        &[harm.as_slice(), times(&sim.kept[1]).as_slice()].concat(),
        0.03,
    );
    let delete = metrics::merge_close(
        &[
            times(&d.events.harmonic).as_slice(),
            times(&sim.kept[1]).as_slice(),
        ]
        .concat(),
        0.03,
    );
    let _ = mid_before;
    (f(&harm), f(&union), f(&delete))
}

/// One SMD track's onset F: harmonic before, union before, harmonic after, union after, union
/// after with the moved events deleted.
type FRow = (f64, f64, f64, f64, f64);

fn rate(n: usize, secs: f64) -> f64 {
    n as f64 / secs.max(1e-9)
}

fn sec_relabel(trs: &[Tr], md: &mut String) {
    let p = Params::default();
    let _ = writeln!(
        md,
        "\n## 5. Phantom drums relabelled as harmonic events (dev, simulated)\n\n\
         **Simulation.** The dev tracks' charts are re-read from the `diag_pulse` dumps (events with their strengths, and the mid band's windowed percussive share at the low stream's events). \
         The drum weight is the ramp {:.4} to {:.4} (`Params::drum_a`, `drum_b`) of measure (iii), the median of that share over the low events (`drum::song_measure`). \
         An event of a percussive stream is kept when `strength * w >= {}` (`pick_floor`, the approximation of `diag_sim`: the real `pick` also re-selects maxima, so a weakened peak could let a smaller neighbour through) \
         and otherwise **moved** into the harmonic stream, unless a harmonic event lies within {} s (`pick_gaps[3]`). `windowed` weights use the same measure over the low events within a window centred on each event: \
         16 s or 8 s long (a window with no low event reads 0, so weight 0). `delete` is stage 1's rule: the moved events are dropped and not added. \
         `ev/s` are events per second of the track; a cell's number is the mean over its tracks. Onset F is `eval`'s (50 ms, truth merged within 30 ms): `harmonic` is the harmonic stream, `union` the harmonic and mid streams merged within 30 ms. \
         At w = 1 for every event the simulation gives back the chart's own events, and the check below compares its onset F with the `tracks.jsonl` rows.\n",
        p.drum_a, p.drum_b, p.pick_floor, p.pick_gaps[3]
    );
    let real: Vec<&Tr> = trs.iter().filter(|t| !t.synthetic).collect();
    // The check at w = 1.
    let mut worst = 0.0f64;
    for t in real.iter().filter(|t| !t.d.truth_onsets.is_empty()) {
        let sim = simulate(&t.d, None, &p);
        let (h, u, _) = smd_f(&t.d, &sim, &t.d.events.mid);
        for (v, key) in [(h, "onset_f_harmonic"), (u, "onset_f_union")] {
            if let Some(r) = t.num(key) {
                worst = worst.max((v - r).abs());
            }
        }
    }
    let _ = writeln!(
        md,
        "**Check**: the largest difference between the simulation at w = 1 and the stage-1 gate rows (`onset_f_harmonic`, `onset_f_union`, SMD dev) is {worst:.2e}.\n"
    );
    let variants = [Win::Song, Win::Around(16.0), Win::Around(8.0)];
    for v in variants {
        let sims: Vec<(&Tr, Sim)> = real
            .iter()
            .map(|&t| (t, simulate(&t.d, Some(v), &p)))
            .collect();
        let _ = writeln!(
            md,
            "\n### 5.{} Weight from the measure over the {}\n\n\
             | cell | drums | tracks | low / mid / high ev/s before | after | moved % (mean) | tracks with a move | with > 50 % moved | harmonic ev/s before → after |\n|---|---|---|---|---|---|---|---|---|",
            variants
                .iter()
                .position(|x| x.name() == v.name())
                .map_or(0, |i| i + 1),
            if matches!(v, Win::Song) {
                "whole song (stage 1)".to_string()
            } else {
                format!("{} window", v.name())
            }
        );
        let mut cells: BTreeMap<&str, Vec<&(&Tr, Sim)>> = BTreeMap::new();
        for s in &sims {
            cells.entry(s.0.d.cell.as_str()).or_default().push(s);
        }
        for (cell, ss) in &cells {
            let drums = &ss[0].0.d.drums;
            let per = |f: &dyn Fn(&Tr, &Sim) -> f64| {
                mean(&ss.iter().map(|(t, s)| f(t, s)).collect::<Vec<_>>())
            };
            let before = |i: usize| {
                per(&|t, _| {
                    rate(
                        [&t.d.events.low, &t.d.events.mid, &t.d.events.high][i].len(),
                        t.d.duration,
                    )
                })
            };
            let after = |i: usize| per(&|t, s| rate(s.kept[i].len(), t.d.duration));
            let moved_frac = |t: &Tr, s: &Sim| {
                let n = t.d.events.low.len() + t.d.events.mid.len() + t.d.events.high.len();
                s.moved.iter().sum::<usize>() as f64 / n.max(1) as f64
            };
            let _ = writeln!(
                md,
                "| {cell} | {drums} | {} | {} / {} / {} | {} / {} / {} | {} | {} | {} | {} → {} |",
                ss.len(),
                f2(before(0)),
                f2(before(1)),
                f2(before(2)),
                f2(after(0)),
                f2(after(1)),
                f2(after(2)),
                f2(per(&|t, s| 100.0 * moved_frac(t, s))),
                ss.iter()
                    .filter(|(_, s)| s.moved.iter().sum::<usize>() > 0)
                    .count(),
                ss.iter().filter(|(t, s)| moved_frac(t, s) > 0.5).count(),
                f2(per(&|t, _| rate(t.d.events.harmonic.len(), t.d.duration))),
                f2(per(&|t, s| rate(s.harmonic.len(), t.d.duration)))
            );
        }
        // SMD onset F.
        let _ = writeln!(
            md,
            "\nSMD onset F (dev, {} tracks) with this weight:\n\n| | before | after, relabelled | after, deleted (stage 1) | worst track change, relabelled |\n|---|---|---|---|---|",
            sims.iter()
                .filter(|(t, _)| !t.d.truth_onsets.is_empty())
                .count()
        );
        let rows: Vec<FRow> = sims
            .iter()
            .filter(|(t, _)| !t.d.truth_onsets.is_empty())
            .map(|(t, s)| {
                let base = simulate(&t.d, None, &p);
                let (bh, bu, _) = smd_f(&t.d, &base, &t.d.events.mid);
                let (ah, au, du) = smd_f(&t.d, s, &t.d.events.mid);
                (bh, bu, ah, au, du)
            })
            .collect();
        let col = |f: &dyn Fn(&FRow) -> f64| mean(&rows.iter().map(f).collect::<Vec<_>>());
        let worst = |f: &dyn Fn(&FRow) -> f64| rows.iter().map(f).fold(0.0f64, f64::min);
        let _ = writeln!(
            md,
            "| harmonic F | {} | {} | {} | {} |\n| union F | {} | {} | {} | {} |",
            f3(col(&|r| r.0)),
            f3(col(&|r| r.2)),
            f3(col(&|r| r.0)),
            f3(Some(worst(&|r| r.2 - r.0))),
            f3(col(&|r| r.1)),
            f3(col(&|r| r.3)),
            f3(col(&|r| r.4)),
            f3(Some(worst(&|r| r.3 - r.1)))
        );
        // Drum-tagged tracks touched.
        let mut touched: Vec<(&Tr, f64)> = sims
            .iter()
            .filter(|(t, _)| t.d.drums == "yes")
            .map(|(t, s)| {
                let n = t.d.events.low.len() + t.d.events.mid.len() + t.d.events.high.len();
                (*t, s.moved.iter().sum::<usize>() as f64 / n.max(1) as f64)
            })
            .filter(|x| x.1 > 0.0)
            .collect();
        touched.sort_by(|a, b| b.1.total_cmp(&a.1));
        let total_yes = sims.iter().filter(|(t, _)| t.d.drums == "yes").count();
        let _ = writeln!(
            md,
            "\nDrum = yes tracks that lose any event: {} of {total_yes}; more than half: {}; more than 10 %: {}.",
            touched.len(),
            touched.iter().filter(|x| x.1 > 0.5).count(),
            touched.iter().filter(|x| x.1 > 0.1).count()
        );
        if !touched.is_empty() {
            let _ = writeln!(
                md,
                "\n| track | cell | measure (iii) | song w | moved % |\n|---|---|---|---|---|"
            );
            for (t, f) in touched.iter().take(15) {
                let _ = writeln!(
                    md,
                    "| {} | {} | {:.4} | {:.2} | {:.1} |",
                    t.d.name,
                    t.d.cell,
                    t.d.drum_measures[0],
                    chart_analyzer::drum::drum_weight(t.d.drum_measures[0], &p),
                    100.0 * f
                );
            }
            if touched.len() > 15 {
                let _ = writeln!(md, "| … {} more | | | | |", touched.len() - 15);
            }
        }
    }
    // The synthetic mixed songs.
    let _ = writeln!(
        md,
        "\n### 5.4 `piano_then_drums` and `mixed` (synthetic)\n\nEvents per second of the percussive streams (low + mid + high), before and after, in the sections without and with drums.\n\n| song | weight | section | events/s before | events/s after | moved % | harmonic ev/s before → after |\n|---|---|---|---|---|---|---|"
    );
    for (name, parts) in [
        (
            "piano_then_drums",
            vec![
                ("piano only 0–15 s", 0.0, 15.0),
                ("with drums 15–24 s", 15.0, 24.0),
            ],
        ),
        (
            "mixed",
            vec![
                ("pad 0–4 s", 0.0, 4.0),
                ("drums 4–10 s", 4.0, 10.0),
                ("rubato piano 10–15 s", 10.0, 15.0),
                ("drums 15–19 s", 15.0, 19.0),
            ],
        ),
    ] {
        let Some(t) = trs.iter().find(|t| t.synthetic && t.d.name == name) else {
            continue;
        };
        for v in [Win::Song, Win::Around(16.0), Win::Around(8.0)] {
            let s = simulate(&t.d, Some(v), &p);
            let all: Vec<[f64; 2]> = [&t.d.events.low, &t.d.events.mid, &t.d.events.high]
                .iter()
                .flat_map(|e| e.iter().copied())
                .collect();
            let kept: Vec<[f64; 2]> = s.kept.iter().flat_map(|e| e.iter().copied()).collect();
            for (label, a, b) in &parts {
                let inn = |e: &[[f64; 2]]| e.iter().filter(|x| x[0] >= *a && x[0] < *b).count();
                let (nb, na) = (inn(&all), inn(&kept));
                let _ = writeln!(
                    md,
                    "| {name} | {} | {label} | {:.2} | {:.2} | {:.1} | {:.2} → {:.2} |",
                    v.name(),
                    rate(nb, b - a),
                    rate(na, b - a),
                    if nb == 0 {
                        0.0
                    } else {
                        100.0 * (nb - na) as f64 / nb as f64
                    },
                    rate(inn(&t.d.events.harmonic), b - a),
                    rate(inn(&s.harmonic), b - a)
                );
            }
        }
    }
}

// ---- all sections -------------------------------------------------------------------------

fn sections(trs: &[Tr], a: &Args, md: &mut String, cells_md: &mut String) -> Result<()> {
    let n_real = trs.iter().filter(|t| !t.synthetic).count();
    let _ = writeln!(
        md,
        "<!-- generated by diag_pulse_report; the reading is in REPORT.md -->\n# Tables of stage 2.0-P\n\nDev split only: {n_real} real tracks and {} synthetic songs.\n",
        trs.len() - n_real
    );
    sec_method(md);
    sec_pulse(trs, &a.out, md)?;
    sec_regions(trs, a, md, cells_md, &[(true, "pulse_band", 1.0)]);
    let mut point = String::new();
    let mut ignore = String::new();
    sec_regions(
        trs,
        a,
        &mut point,
        &mut ignore,
        &[(false, "pulse", POINT_SCALE), (false, "pulse", 1.0)],
    );
    fs::write(a.out.join("regions-pulse-point.md"), point)?;
    sec_octave(trs, md);
    sec_relabel(trs, md);
    Ok(())
}
