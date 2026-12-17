//! `diag_report`: reads the diagnostics `eval --dump-diagnostics` wrote, with the `tracks.jsonl` of
//! the same run (cells, split, drum tag, tempo class against the truth), and writes the Markdown
//! tables stage 1 needs for its two class-D numbers, on the **dev** split only (the split is the
//! `split` field of each row; a test track is never read).
//!
//! ```text
//! diag_report --diag DIR --tracks tracks.jsonl --out REPORT.md
//! ```
//!
//! - For the octave tie threshold τ: the distribution of `r_slow` and `r_fast` per cell and per
//!   drum tag, the share of tracks whose truth tempo is the slow candidate by `r_slow`, and, per
//!   threshold, how many tracks the rule "pick slow when `r_slow >= τ`" turns from wrong to right
//!   and from right to wrong. The rule is recomputed from the dumped totals; nothing is analysed
//!   again.
//! - For the share reference `s_ref`: per band, the distribution of the within-band percussive
//!   share at the stream's events on cells with drums against cells without, the ROC AUC of the
//!   share as a drum / no-drum classifier, and the share that 95 % of the events of drum cells
//!   reach.
//!
//! It chooses nothing: the numbers are tables, and the reading is for the report's reader.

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

/// `(value, weight)` pairs.
type Weighted = Vec<(f64, f64)>;

/// The thresholds of the τ table: 0.70 to 1.00 in 0.02 steps.
fn thresholds() -> Vec<f64> {
    (0..=15).map(|i| 0.70 + 0.02 * f64::from(i)).collect()
}

const BANDS: [&str; 3] = ["low", "mid", "high"];
/// The quantiles of every distribution.
const QS: [f64; 5] = [0.05, 0.25, 0.5, 0.75, 0.95];

/// One dev track: its row and its diagnostics.
struct Track {
    cell: String,
    drums: String,
    bpm: f64,
    truth_bpm: Option<f64>,
    class: String,
    diag: Value,
}

fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn nums(v: &Value) -> Vec<f64> {
    v.as_array()
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default()
}

/// The quantile `q` of `(value, weight)` pairs: the smallest value whose cumulative weight is at
/// least `q` of the total (the inverse of the weighted distribution function).
fn quantile(sorted: &[(f64, f64)], q: f64) -> Option<f64> {
    let total: f64 = sorted.iter().map(|p| p.1).sum();
    if sorted.is_empty() || total <= 0.0 {
        return None;
    }
    let mut cum = 0.0;
    for &(v, w) in sorted {
        cum += w;
        if cum >= q * total - 1e-12 {
            return Some(v);
        }
    }
    sorted.last().map(|p| p.0)
}

