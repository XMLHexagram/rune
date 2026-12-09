//! `diag_sim`: offline simulation of candidate phantom-drum weights (A) and octave rules (B) on the
//! diagnostics `eval --dump-diagnostics` wrote, **dev split only**. Nothing is analysed again.
//!
//! ```text
//! diag_sim --diag DIR --tracks tracks.jsonl --out SIM.md
//! ```
//!
//! Approximation of `pick`: an event of strength `s` stays when `s × w >= pick_floor` (0.2). The
//! real `pick` also needs the peak to be a local maximum and `pick_delta` above the local mean of
//! the weighted curve; the simulation does not redo that, so it ignores (a) a weakened peak
//! letting a smaller neighbour become the maximum and (b) the mean shifting. Both can only add or
//! remove events at the margin; at `w = 1` the simulation is exact (the events are the chart's).
//! It chooses no rule; the tables are measurements.

#[allow(dead_code)]
#[path = "support/data.rs"]
mod data;
#[path = "support/metrics.rs"]
mod metrics;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::Value;

/// `pick_floor` of `Params::default()`.
const FLOOR: f64 = 0.2;
const TAUS: [f64; 6] = [0.90, 0.92, 0.94, 0.96, 0.98, 1.00];
const KS: [f64; 6] = [0.0, 0.1, 0.2, 0.5, 1.0, 2.0];

#[derive(Clone)]
struct Events {
    n: usize,
    strength: Vec<f64>,
    /// Windowed share per band at each event.
    window: [Vec<f64>; 3],
    region_mid: Vec<f64>,
}

#[derive(Clone)]
struct Track {
    name: String,
    cell: String,
    drums: String,
    duration: f64,
    bpm: f64,
    truth_bpm: Option<f64>,
    class: String,
    mid_median: f64,
    streams: [Events; 3],
    r_slow: Option<f64>,
    slow_bpm: Option<f64>,
    /// `song_feel` of the octave evidence, the value `feel_fast` reads.
    song_feel: Option<f64>,
}

fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn nums(v: &Value) -> Vec<f64> {
    v.as_array()
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default()
}

fn events(v: &Value) -> Events {
    Events {
        n: v["events"].as_u64().unwrap_or(0) as usize,
        strength: nums(&v["strength"]),
        window: [0, 1, 2].map(|b| nums(&v["window"][b])),
        region_mid: nums(&v["region_mid"]),
    }
}

/// The octave candidate of a diagnostics dump: `r_slow` and the chart's bpm moved to it.
fn octave_of(d: &Value, bpm: f64) -> (Option<f64>, Option<f64>) {
    let (mut r_slow, mut slow_bpm) = (None, None);
    if let Some(o) = d.get("octave").filter(|o| !o.is_null()) {
        let (total, b) = (nums(&o["total"]), nums(&o["bpm"]));
        let idx = |k: &str| o[k].as_u64().map(|v| v as usize);
        if let (Some(jf), Some(js), true) = (
            idx("j_final"),
            idx("j_slow"),
            o["slow_valid"].as_bool() == Some(true),
        ) {
            r_slow = Some(total[js] / (total[jf] + 1e-9));
            if bpm > 0.0 {
                slow_bpm = Some(bpm * b[js] / b[jf]);
            }
        }
    }
    (r_slow, slow_bpm)
}

/// A track from its diagnostics dump `d`.
fn track_from(
    d: &Value,
    name: &str,
    cell: &str,
    drums: &str,
    bpm: f64,
    truth_bpm: Option<f64>,
    class: &str,
) -> Result<Track> {
    let (r_slow, slow_bpm) = octave_of(d, bpm);
    Ok(Track {
        name: name.to_string(),
        cell: cell.to_string(),
        drums: drums.to_string(),
        duration: d["duration"].as_f64().context("duration")?,
        bpm,
        truth_bpm,
        class: class.to_string(),
        mid_median: nums(&d["song"]["median"]).get(1).copied().unwrap_or(0.0),
        streams: [events(&d["low"]), events(&d["mid"]), events(&d["high"])],
        r_slow,
        slow_bpm,
        song_feel: d["octave"]["song_feel"].as_f64(),
    })
}

fn load(diag: &Path, tracks: &Path) -> Result<Vec<Track>> {
    let text = fs::read_to_string(tracks)?;
    let mut out = vec![];
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let row: Value = serde_json::from_str(line)?;
        // Dev only: no other split is read.
        if str_of(&row, "split") != "dev" || row.get("error").is_some() {
            continue;
        }
        let audio = str_of(&row, "audio");
        let hash = format!("{:016x}", metrics::fnv1a(audio.as_bytes()));
        let d: Value = serde_json::from_slice(&fs::read(diag.join(format!("{hash}.json")))?)?;
        out.push(track_from(
            &d,
            audio.rsplit('/').next().unwrap_or(audio),
            str_of(&row, "cell"),
            // The owner's ruling by listening (2026-12-08) over the tag the run recorded.
            data::recorded_drums(audio, str_of(&row, "drums")),
            row.get("bpm").and_then(Value::as_f64).unwrap_or(0.0),
            row.get("truth_bpm").and_then(Value::as_f64),
            str_of(&row, "tempo_class"),
        )?);
    }
    Ok(out)
}

/// The inverse-distribution quantile of unweighted values.
fn quantile(v: &[f64], q: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    if s.is_empty() {
        return f64::NAN;
    }
    let i = ((q * s.len() as f64) - 1e-9).ceil().max(1.0) as usize;
    s[i.min(s.len()) - 1]
}