fn sorted_pairs(mut v: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

fn unweighted(v: &[f64]) -> Vec<(f64, f64)> {
    sorted_pairs(v.iter().map(|&x| (x, 1.0)).collect())
}

fn f3(v: Option<f64>) -> String {
    v.map_or("–".into(), |x| format!("{x:.3}"))
}

/// `n | p5 | p25 | p50 | p75 | p95` cells.
fn dist_cells(sorted: &[(f64, f64)]) -> String {
    let qs: Vec<String> = QS.iter().map(|&q| f3(quantile(sorted, q))).collect();
    format!("{} | {}", sorted.len(), qs.join(" | "))
}

/// The ROC AUC of `pos` against `neg` (`(value, weight)`): the weighted chance that a positive
/// is above a negative, ties counting half.
fn auc(pos: &[(f64, f64)], neg: &[(f64, f64)]) -> Option<f64> {
    let (wp, wn): (f64, f64) = (pos.iter().map(|p| p.1).sum(), neg.iter().map(|p| p.1).sum());
    if wp <= 0.0 || wn <= 0.0 {
        return None;
    }
    let neg = sorted_pairs(neg.to_vec());
    // Prefix sums of the negatives' weight, to count below and equal by binary search.
    let mut cum = Vec::with_capacity(neg.len() + 1);
    cum.push(0.0);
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

fn weighted_share_at_or_above(sorted: &[(f64, f64)], x: f64) -> Option<f64> {
    let total: f64 = sorted.iter().map(|p| p.1).sum();
    (total > 0.0).then(|| sorted.iter().filter(|p| p.0 >= x).map(|p| p.1).sum::<f64>() / total)
}

fn load(diag_dir: &Path, tracks: &Path) -> Result<(Vec<Track>, usize, usize)> {
    let text = fs::read_to_string(tracks).with_context(|| tracks.display().to_string())?;
    let (mut out, mut other_split, mut missing) = (vec![], 0, 0);
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let row: Value = serde_json::from_str(line)?;
        // Dev only: a row of another split is never read, nor is its diagnostics file.
        if str_of(&row, "split") != "dev" {
            other_split += 1;
            continue;
        }
        if row.get("error").is_some() {
            missing += 1;
            continue;
        }
        let audio = str_of(&row, "audio");
        let name = format!("{:016x}", metrics::fnv1a(audio.as_bytes()));
        let Ok(bytes) = fs::read(diag_dir.join(format!("{name}.json"))) else {
            missing += 1;
            continue;
        };
        out.push(Track {
            cell: str_of(&row, "cell").to_string(),
            // The owner's ruling by listening (2026-12-08) over the tag the run recorded.
            drums: data::recorded_drums(audio, str_of(&row, "drums")).to_string(),
            bpm: row.get("bpm").and_then(Value::as_f64).unwrap_or(0.0),
            truth_bpm: row.get("truth_bpm").and_then(Value::as_f64),
            class: str_of(&row, "tempo_class").to_string(),
            diag: serde_json::from_slice(&bytes)?,
        });
    }
    Ok((out, other_split, missing))
}

/// What the octave evidence of a track says about its slow and fast candidates.
struct Octave {
    r_slow: Option<f64>,
    r_fast: Option<f64>,
    /// The chart's bpm moved to the slow candidate: `bpm * bpm[j_slow] / bpm[j_final]`.
    slow_bpm: Option<f64>,
    feel_fast: bool,
}

fn octave(t: &Track) -> Option<Octave> {
    let o = t.diag.get("octave").filter(|o| !o.is_null())?;
    let total = nums(&o["total"]);
    let bpm = nums(&o["bpm"]);
    let idx = |k: &str| o[k].as_u64().map(|v| v as usize);
    let (jf, js, jq) = (idx("j_final")?, idx("j_slow")?, idx("j_fast")?);
    let at = |v: &[f64], j: usize| v.get(j).copied();
    let base = at(&total, jf)?;
    // The ratio is recomputed from the totals, as the report promises.
    let ratio = |j: usize| at(&total, j).map(|x| x / (base + 1e-9));
    let slow_valid = o["slow_valid"].as_bool().unwrap_or(false);
    let fast_valid = o["fast_valid"].as_bool().unwrap_or(false);
    Some(Octave {
        r_slow: if slow_valid { ratio(js) } else { None },
        r_fast: if fast_valid { ratio(jq) } else { None },
        slow_bpm: if slow_valid && t.bpm > 0.0 {
            at(&bpm, js).zip(at(&bpm, jf)).map(|(s, f)| t.bpm * s / f)
        } else {
            None
        },
        feel_fast: o["feel_fast_fired"].as_bool().unwrap_or(false),
    })
}

fn within(est: f64, truth: f64) -> bool {
    (est / truth - 1.0).abs() <= metrics::TEMPO_TOL
}

/// Markdown of the τ part.
fn tau_report(tracks: &[Track], out: &mut String) {
    let _ = writeln!(out, "## 1. τ: the octave tie\n");
    let _ = writeln!(
        out,
        "`r_slow = total[slow] / total[j]` and `r_fast = total[fast] / total[j]`, where `j` is the lag \
         the analyzer ends with (today's choice, after the prior and `feel_fast`), `slow` the lag \
         nearest twice its period (half its bpm) and `fast` the lag nearest half its period. A \
         candidate counts only when its lag (twice or half the choice's) is within half a frame of the \
         lags searched (the lag range may end first). Totals are the whole-song window scores before the prior. \
         Tracks: dev only.\n"
    );
    let evid: Vec<(&Track, Octave)> = tracks
        .iter()
        .filter_map(|t| octave(t).map(|o| (t, o)))
        .collect();
    let _ = writeln!(
        out,
        "{} dev tracks have a tempo (octave evidence); {} of them had the `feel_fast` rule fire.\n",
        evid.len(),
        evid.iter().filter(|e| e.1.feel_fast).count()
    );

    // 1a. distributions
    let mut by: BTreeMap<String, Vec<&(&Track, Octave)>> = BTreeMap::new();
    for e in &evid {
        by.entry(format!("drum = {}", e.0.drums))
            .or_default()
            .push(e);
        by.entry(format!("cell {} (drum = {})", e.0.cell, e.0.drums))
            .or_default()
            .push(e);
    }
    let _ = writeln!(out, "### 1a. Distribution of `r_slow` and `r_fast`\n");
    let _ = writeln!(
        out,
        "| group | tracks | r_slow n | p5 | p25 | p50 | p75 | p95 | r_fast n | p5 | p25 | p50 | p75 | p95 |\n\
         |---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
    );
    for (name, es) in &by {
        let slow: Vec<f64> = es.iter().filter_map(|e| e.1.r_slow).collect();
        let fast: Vec<f64> = es.iter().filter_map(|e| e.1.r_fast).collect();
        let _ = writeln!(
            out,
            "| {name} | {} | {} | {} |",
            es.len(),
            dist_cells(&unweighted(&slow)),
            dist_cells(&unweighted(&fast))
        );
    }

    // 1b. truth is the slow candidate, by r_slow
    let bins: [(f64, f64); 6] = [
        (0.0, 0.5),
        (0.5, 0.7),
        (0.7, 0.8),
        (0.8, 0.9),
        (0.9, 1.0),
        (1.0, f64::INFINITY),
    ];
    let bin_name = |b: (f64, f64)| {
        if b.1.is_infinite() {
            format!("≥ {:.1}", b.0)
        } else {
            format!("[{:.1}, {:.1})", b.0, b.1)
        }
    };
    let _ = writeln!(
        out,
        "\n### 1b. Share of tracks whose truth tempo is the slow candidate, by `r_slow`\n\n\
         Truth is the slow candidate when the chart's bpm scaled to it (`bpm × bpm[slow] / bpm[j]`) \
         is within 4 % of the truth tempo (the median inter-beat interval of the truth beats). \
         Each cell reads `truth-slow / n` (`today ok`: the chart's tempo class is `ok`). Only \
         tracks with a truth tempo and a valid slow candidate.\n"
    );
    let mut head = String::from("| group |");
    let mut sep = String::from("|---|");
    for b in bins {
        let _ = write!(head, " {} |", bin_name(b));
        sep.push_str("---|");
    }
    let _ = writeln!(out, "{head}\n{sep}");
    let mut by_tag: BTreeMap<String, Vec<(&Track, f64, bool)>> = BTreeMap::new();
    for (t, o) in &evid {
        let (Some(truth), Some(r), Some(sb)) = (t.truth_bpm, o.r_slow, o.slow_bpm) else {
            continue;
        };
        let slow = within(sb, truth);
        by_tag
            .entry(format!("drum = {}", t.drums))
            .or_default()
            .push((t, r, slow));
        by_tag
            .entry(format!("cell {} (drum = {})", t.cell, t.drums))
            .or_default()
            .push((t, r, slow));
    }
    for (name, v) in &by_tag {
        let mut line = format!("| {name} |");
        for b in bins {
            let sel: Vec<_> = v.iter().filter(|x| x.1 >= b.0 && x.1 < b.1).collect();
            let slow = sel.iter().filter(|x| x.2).count();
            let ok = sel.iter().filter(|x| x.0.class == "ok").count();
            if sel.is_empty() {
                line.push_str(" – |");
            } else {
                let _ = write!(line, " {slow}/{} (ok {ok}) |", sel.len());
            }
        }
        let _ = writeln!(out, "{line}");
    }

    // 1c. the rule
    let _ = writeln!(
        out,
        "\n### 1c. The rule \"pick slow when `r_slow ≥ τ`\"\n\n\
         Per threshold: `+a/−b` is `a` tracks turned from wrong to right and `b` from right to wrong \
         (right = within 4 % of the truth tempo, Acc1). The rule moves the chart's bpm to \
         `bpm × bpm[slow] / bpm[j]` when it fires; tracks where it does not fire keep today's \
         class. Only tracks with a truth tempo, a valid slow candidate and a chart tempo. \
         The number in brackets is how many tracks of the group fire at that τ; `n` is the \
         tracks in the group.\n"
    );
    let ths = thresholds();
    let mut head = String::from("| group | n | today ok |");
    let mut sep = String::from("|---|---|---|");
    for th in &ths {
        let _ = write!(head, " {th:.2} |");
        sep.push_str("---|");
    }
    let _ = writeln!(out, "{head}\n{sep}");
    for (name, v) in &by_tag {
        let ok = v.iter().filter(|x| x.0.class == "ok").count();
        let mut line = format!("| {name} | {} | {ok} |", v.len());
        for &th in &ths {
            let (mut up, mut down, mut fires) = (0, 0, 0);
            for (t, r, _) in v {
                if *r < th {
                    continue;
                }
                fires += 1;
                let truth = t.truth_bpm.unwrap_or(f64::NAN);
                let sb = octave(t).and_then(|o| o.slow_bpm).unwrap_or(f64::NAN);
                let (was, now) = (t.class == "ok", within(sb, truth));
                match (was, now) {
                    (false, true) => up += 1,
                    (true, false) => down += 1,
                    _ => {}
                }
            }
            let _ = write!(line, " +{up}/−{down} ({fires}) |");
        }
        let _ = writeln!(out, "{line}");
    }
    let _ = writeln!(
        out,
        "\nNote: `tempo_class` `ok` means the chart's bpm is within 4 % of the truth; `half` and \
         `double` are the neighbouring octaves. The rule can only turn a track right when its \
         truth is the slow candidate."
    );
}

/// Per band: the events' shares of the percussive streams (own band), as `(value, weight)` with
/// weight 1 (events pooled) and `1 / n` (each track counts once).
fn event_pairs(tracks: &[&Track], band: usize, kind: &str, stream: &str) -> (Weighted, Weighted) {
    let (mut pooled, mut equal) = (vec![], vec![]);
    for t in tracks {
        let e = &t.diag[stream];
        let v = nums(&e[kind][band]);
        let w = 1.0 / v.len().max(1) as f64;
        for x in v {
            pooled.push((x, 1.0));
            equal.push((x, w));
        }
    }
    (pooled, equal)
}

/// Markdown of the `s_ref` part.
fn sref_report(tracks: &[Track], out: &mut String) {
    let yes: Vec<&Track> = tracks.iter().filter(|t| t.drums == "yes").collect();
    let no: Vec<&Track> = tracks.iter().filter(|t| t.drums == "no").collect();
    let _ = writeln!(out, "\n## 2. `s_ref`: the within-band percussive share\n");
    let _ = writeln!(
        out,
        "The share is `P_b / (P_b + H_b)` of the HPSS energies in the band of the stream (low: \
         below 160 Hz, mid: 160 Hz to 4 kHz, high: from 5 kHz), at the **fine frame of the event** \
         (the frame the event was picked at: `round(t × FPS)`); \"window\" is the same share with \
         the energies summed over the stream's own pick window either side of that frame. \
         Events are those the chart keeps (after `pick`). Dev tracks only: {} with drums (tag \
         `yes`), {} without (tag `no`: SMD, ASAP, GTZAN classical and the synthetic rubato \
         piano); cells tagged `unknown` are left out. \"pooled\" counts every event once; \
         \"per track\" gives each track the same total weight.\n",
        yes.len(),
        no.len()
    );
    for kind in ["frame", "window"] {
        for (mode, pick_equal) in [("events pooled", false), ("each track once", true)] {
            let _ = writeln!(
                out,
                "### 2a. Distribution of the event share ({kind}, {mode})\n"
            );
            let _ = writeln!(
                out,
                "| band | drums | events | p5 | p25 | p50 | p75 | p95 |\n|---|---|---|---|---|---|---|---|"
            );
            for (b, name) in BANDS.iter().enumerate() {
                for (tag, set) in [("yes", &yes), ("no", &no)] {
                    let (pooled, equal) = event_pairs(set, b, kind, name);
                    let v = sorted_pairs(if pick_equal { equal } else { pooled });
                    let _ = writeln!(out, "| {name} | {tag} | {} |", dist_cells(&v));
                }
            }
            let _ = writeln!(out);
        }
    }

    let _ = writeln!(
        out,
        "### 2b. ROC AUC of the share as a drum / no-drum classifier, and the candidate `s_ref`\n\n\
         AUC: the chance that a random drum-cell event has a higher share than a random no-drum \
         event (0.5: no separation). Candidate `s_ref`: the share that 95 % of the drum-cell \
         events are at or above (their p5). `no ≥ s_ref` is the part of the no-drum events at or \
         above it (events the weighting would keep at weight 1); `no < s_ref` is the rest.\n"
    );
    let _ = writeln!(
        out,
        "| share | weighting | band | AUC | candidate s_ref | no-drum events ≥ s_ref | no-drum events < s_ref |\n|---|---|---|---|---|---|---|"
    );
    for kind in ["frame", "window"] {
        for (mode, pick_equal) in [("pooled", false), ("per track", true)] {
            for (b, name) in BANDS.iter().enumerate() {
                let (yp, ye) = event_pairs(&yes, b, kind, name);
                let (np, ne) = event_pairs(&no, b, kind, name);
                let (y, n) = if pick_equal { (ye, ne) } else { (yp, np) };
                let ys = sorted_pairs(y.clone());
                let ns = sorted_pairs(n.clone());
                let s = quantile(&ys, 0.05);
                let above = s.and_then(|s| weighted_share_at_or_above(&ns, s));
                let _ = writeln!(
                    out,
                    "| {kind} | {mode} | {name} | {} | {} | {} | {} |",
                    f3(auc(&y, &n)),
                    f3(s),
                    f3(above),
                    f3(above.map(|a| 1.0 - a)),
                );
            }
        }
    }

    // Per cell.
    let _ = writeln!(
        out,
        "\n### 2c. Per cell (frame share, events pooled)\n\n\
         | cell | drums | tracks | band | events | p5 | p25 | p50 | p75 | p95 |\n|---|---|---|---|---|---|---|---|---|---|"
    );
    let mut cells: BTreeMap<(&str, &str), Vec<&Track>> = BTreeMap::new();
    for t in tracks {
        cells
            .entry((t.drums.as_str(), t.cell.as_str()))
            .or_default()
            .push(t);
    }
    for ((drums, cell), ts) in &cells {
        for (b, name) in BANDS.iter().enumerate() {
            let v = sorted_pairs(event_pairs(ts, b, "frame", name).0);
            let _ = writeln!(
                out,
                "| {cell} | {drums} | {} | {name} | {} |",
                ts.len(),
                dist_cells(&v)
            );
        }
    }

    // Song medians.
    let _ = writeln!(
        out,
        "\n### 2d. The whole-song median of each band's share (per track, over the frames with sound)\n\n\
         | drums | band | tracks | p5 | p25 | p50 | p75 | p95 |\n|---|---|---|---|---|---|---|---|"
    );
    for (tag, set) in [("yes", &yes), ("no", &no)] {
        for (b, name) in BANDS.iter().enumerate() {
            let v: Vec<f64> = set
                .iter()
                .filter_map(|t| nums(&t.diag["song"]["median"]).get(b).copied())
                .collect();
            let _ = writeln!(out, "| {tag} | {name} | {} |", dist_cells(&unweighted(&v)));
        }
    }

    // Phantom check.
    let _ = writeln!(
        out,
        "\n### 2e. The phantom check: the same share at the harmonic stream's events\n\n\
         The harmonic stream's events (from 250 Hz) read in each band (frame share, events pooled). \
         On a pad or a piano they should sit where the percussive streams' phantom events sit.\n\n\
         | drums | band | events | p5 | p25 | p50 | p75 | p95 |\n|---|---|---|---|---|---|---|---|"
    );
    for (tag, set) in [("yes", &yes), ("no", &no)] {
        for (b, name) in BANDS.iter().enumerate() {
            let v = sorted_pairs(event_pairs(set, b, "frame", "harmonic").0);
            let _ = writeln!(out, "| {tag} | {name} | {} |", dist_cells(&v));
        }
    }
}

fn main() -> Result<()> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let (mut diag, mut tracks, mut out) = (None, None, None);
    let mut it = argv.into_iter();
    while let Some(k) = it.next() {
        let v = it.next().with_context(|| format!("{k} needs a value"))?;
        match k.as_str() {
            "--diag" => diag = Some(PathBuf::from(v)),
            "--tracks" => tracks = Some(PathBuf::from(v)),
            "--out" => out = Some(PathBuf::from(v)),
            other => bail!("unknown argument {other}; see the top of diag_report.rs"),
        }
    }
    let (diag, tracks, out) = (
        diag.context("--diag is needed")?,
        tracks.context("--tracks is needed")?,
        out.context("--out is needed")?,
    );
    let (loaded, other_split, missing) = load(&diag, &tracks)?;
    let mut md = String::from("# Stage 1.0 diagnostics report\n\n");
    let _ = writeln!(
        md,
        "Dev split only. {} dev tracks read; {other_split} rows of other splits left unread; \
         {missing} dev rows had no diagnostics file or failed. Diagnostics: `{}`, rows: `{}`.\n\n\
         This report chooses no value. The tables are measurements; my reading is a proposal in the \
         hand-back.\n",
        loaded.len(),
        diag.display(),
        tracks.display()
    );
    tau_report(&loaded, &mut md);
    sref_report(&loaded, &mut md);
    fs::write(&out, md)?;
    println!("wrote {}", out.display());
    Ok(())
}