/// `clamp((m − a) / (b − a), 0, 1)`; a step at `b` when `b <= a`.
fn wmap(m: f64, a: f64, b: f64) -> f64 {
    if b <= a {
        f64::from(m >= b)
    } else {
        ((m - a) / (b - a)).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Rule {
    /// w = w_song.
    R1Song,
    /// w = w_reg.
    R1Reg,
    /// max(w_reg, sat(s / s_ref)), `s_ref` the drum p25 (0) or p50 (1).
    R2(usize),
    /// max(w_song, sat(s / s_ref)).
    R3(usize),
}

impl Rule {
    fn name(self) -> String {
        match self {
            Rule::R1Song => "R1 song".into(),
            Rule::R1Reg => "R1 region".into(),
            Rule::R2(i) => format!("R2 s_ref=drum p{}", [25, 50][i]),
            Rule::R3(i) => format!("R3 s_ref=drum p{}", [25, 50][i]),
        }
    }
}

const RULES: [Rule; 6] = [
    Rule::R1Song,
    Rule::R1Reg,
    Rule::R2(0),
    Rule::R2(1),
    Rule::R3(0),
    Rule::R3(1),
];

/// What a rule did to one track: events kept per band, events with `w < 1`, events dropped.
#[derive(Default, Clone, Copy)]
struct Effect {
    before: [usize; 3],
    after: [usize; 3],
    below_one: usize,
    dropped: usize,
}

impl Effect {
    fn total(&self) -> usize {
        self.before.iter().sum()
    }
}

struct Calib {
    pairs: [(f64, f64); 3],
    /// `s_ref[i][band]` of the drum p25 / p50 windowed share of the stream of that band.
    s_ref: [[f64; 3]; 2],
}

fn apply(t: &Track, rule: Rule, pair: (f64, f64), c: &Calib) -> Effect {
    let w_song = wmap(t.mid_median, pair.0, pair.1);
    let mut eff = Effect::default();
    for (k, e) in t.streams.iter().enumerate() {
        eff.before[k] = e.n;
        for i in 0..e.n {
            let w_reg = wmap(e.region_mid[i], pair.0, pair.1);
            // The low stream borrows the mid band's share at its events and the mid `s_ref`.
            let (band, sref_band) = if k == 0 { (1, 1) } else { (k, k) };
            let sat = |idx: usize| (e.window[band][i] / c.s_ref[idx][sref_band]).min(1.0);
            let w = match rule {
                Rule::R1Song => w_song,
                Rule::R1Reg => w_reg,
                Rule::R2(idx) => w_reg.max(sat(idx)),
                Rule::R3(idx) => w_song.max(sat(idx)),
            };
            if w < 0.9999 {
                eff.below_one += 1;
            }
            if e.strength[i] * w >= FLOOR - 1e-9 {
                eff.after[k] += 1;
            } else {
                eff.dropped += 1;
            }
        }
    }
    eff
}

fn rate(n: usize, dur: f64) -> f64 {
    n as f64 / dur.max(1e-9)
}

/// Mean of the per-track rates of one band.
fn mean_rate(rows: &[(&Track, Effect)], band: usize, after: bool) -> f64 {
    let v: Vec<f64> = rows
        .iter()
        .map(|(t, e)| {
            rate(
                if after { e.after[band] } else { e.before[band] },
                t.duration,
            )
        })
        .collect();
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

fn group_row(name: &str, rows: &[(&Track, Effect)]) -> String {
    let events: usize = rows.iter().map(|r| r.1.total()).sum();
    let below: usize = rows.iter().map(|r| r.1.below_one).sum();
    let dropped: usize = rows.iter().map(|r| r.1.dropped).sum();
    let any = rows.iter().filter(|r| r.1.dropped > 0).count();
    let pc = |x: usize| 100.0 * x as f64 / events.max(1) as f64;
    format!(
        "| {name} | {} | {:.2}/{:.2}/{:.2} | {:.2}/{:.2}/{:.2} | {:.1} | {:.1} | {any} |",
        rows.len(),
        mean_rate(rows, 0, false),
        mean_rate(rows, 1, false),
        mean_rate(rows, 2, false),
        mean_rate(rows, 0, true),
        mean_rate(rows, 1, true),
        mean_rate(rows, 2, true),
        pc(below),
        pc(dropped),
    )
}

fn within(est: f64, truth: f64) -> bool {
    (est / truth - 1.0).abs() <= metrics::TEMPO_TOL
}

/// What the octave rule does to a track: `None` when it does not fire, else
/// `(acc1 before, acc1 after, acc2 before, acc2 after)`.
fn fire(t: &Track, tau: f64, k: f64, w: f64) -> Option<(bool, bool, bool, bool)> {
    let (r, sb) = (t.r_slow?, t.slow_bpm?);
    if r < tau + k * w {
        return None;
    }
    let truth = t.truth_bpm?;
    Some((
        t.class == "ok",
        within(sb, truth),
        metrics::tempo_acc2(t.bpm, truth),
        metrics::tempo_acc2(sb, truth),
    ))
}

fn main() -> Result<()> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let (mut diag, mut tracks, mut out, mut synth) = (None, None, None, None::<PathBuf>);
    let mut balanced = None::<PathBuf>;
    let mut it = argv.into_iter();
    while let Some(k) = it.next() {
        let v = it.next().with_context(|| format!("{k} needs a value"))?;
        match k.as_str() {
            "--diag" => diag = Some(PathBuf::from(v)),
            "--tracks" => tracks = Some(PathBuf::from(v)),
            "--out" => out = Some(PathBuf::from(v)),
            "--balanced" => balanced = Some(PathBuf::from(v)),
            "--synth" => synth = Some(PathBuf::from(v)),
            other => bail!("unknown argument {other}"),
        }
    }
    let (diag, tracks, out) = (
        diag.context("--diag")?,
        tracks.context("--tracks")?,
        out.context("--out")?,
    );
    let all = load(&diag, &tracks)?;
    let of = |d: &str| -> Vec<&Track> { all.iter().filter(|t| t.drums == d).collect() };
    let (yes, no, unknown) = (of("yes"), of("no"), of("unknown"));

    // Calibration, all from dev.
    let m_no: Vec<f64> = no.iter().map(|t| t.mid_median).collect();
    let m_yes: Vec<f64> = yes.iter().map(|t| t.mid_median).collect();
    let pairs = [
        (quantile(&m_no, 0.25), quantile(&m_yes, 0.05)),
        (quantile(&m_no, 0.50), quantile(&m_yes, 0.05)),
        (quantile(&m_no, 0.75), quantile(&m_yes, 0.25)),
    ];
    let pair_names = [
        "1: (no-drum p25, drum p5)",
        "2: (no-drum p50, drum p5)",
        "3: (no-drum p75, drum p25)",
    ];
    let mut s_ref = [[0.0; 3]; 2];
    #[expect(clippy::needless_range_loop, reason = "b indexes two arrays")]
    for b in 0..3 {
        let v: Vec<f64> = yes
            .iter()
            .flat_map(|t| t.streams[b].window[b].clone())
            .collect();
        s_ref[0][b] = quantile(&v, 0.25);
        s_ref[1][b] = quantile(&v, 0.50);
    }
    let calib = Calib { pairs, s_ref };

    let mut md = String::from("# Stage 1.0 simulation: phantom weights and the octave rule\n\n");
    let _ = writeln!(
        md,
        "Dev split only ({} tracks: {} drums = yes, {} no, {} unknown). Offline, from the dumps in `{}`; the \
         analyzer was not run again. No rule is chosen here.\n",
        all.len(),
        yes.len(),
        no.len(),
        unknown.len(),
        diag.display()
    );
    let _ = writeln!(
        md,
        "## 0. Calibration (all from dev)\n\n\
         `m` is a track's song median of the mid band's frame share (frames with `P + H >= 1e-9`; the \
         dump's own definition, not loudness). Over drum=yes tracks: p5 {:.3}, p25 {:.3}, p50 {:.3}; \
         over drum=no tracks: p25 {:.3}, p50 {:.3}, p75 {:.3}.\n",
        quantile(&m_yes, 0.05),
        quantile(&m_yes, 0.25),
        quantile(&m_yes, 0.5),
        quantile(&m_no, 0.25),
        quantile(&m_no, 0.5),
        quantile(&m_no, 0.75)
    );
    let _ = writeln!(md, "| pair | a | b |\n|---|---|---|");
    for (n, p) in pair_names.iter().zip(&calib.pairs) {
        let _ = writeln!(
            md,
            "| {n} | {:.4} | {:.4}{} |",
            p.0,
            p.1,
            if p.1 <= p.0 {
                " (b ≤ a: step at b)"
            } else {
                ""
            }
        );
    }
    let _ = writeln!(
        md,
        "\n`s_ref` = the p25 / p50 of the **windowed** event share of the stream's own band, over drum=yes \
         dev events (pooled):\n\n| | low | mid | high |\n|---|---|---|---|\n| drum p25 | {:.3} | {:.3} | {:.3} |\n| drum p50 | {:.3} | {:.3} | {:.3} |\n\n\
         Low events use the mid band's windowed share at the event and the mid `s_ref`.\n\n\
         **Approximation of `pick`:** an event stays when `strength × w >= 0.2` (`pick_floor`). The real \
         `pick` also needs a local maximum and `pick_delta` (0.12) over the local mean of the weighted \
         curve, which this does not redo: a weakened peak could let a neighbour become the maximum, and \
         the mean moves. At `w = 1` it is exact. How close it is on weighted curves is not measured here; \
         that needs the analyzer (see the proposal).\n",
        s_ref[0][0], s_ref[0][1], s_ref[0][2], s_ref[1][0], s_ref[1][1], s_ref[1][2]
    );

    // ---- A ----
    let _ = writeln!(md, "## A. Phantom weighting\n");
    let mut summary = String::from(
        "### A0. Summary per rule and pair\n\n\
         drum=yes: % of events dropped, tracks with any dropped event, % events with w<1. drum=no: events/s \
         low/mid/high before → after (mean of tracks). unknown: % dropped.\n\n\
         | rule | pair | yes dropped % | yes tracks with a drop | yes w<1 % | no ev/s before | no ev/s after | no tracks with a drop | unknown dropped % |\n|---|---|---|---|---|---|---|---|---|\n",
    );
    let mut details = String::new();
    let mut effects: BTreeMap<(usize, usize), Vec<Effect>> = BTreeMap::new();
    for (ri, &rule) in RULES.iter().enumerate() {
        for (pi, &pair) in calib.pairs.iter().enumerate() {
            let eff: Vec<Effect> = all.iter().map(|t| apply(t, rule, pair, &calib)).collect();
            let rows: Vec<(&Track, Effect)> = all.iter().zip(eff.iter().copied()).collect();
            let sel = |d: &str| -> Vec<(&Track, Effect)> {
                rows.iter().filter(|r| r.0.drums == d).copied().collect()
            };
            let (ry, rn, ru) = (sel("yes"), sel("no"), sel("unknown"));
            let pct = |r: &[(&Track, Effect)], f: fn(&Effect) -> usize| {
                100.0 * r.iter().map(|x| f(&x.1)).sum::<usize>() as f64
                    / r.iter().map(|x| x.1.total()).sum::<usize>().max(1) as f64
            };
            let _ = writeln!(
                summary,
                "| {} | {} | {:.2} | {}/{} | {:.1} | {:.2}/{:.2}/{:.2} | {:.2}/{:.2}/{:.2} | {}/{} | {:.1} |",
                rule.name(),
                pi + 1,
                pct(&ry, |e| e.dropped),
                ry.iter().filter(|r| r.1.dropped > 0).count(),
                ry.len(),
                pct(&ry, |e| e.below_one),
                mean_rate(&rn, 0, false),
                mean_rate(&rn, 1, false),
                mean_rate(&rn, 2, false),
                mean_rate(&rn, 0, true),
                mean_rate(&rn, 1, true),
                mean_rate(&rn, 2, true),
                rn.iter().filter(|r| r.1.dropped > 0).count(),
                rn.len(),
                pct(&ru, |e| e.dropped),
            );
            let _ = writeln!(
                details,
                "#### {} , pair {}\n\n| group | tracks | ev/s before l/m/h | ev/s after l/m/h | w<1 % | dropped % | tracks with a drop |\n|---|---|---|---|---|---|---|",
                rule.name(),
                pair_names[pi]
            );
            for (tag, r) in [
                ("drum = yes", &ry),
                ("drum = no", &rn),
                ("drum = unknown", &ru),
            ] {
                let _ = writeln!(details, "{}", group_row(tag, r));
            }
            let mut cells: BTreeMap<(&str, &str), Vec<(&Track, Effect)>> = BTreeMap::new();
            for r in &rows {
                cells
                    .entry((r.0.drums.as_str(), r.0.cell.as_str()))
                    .or_default()
                    .push(*r);
            }
            for ((d, c), r) in &cells {
                let _ = writeln!(details, "{}", group_row(&format!("{c} ({d})"), r));
            }
            let _ = writeln!(details);
            effects.insert((ri, pi), eff);
        }
    }
    md.push_str(&summary);
    md.push_str("\nThe plan's target for solo piano is < 0.5 events/s per percussive stream.\n\n### A1. Per cell\n\n");
    md.push_str(&details);

    // ---- B ----
    let _ = writeln!(
        md,
        "## B. Octave rule: slow when `r_slow ≥ τ + k·w_song`\n\n\
         `fires` counts tracks with a valid slow candidate whose rule fires. Drum-tagged (`yes`) fires break \
         the per-track tempo-class gate, so only the points with 0 are usable. `+a/−b`: tracks Acc1 \
         wrong→right / right→wrong. Acc2 Δ: tracks whose Acc2 changed, `+a/−b` (0 by construction when the \
         slow bpm is exactly half). Tracks without a truth tempo are left out of +/− but counted in fires.\n"
    );
    for (pi, &pair) in calib.pairs.iter().enumerate() {
        let _ = writeln!(md, "### B{}. Pair {}\n", pi + 1, pair_names[pi]);
        let _ = writeln!(
            md,
            "| τ | k | yes fires | yes +/− | no fires | no +/− | unknown fires | unknown +/− | all +/− | Acc2 Δ |\n|---|---|---|---|---|---|---|---|---|---|"
        );
        let mut kmin: Vec<(f64, Option<f64>)> = vec![];
        for &tau in &TAUS {
            let mut first = None;
            for &k in &KS {
                let mut cols = vec![];
                let mut tot = ((0, 0), (0, 0));
                let mut yes_fires = 0;
                for tag in ["yes", "no", "unknown"] {
                    let (mut f, mut up, mut down) = (0, 0, 0);
                    for t in all.iter().filter(|t| t.drums == tag) {
                        let w = wmap(t.mid_median, pair.0, pair.1);
                        if let Some((b1, a1, b2, a2)) = fire(t, tau, k, w) {
                            f += 1;
                            up += usize::from(!b1 && a1);
                            down += usize::from(b1 && !a1);
                            tot.1.0 += usize::from(!b2 && a2);
                            tot.1.1 += usize::from(b2 && !a2);
                        }
                    }
                    if tag == "yes" {
                        yes_fires = f;
                    }
                    tot.0.0 += up;
                    tot.0.1 += down;
                    cols.push(format!("{f} | +{up}/−{down}"));
                }
                if yes_fires == 0 && first.is_none() {
                    first = Some(k);
                }
                let _ = writeln!(
                    md,
                    "| {tau:.2} | {k} | {} | +{}/−{} | +{}/−{} |",
                    cols.join(" | "),
                    tot.0.0,
                    tot.0.1,
                    tot.1.0,
                    tot.1.1
                );
            }
            kmin.push((tau, first));
        }
        let _ = writeln!(
            md,
            "\nSmallest k in the grid with 0 drum=yes fires: {}\n",
            kmin.iter()
                .map(|(t, k)| format!(
                    "τ={t:.2}: {}",
                    k.map_or("none".to_string(), |k| k.to_string())
                ))
                .collect::<Vec<_>>()
                .join("; ")
        );
        // per cell at (tau, kmin)
        let pts: Vec<(f64, f64)> = kmin
            .iter()
            .filter_map(|&(t, k)| k.map(|k| (t, k)))
            .collect();
        if !pts.is_empty() {
            let _ = writeln!(
                md,
                "Per cell at each τ with its smallest usable k (`fires: +/−`):\n"
            );
            let head: Vec<String> = pts.iter().map(|(t, k)| format!("τ={t:.2},k={k}")).collect();
            let _ = writeln!(
                md,
                "| cell | drums | {} |\n|---|---|{}",
                head.join(" | "),
                "---|".repeat(pts.len())
            );
            let mut cells: BTreeMap<(&str, &str), Vec<&Track>> = BTreeMap::new();
            for t in &all {
                cells
                    .entry((t.drums.as_str(), t.cell.as_str()))
                    .or_default()
                    .push(t);
            }
            for ((d, c), ts) in &cells {
                let mut line = format!("| {c} | {d} |");
                for &(tau, k) in &pts {
                    let (mut f, mut up, mut down) = (0, 0, 0);
                    for t in ts {
                        if let Some((b1, a1, _, _)) =
                            fire(t, tau, k, wmap(t.mid_median, pair.0, pair.1))
                        {
                            f += 1;
                            up += usize::from(!b1 && a1);
                            down += usize::from(b1 && !a1);
                        }
                    }
                    let _ = write!(line, " {f}: +{up}/−{down} |");
                }
                let _ = writeln!(md, "{line}");
            }
            let _ = writeln!(md);
        }
    }

    // ---- C ----
    let _ = writeln!(
        md,
        "## C. Free-rhythm piano (corpus/rubato) and the synthetic mixed case\n\n\
         Only the dev tracks are read: the dev split has 2 of the 4 rubato piano tracks (the other 2 \
         are test and were not opened). The dumps hold no mixed synthetic track (`corpus/built` has \
         drums throughout). Each row: `w_song` of the pair, `r_slow`, events/s per band (l/m/h) before and after.\n"
    );
    for t in all.iter().filter(|t| t.cell == "corpus/rubato") {
        let ev = |e: &Effect, after: bool| {
            let a = if after { e.after } else { e.before };
            format!(
                "{:.2}/{:.2}/{:.2}",
                rate(a[0], t.duration),
                rate(a[1], t.duration),
                rate(a[2], t.duration)
            )
        };
        let _ = writeln!(
            md,
            "#### {} (m = {:.4}, r_slow = {}, bpm {:.1}, truth {})\n\n| rule | pair | w_song | ev/s before | ev/s after |\n|---|---|---|---|---|",
            t.name,
            t.mid_median,
            t.r_slow.map_or("–".to_string(), |r| format!("{r:.3}")),
            t.bpm,
            t.truth_bpm.map_or("–".to_string(), |b| format!("{b:.1}")),
        );
        for (ri, &rule) in RULES.iter().enumerate() {
            for (pi, &pair) in calib.pairs.iter().enumerate() {
                let idx = all.iter().position(|x| std::ptr::eq(x, t)).unwrap_or(0);
                let e = effects[&(ri, pi)][idx];
                let _ = writeln!(
                    md,
                    "| {} | {} | {:.3} | {} | {} |",
                    rule.name(),
                    pi + 1,
                    wmap(t.mid_median, pair.0, pair.1),
                    ev(&e, false),
                    ev(&e, true)
                );
            }
        }
        let _ = writeln!(md);
    }
    let synth_tracks = sections_d_e(&mut md, &all, &calib, synth.as_deref())?;
    section_f(&mut md, &all, &synth_tracks);
    if let Some(path) = balanced {
        fs::write(&path, balanced_report(&all, &calib, &synth_tracks.0))?;
        println!("wrote {}", path.display());
    }
    fs::write(&out, md)?;
    println!("wrote {}", out.display());
    Ok(())
}

// ---- D and E: song-level measures from the events -------------------------------------------

const MEASURES: [&str; 4] = [
    "(i) median windowed mid share at mid-stream events",
    "(ii) median windowed high share at high-stream events",
    "(iii) median windowed mid share at low-stream events",
    "(iv) geometric mean of (i) and (ii)",
];
/// The synthetic songs read, and the ramp of measure (iii) with no-drum p75 (section F's `w_song`).
type SynthTracks = (Vec<Track>, (f64, f64));

/// A group of tracks of the report.
type Pick = fn(&Track) -> bool;

const D_TAUS: [f64; 3] = [0.96, 0.98, 1.00];
const D_KS: [f64; 3] = [0.2, 0.5, 1.0];

fn median_of(v: &[f64]) -> f64 {
    if v.is_empty() { 0.0 } else { quantile(v, 0.5) }
}

/// The four song-level measures of a track, from its events' windowed shares (0 with no events).
fn measures(t: &Track) -> [f64; 4] {
    let i = median_of(&t.streams[1].window[1]);
    let ii = median_of(&t.streams[2].window[2]);
    let iii = median_of(&t.streams[0].window[1]);
    [i, ii, iii, (i * ii).sqrt()]
}

/// ROC AUC of `pos` against `neg` values (unweighted tracks), ties half.
fn auc(pos: &[f64], neg: &[f64]) -> f64 {
    let mut score = 0.0;
    for &p in pos {
        for &n in neg {
            score += if p > n {
                1.0
            } else if p == n {
                0.5
            } else {
                0.0
            };
        }
    }
    score / (pos.len() * neg.len()).max(1) as f64
}

fn ramp_name(i: usize) -> &'static str {
    ["(no-drum p75, drum p5)", "(no-drum p90, drum p5)"][i]
}

/// A copy of the tracks whose `mid_median` (the song-level measure the rules read) is `values`.
fn with_measure(all: &[Track], values: &[f64]) -> Vec<Track> {
    all.iter()
        .zip(values)
        .map(|(t, &m)| Track {
            mid_median: m,
            ..t.clone()
        })
        .collect()
}

fn sections_d_e(
    md: &mut String,
    all: &[Track],
    calib: &Calib,
    synth: Option<&Path>,
) -> Result<SynthTracks> {
    let per: Vec<[f64; 4]> = all.iter().map(measures).collect();
    let tag = |d: &str, m: usize| -> Vec<f64> {
        all.iter()
            .zip(&per)
            .filter(|(t, _)| t.drums == d)
            .map(|(_, p)| p[m])
            .collect()
    };
    let _ = writeln!(
        md,
        "## D. A song-level drum measure from the events\n\n\
         Per track, the median of the **windowed** event shares (the share over the stream's own pick \
         window, as in the report's 2a). A track with no events of the stream reads 0. Tracks are \
         counted once each.\n"
    );
    let _ = writeln!(
        md,
        "### D1. Per-track distributions and AUC (drum = yes vs no)\n"
    );
    let _ = writeln!(
        md,
        "| measure | drums | tracks | p5 | p25 | p50 | p75 | p90 | p95 | AUC yes vs no |\n|---|---|---|---|---|---|---|---|---|---|"
    );
    let mut aucs = [0.0; 4];
    for (m, name) in MEASURES.iter().enumerate() {
        aucs[m] = auc(&tag("yes", m), &tag("no", m));
        for d in ["yes", "no", "unknown"] {
            let v = tag(d, m);
            let q = |x: f64| format!("{:.3}", quantile(&v, x));
            let _ = writeln!(
                md,
                "| {name} | {d} | {} | {} | {} | {} | {} | {} | {} | {} |",
                v.len(),
                q(0.05),
                q(0.25),
                q(0.5),
                q(0.75),
                q(0.9),
                q(0.95),
                if d == "yes" {
                    format!("{:.3}", aucs[m])
                } else {
                    String::new()
                }
            );
        }
    }
    let best = (0..4)
        .max_by(|&a, &b| aucs[a].total_cmp(&aucs[b]))
        .unwrap_or(0);
    let _ = writeln!(
        md,
        "\nFor reference, the frame-based median `m` of SIM section 0 has AUC {:.3}.\n",
        {
            let g = |d: &str| -> Vec<f64> {
                all.iter()
                    .filter(|t| t.drums == d)
                    .map(|t| t.mid_median)
                    .collect()
            };
            auc(&g("yes"), &g("no"))
        }
    );
    let _ = writeln!(
        md,
        "### D2. Ramps `(a, b)`\n\n| measure | ramp | a | b |\n|---|---|---|---|"
    );
    let mut ramps = [[(0.0, 0.0); 2]; 4];
    for m in 0..4 {
        let (no, yes) = (tag("no", m), tag("yes", m));
        for (r, qa) in [0.75, 0.90].into_iter().enumerate() {
            ramps[m][r] = (quantile(&no, qa), quantile(&yes, 0.05));
            let (a, b) = ramps[m][r];
            let _ = writeln!(
                md,
                "| {} | {} | {a:.4} | {b:.4}{} |",
                MEASURES[m],
                ramp_name(r),
                if b <= a { " (b ≤ a: step at b)" } else { "" }
            );
        }
    }
    let _ = writeln!(
        md,
        "\nBest AUC: **{}** ({:.3}). The tables below use it as `w_song = clamp((m − a)/(b − a), 0, 1)`.\n",
        MEASURES[best], aucs[best]
    );
    let alt = with_measure(all, &per.iter().map(|p| p[best]).collect::<Vec<_>>());
    let groups: [(&str, Pick); 6] = [
        ("drum = yes", |t| t.drums == "yes"),
        ("drum = unknown", |t| t.drums == "unknown"),
        ("smd/piano-onsets (no)", |t| t.cell == "smd/piano-onsets"),
        ("asap/piano-classical (no)", |t| {
            t.cell == "asap/piano-classical"
        }),
        ("gtzan/classical (no)", |t| t.cell == "gtzan/classical"),
        ("corpus/rubato (no)", |t| t.cell == "corpus/rubato"),
    ];
    for (r, _) in ramps[best].iter().enumerate() {
        let pair = ramps[best][r];
        let _ = writeln!(
            md,
            "### D3. R1 song with {} , ramp {} = ({:.4}, {:.4})\n",
            MEASURES[best],
            ramp_name(r),
            pair.0,
            pair.1
        );
        let eff: Vec<Effect> = alt
            .iter()
            .map(|t| apply(t, Rule::R1Song, pair, calib))
            .collect();
        let rows: Vec<(&Track, Effect)> = alt.iter().zip(eff.iter().copied()).collect();
        let _ = writeln!(
            md,
            "| group | tracks | ev/s before l/m/h | ev/s after l/m/h | w<1 % | dropped % | tracks with a drop |\n|---|---|---|---|---|---|---|"
        );
        for (name, f) in groups {
            let sel: Vec<(&Track, Effect)> = rows.iter().filter(|r| f(r.0)).copied().collect();
            let _ = writeln!(md, "{}", group_row(name, &sel));
        }
        let all_no: Vec<(&Track, Effect)> =
            rows.iter().filter(|r| r.0.drums == "no").copied().collect();
        let _ = writeln!(md, "{}\n", group_row("drum = no (all)", &all_no));

        let _ = writeln!(
            md,
            "#### D4. Octave rule with this `w_song`\n\n| τ | k | yes fires | yes +/− | no fires | no +/− | unknown fires | unknown +/− | Acc2 Δ (all) |\n|---|---|---|---|---|---|---|---|---|"
        );
        for &tau in &D_TAUS {
            for &k in &D_KS {
                let mut cols = vec![];
                let (mut a2up, mut a2down) = (0, 0);
                for d in ["yes", "no", "unknown"] {
                    let (mut f, mut up, mut down) = (0, 0, 0);
                    for t in alt.iter().filter(|t| t.drums == d) {
                        let w = wmap(t.mid_median, pair.0, pair.1);
                        if let Some((b1, a1, b2, a2)) = fire(t, tau, k, w) {
                            f += 1;
                            up += usize::from(!b1 && a1);
                            down += usize::from(b1 && !a1);
                            a2up += usize::from(!b2 && a2);
                            a2down += usize::from(b2 && !a2);
                        }
                    }
                    cols.push(format!("{f} | +{up}/−{down}"));
                }
                let _ = writeln!(
                    md,
                    "| {tau:.2} | {k} | {} | +{a2up}/−{a2down} |",
                    cols.join(" | ")
                );
            }
        }
        let _ = writeln!(md, "\n#### D5. Drum-tagged tracks with `w_song < 1`\n");
        let mut list: Vec<(&Track, f64)> = alt
            .iter()
            .filter(|t| t.drums == "yes")
            .map(|t| (t, wmap(t.mid_median, pair.0, pair.1)))
            .filter(|x| x.1 < 0.9999)
            .collect();
        list.sort_by(|a, b| a.1.total_cmp(&b.1));
        let _ = writeln!(
            md,
            "{} of {} drum tracks.\n\n| cell | track | m | w_song | r_slow |\n|---|---|---|---|---|",
            list.len(),
            alt.iter().filter(|t| t.drums == "yes").count()
        );
        for (t, w) in &list {
            let _ = writeln!(
                md,
                "| {} | {} | {:.4} | {:.3} | {} |",
                t.cell,
                t.name,
                t.mid_median,
                w,
                t.r_slow.map_or("–".to_string(), |r| format!("{r:.3}"))
            );
        }
        let _ = writeln!(md);
    }

    // ---- E ----
    let _ = writeln!(md, "## E. The synthetic genre songs\n");
    let Some(dir) = synth else {
        let _ = writeln!(md, "(no `--synth` directory given)\n");
        return Ok((vec![], ramps[2][0]));
    };
    let _ = writeln!(
        md,
        "The songs of `tests/synthetic_genres.rs`, analysed by `analyze_diag` (the test helper `read` dumps \
         their diagnostics when `DIAG_DUMP_DIR` is set). `w` is `w_song` with the best measure ({}) for each \
         ramp. Cells: `FIX` the rule fires and turns a wrong tempo right (Acc1); `BREAK` it fires and turns \
         a right one wrong; `fire` fires with no Acc1 change; `–` does not fire. Grid: τ ∈ {{0.96, 0.98, \
         1.00}} × k ∈ {{0.2, 0.5, 1}} in that order.\n",
        MEASURES[best]
    );
    let mut names: Vec<_> = fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    names.sort();
    let _ = writeln!(
        md,
        "| song | truth bpm | chart bpm | class | r_slow | m (best) | ramp | w | grid |\n|---|---|---|---|---|---|---|---|---|"
    );
    let mut read_tracks = vec![];
    for p in names {
        if p.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let v: Value = serde_json::from_slice(&fs::read(&p)?)?;
        let bpm = v["bpm"].as_f64().unwrap_or(0.0);
        let truth = v["truth_bpm"].as_f64();
        let class = truth.map_or("none", |t| metrics::tempo_class(bpm, t).name());
        let t = track_from(
            &v["diag"],
            v["name"].as_str().unwrap_or("?"),
            "synthetic",
            "no",
            bpm,
            truth,
            class,
        )?;
        let m = measures(&t)[best];
        read_tracks.push(t.clone());
        for (r, &pair) in ramps[best].iter().enumerate() {
            let w = wmap(m, pair.0, pair.1);
            let mut cells = vec![];
            for &tau in &D_TAUS {
                for &k in &D_KS {
                    cells.push(match fire(&t, tau, k, w) {
                        None => "–",
                        Some((b, a, _, _)) if !b && a => "FIX",
                        Some((b, a, _, _)) if b && !a => "BREAK",
                        Some(_) => "fire",
                    });
                }
            }
            let _ = writeln!(
                md,
                "| {} | {} | {bpm:.1} | {class} | {} | {m:.4} | {} | {w:.3} | {} |",
                t.name,
                truth.map_or("–".to_string(), |x| format!("{x:.1}")),
                t.r_slow.map_or("–".to_string(), |r| format!("{r:.3}")),
                ramp_name(r),
                cells.join(" ")
            );
        }
    }
    let _ = writeln!(md);
    Ok((read_tracks, ramps[2][0]))
}

// ---- F: a feel rule for the octave ----------------------------------------------------------

/// What the octave rule does to a track when it fires: `(acc1 before, acc1 after, acc2 before,
/// acc2 after)`; `None` without a candidate or a truth tempo.
fn effect(t: &Track) -> Option<(bool, bool, bool, bool)> {
    let (sb, truth) = (t.slow_bpm?, t.truth_bpm?);
    Some((
        t.class == "ok",
        within(sb, truth),
        metrics::tempo_acc2(t.bpm, truth),
        metrics::tempo_acc2(sb, truth),
    ))
}

/// The rule of one grid point of section F.
#[derive(Clone, Copy)]
struct FeelRule {
    tau: f64,
    /// `None`: the feel rule only; `Some(k)`: the combination with `τ + k·w_song`.
    k: Option<f64>,
    feel_max: f64,
}

impl FeelRule {
    /// Whether the rule fires on `t`, whose song-level weight is `w`.
    fn fires(&self, t: &Track, w: f64) -> bool {
        let (Some(r), Some(feel)) = (t.r_slow, t.song_feel) else {
            return false;
        };
        let by_feel = r >= self.tau && feel <= self.feel_max;
        let by_weight = self.k.is_some_and(|k| r >= self.tau + k * w);
        by_feel || by_weight
    }
}

fn section_f(md: &mut String, all: &[Track], synth: &SynthTracks) {
    let (synth, pair) = (&synth.0, synth.1);
    let w_of = |t: &Track| wmap(measures(t)[2], pair.0, pair.1);
    let feel = |d: &str| -> Vec<f64> {
        all.iter()
            .filter(|t| t.drums == d)
            .filter_map(|t| t.song_feel)
            .collect()
    };
    let _ = writeln!(
        md,
        "## F. A feel rule for the octave: slow when `r_slow ≥ τ` and `song_feel ≤ F`\n\n\
         `song_feel` is the value `feel_fast` reads (the activity-weighted mean of the windows' feel, \
         higher = faster; the existing `feel_fast` threshold is 5.8). `w_song` is measure (iii) on the \
         no-drum p75 ramp ({:.4}, {:.4}).\n\n### F1. Distribution of `song_feel` per drum tag (dev tracks)\n\n\
         | drums | tracks | p5 | p25 | p50 | p75 | p95 |\n|---|---|---|---|---|---|---|",
        pair.0, pair.1
    );
    for d in ["yes", "no", "unknown"] {
        let v = feel(d);
        let q = |x: f64| format!("{:.2}", quantile(&v, x));
        let _ = writeln!(
            md,
            "| {d} | {} | {} | {} | {} | {} | {} |",
            v.len(),
            q(0.05),
            q(0.25),
            q(0.5),
            q(0.75),
            q(0.95)
        );
    }
    let _ = writeln!(
        md,
        "\nThe synthetic songs:\n\n| song | song_feel | r_slow | w_song | class |\n|---|---|---|---|---|"
    );
    let want = [
        "piano60",
        "piano72",
        "waltz72",
        "pianissimo",
        "drums_only",
        "drums_and_piano",
        "mixed",
        "piano96",
        "rubato_piano",
        "soft_legato",
    ];
    for n in want {
        if let Some(t) = synth.iter().find(|t| t.name == n) {
            let _ = writeln!(
                md,
                "| {n} | {} | {} | {:.3} | {} |",
                t.song_feel.map_or("–".to_string(), |f| format!("{f:.2}")),
                t.r_slow.map_or("–".to_string(), |r| format!("{r:.3}")),
                w_of(t),
                t.class
            );
        }
    }

    // The grid.
    let yes_feel = feel("yes");
    let mut fs: Vec<(String, f64)> = (1..=10)
        .map(|i| {
            (
                format!("drum p{}", i * 5),
                quantile(&yes_feel, f64::from(i) * 0.05),
            )
        })
        .collect();
    fs.push(("no-drum p50".into(), quantile(&feel("no"), 0.5)));
    let taus = [0.90, 0.92, 0.94, 0.96, 0.98, 1.00];
    let rules: [(&str, Option<f64>); 3] = [
        ("feel only", None),
        ("combo k=0.2", Some(0.2)),
        ("combo k=1", Some(1.0)),
    ];
    let probe = ["piano60", "piano72", "waltz72", "pianissimo"];
    let mut good: Vec<String> = vec![];
    for (rname, k) in rules {
        let _ = writeln!(
            md,
            "\n### F2. {rname}\n\n`yes −` is a drum track turned from right to wrong. The last four columns: does the rule fire on the song, \
         and does that fix it (`FIX`), fire with no gain (`fire`), or not fire (`–`).\n\n\
         | τ | F | yes fires | yes +/− | no fires | no +/− | unknown fires | unknown +/− | Acc2 Δ | piano60 | piano72 | waltz72 | pianissimo |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|"
        );
        for &tau in &taus {
            for (fname, f) in &fs {
                let rule = FeelRule {
                    tau,
                    k,
                    feel_max: *f,
                };
                let mut cols = vec![];
                let (mut a2up, mut a2down, mut yes_down) = (0, 0, 0);
                for d in ["yes", "no", "unknown"] {
                    let (mut fired, mut up, mut down) = (0, 0, 0);
                    for t in all.iter().filter(|t| t.drums == d) {
                        if rule.fires(t, wmap(measures(t)[2], pair.0, pair.1)) {
                            if let Some((b1, a1, b2, a2)) = effect(t) {
                                up += usize::from(!b1 && a1);
                                down += usize::from(b1 && !a1);
                                a2up += usize::from(!b2 && a2);
                                a2down += usize::from(b2 && !a2);
                            }
                            fired += 1;
                        }
                    }
                    if d == "yes" {
                        yes_down = down;
                    }
                    cols.push(format!("{fired} | +{up}/−{down}"));
                }
                let mut probes = vec![];
                let mut fixes72 = false;
                for n in probe {
                    probes.push(match synth.iter().find(|t| t.name == n) {
                        Some(t) if rule.fires(t, w_of(t)) => match effect(t) {
                            Some((b, a, _, _)) if !b && a => {
                                fixes72 |= n == "piano72";
                                "FIX"
                            }
                            _ => "fire",
                        },
                        _ => "–",
                    });
                }
                if yes_down == 0 && fixes72 {
                    good.push(format!(
                        "{rname}: τ={tau:.2}, F={f:.2} ({fname}): {}",
                        cols.join(" / ")
                    ));
                }
                let _ = writeln!(
                    md,
                    "| {tau:.2} | {f:.2} ({fname}) | {} | +{a2up}/−{a2down} | {} |",
                    cols.join(" | "),
                    probes.join(" | ")
                );
            }
        }
    }
    let _ = writeln!(
        md,
        "\n### F3. Points with no drum right→wrong that fix piano72\n"
    );
    if good.is_empty() {
        let _ = writeln!(md, "None in the grid.");
    }
    for g in good {
        let _ = writeln!(md, "- {g}");
    }
    let _ = writeln!(md);
}

// ---- Cell-balanced ramp candidates ------------------------------------------------------------

/// The quantile `q` of `(value, weight)` pairs: the smallest value whose cumulative weight is at
/// least `q` of the total.
fn wquantile(v: &[(f64, f64)], q: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = s.iter().map(|p| p.1).sum();
    let mut cum = 0.0;
    for &(x, w) in &s {
        cum += w;
        if cum >= q * total - 1e-12 {
            return x;
        }
    }
    s.last().map_or(f64::NAN, |p| p.0)
}

/// Weighted ROC AUC of `pos` against `neg` (`(value, weight)`), ties half.
fn wauc(pos: &[(f64, f64)], neg: &[(f64, f64)]) -> f64 {
    let (mut score, mut total) = (0.0, 0.0);
    for &(p, wp) in pos {
        for &(n, wn) in neg {
            let w = wp * wn;
            total += w;
            score += w * if p > n {
                1.0
            } else if p == n {
                0.5
            } else {
                0.0
            };
        }
    }
    score / total.max(1e-12)
}

/// Each track's value of measure `m` with a weight of `1 / (tracks of its cell)`: every cell
/// weighs the same.
fn balanced(all: &[Track], per: &[[f64; 4]], drums: &str, m: usize) -> Vec<(f64, f64)> {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for t in all.iter().filter(|t| t.drums == drums) {
        *count.entry(t.cell.as_str()).or_default() += 1;
    }
    all.iter()
        .zip(per)
        .filter(|(t, _)| t.drums == drums)
        .map(|(t, p)| (p[m], 1.0 / count[t.cell.as_str()] as f64))
        .collect()
}

fn balanced_report(all: &[Track], calib: &Calib, synth: &[Track]) -> String {
    let per: Vec<[f64; 4]> = all.iter().map(measures).collect();
    let mut md = String::from("# Cell-balanced ramp candidates for the drum weight\n\n");
    let cells = |d: &str| {
        all.iter()
            .filter(|t| t.drums == d)
            .map(|t| t.cell.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    };
    let _ = writeln!(
        md,
        "Dev only, from the dumps in `diag2` (no analyzer run). Every **cell** weighs the same: a track's weight is 1 / (tracks in its cell), \
         over {} drum=yes cells and {} drum=no cells (SMD, ASAP, GTZAN classical, corpus rubato; the rubato cell has 2 tracks and weighs as much as the others). \
         Measures: (i) median windowed mid share at mid-stream events, (iii) the same at low-stream events, (iv) geometric mean of (i) and the high share at high-stream events. \
         `w = clamp((m − a)/(b − a), 0, 1)`.\n",
        cells("yes"),
        cells("no")
    );
    let ms = [0usize, 2, 3];
    let _ = writeln!(
        md,
        "## 1. Quantiles and AUC\n\n| measure | yes p1 | yes p2 | yes p5 | no p50 | no p75 | AUC (tracks) | AUC (cell-balanced) |\n|---|---|---|---|---|---|---|---|"
    );
    let mut ramps: Vec<(usize, f64, f64)> = vec![];
    for &m in &ms {
        let (yes, no) = (balanced(all, &per, "yes", m), balanced(all, &per, "no", m));
        let (yt, nt): (Vec<f64>, Vec<f64>) = (
            all.iter()
                .zip(&per)
                .filter(|(t, _)| t.drums == "yes")
                .map(|(_, p)| p[m])
                .collect(),
            all.iter()
                .zip(&per)
                .filter(|(t, _)| t.drums == "no")
                .map(|(_, p)| p[m])
                .collect(),
        );
        let q = |v: &[(f64, f64)], x: f64| wquantile(v, x);
        let _ = writeln!(
            md,
            "| {} | {:.4} | {:.4} | {:.4} | {:.4} | {:.4} | {:.3} | {:.3} |",
            MEASURES[m],
            q(&yes, 0.01),
            q(&yes, 0.02),
            q(&yes, 0.05),
            q(&no, 0.5),
            q(&no, 0.75),
            auc(&yt, &nt),
            wauc(&yes, &no)
        );
        ramps.push((m, q(&no, 0.75), q(&yes, 0.02)));
    }
    // Candidates.
    let _ = writeln!(
        md,
        "\n## 2. Candidates: share of dev drum tracks with `w < 1`, and the drum=no rate after R1\n\n\
         `a` is the cell-balanced no-drum quantile, `b` the cell-balanced drum quantile. Protocol: at most 1 % of dev drum tracks with `w < 1`; \
         among those that pass, the lowest rate on drum=no. Rates are events/s low/mid/high, mean of tracks.\n\n\
         | measure | a | b | ramp | drum tracks w<1 | drum events dropped % | no: all | SMD | ASAP | gtzan/classical | rubato |\n|---|---|---|---|---|---|---|---|---|---|---|"
    );
    let rate = |rows: &[(&Track, Effect)]| {
        format!(
            "{:.2}/{:.2}/{:.2}",
            mean_rate(rows, 0, true),
            mean_rate(rows, 1, true),
            mean_rate(rows, 2, true)
        )
    };
    for &m in &ms {
        let (yes, no) = (balanced(all, &per, "yes", m), balanced(all, &per, "no", m));
        let alt = with_measure(all, &per.iter().map(|p| p[m]).collect::<Vec<_>>());
        for (an, aq) in [("no p50", 0.5), ("no p75", 0.75)] {
            for (bn, bq) in [("yes p1", 0.01), ("yes p2", 0.02), ("yes p5", 0.05)] {
                let pair = (wquantile(&no, aq), wquantile(&yes, bq));
                let rows: Vec<(&Track, Effect)> = alt
                    .iter()
                    .map(|t| (t, apply(t, Rule::R1Song, pair, calib)))
                    .collect();
                let drum: Vec<_> = rows
                    .iter()
                    .filter(|r| r.0.drums == "yes")
                    .copied()
                    .collect();
                let below = drum
                    .iter()
                    .filter(|r| wmap(r.0.mid_median, pair.0, pair.1) < 0.9999)
                    .count();
                let ev: usize = drum.iter().map(|r| r.1.total()).sum();
                let dropped: usize = drum.iter().map(|r| r.1.dropped).sum();
                let pick = |f: &dyn Fn(&Track) -> bool| -> Vec<(&Track, Effect)> {
                    rows.iter().filter(|r| f(r.0)).copied().collect()
                };
                let nod = pick(&|t| t.drums == "no");
                let cell = |c: &'static str| rate(&pick(&move |t| t.cell == c));
                let _ = writeln!(
                    md,
                    "| {} | {an} | {bn} | ({:.4}, {:.4}) | {:.1} % ({below}/{}) | {:.2} | {} | {} | {} | {} | {} |",
                    MEASURES[m],
                    pair.0,
                    pair.1,
                    100.0 * below as f64 / drum.len().max(1) as f64,
                    drum.len(),
                    100.0 * dropped as f64 / ev.max(1) as f64,
                    rate(&nod),
                    cell("smd/piano-onsets"),
                    cell("asap/piano-classical"),
                    cell("gtzan/classical"),
                    cell("corpus/rubato")
                );
            }
        }
    }
    // Synthetic songs at the requested ramp.
    let short = |m: usize| MEASURES[m].split(' ').next().unwrap_or("");
    let _ = writeln!(
        md,
        "\n## 3. The synthetic songs at the ramp (no-drum balanced p75, drum balanced p2)\n\n| song | class |{}\n|---|---|{}",
        ramps
            .iter()
            .map(|r| format!(" m {0} | w {0} |", short(r.0)))
            .collect::<String>(),
        "---|---|".repeat(ramps.len())
    );
    for t in synth {
        let ps = measures(t);
        let cols: String = ramps
            .iter()
            .map(|&(m, a, b)| format!(" {:.4} | {:.3} |", ps[m], wmap(ps[m], a, b)))
            .collect();
        let _ = writeln!(md, "| {} | {} |{cols}", t.name, t.class);
    }
    let _ = writeln!(
        md,
        "\nRamps: {}.",
        ramps
            .iter()
            .map(|&(m, a, b)| format!("{} ({a:.4}, {b:.4})", short(m)))
            .collect::<Vec<_>>()
            .join("; ")
    );
    md
}
