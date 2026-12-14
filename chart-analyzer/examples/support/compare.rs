//! `eval compare BASE NEW`: the stage gate. It compares two `tracks.jsonl` files track by track
//! and prints Markdown that a stage report can paste, ending with `RESULT: PASS` or `RESULT: FAIL`
//! (and the exit code says the same).
//!
//! ```text
//! eval compare BASE NEW [--base-charts DIR --new-charts DIR] [--subset test|dev|all]
//!                       [--out FILE] [--no-charts] [--pool]
//! eval compare BASE NEW --strict [--base-charts DIR --new-charts DIR]
//!                       [--base-bundles DIR --new-bundles DIR]
//! ```
//!
//! `--strict` is the zero-diff gate of a refactor ([`strict`]): every row, `chart_fnv`,
//! `bundle_fnv` and dump file equal to the byte, and no metric reading.
//!
//! `--pool` gates the small cells together with the cell they join ([`POOLED_CELLS`]: the stage P
//! design R2-5); they are reported on their own and do not gate on their own.
//!
//! What it checks (a FAIL line each, per cell where it applies; cells are the gating cells: a
//! sub-cell such as an ASAP composer, and the `*dataset` / `*all` roll-ups, are reported only):
//!
//! 1. **Integrity.** Tracks of BASE that are missing in NEW or that failed in NEW: each count
//!    above 0 is a FAIL, and the tracks are listed. (A track that drops out of the pairing would
//!    otherwise raise the means by leaving.) A track of a drum-tagged cell that got no beat in NEW
//!    while BASE had some is a FAIL too. On other cells that is no FAIL (stages 1b and 2 are meant
//!    to take false beats off pads and free rhythm) but is listed, per cell, with the tracks.
//!    `--subset` defaults to `test` (acceptance is read on test; sweeps read dev).
//! 2. **Drum cells** (cells tagged with drums, [`DRUM_CELL_RULES`]): the tempo class is the same
//!    on every track, the beat agreement (beat F of the new beats against BASE's beats, from
//!    `--dump-charts`) is at least 0.98 on every track, and the lower bound of the paired
//!    difference of beat F is at least -0.01. Without chart folders the agreement cannot be
//!    checked, which is a FAIL (waive it with `--no-charts`).
//! 3. **Non-inferiority.** For each metric of [`GATES`], the lower bound of the paired 95 %
//!    interval of (NEW - BASE) is at least -delta (for a lower-is-better metric, the upper bound
//!    is at most +delta). A cell with fewer than 4 paired tracks has no interval and is listed
//!    as not gating. CPU time is reported, never gated: it follows the load of the machine
//!    (use `eval ab` for the runtime gate).
//!
//! 4. **Event loss.** A track whose low + mid + high events per second in NEW are below
//!    [`EVENT_LOSS_BELOW`] of BASE's, or whose events per second in any one of the three streams
//!    are, loses its events. Every such track of a drum-tagged cell is a
//!    FAIL (a drum track must keep its onset streams); on a cell tagged `unknown` the tracks are
//!    listed with a count and share per cell, no FAIL. Cells tagged without drums are meant to
//!    lose events (phantom drums) and are not checked.
//!
//! Also reported: per track, how many got worse by more than the metric's threshold; the
//! tempo-class transitions; the number of charts whose bytes differ (`chart_fnv`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use chart_analyzer::chart::Chart;
use serde_json::Value;

use super::metrics;
use super::{
    BOOTSTRAP_REPS, Bin, ECE_BINS, drums_of, field, group_keys, hash_of, read_rows, row_bins,
    str_field, sum_bins,
};

/// Where a metric gates (it is reported everywhere).
#[derive(Clone, Copy, PartialEq)]
enum Scope {
    All,
    /// Cells tagged with drums only.
    DrumCells,
    /// Every cell but the drum ones.
    OtherCells,
}

/// Which way a metric should move.
#[derive(Clone, Copy, PartialEq)]
enum Better {
    Higher,
    Lower,
    /// Reported, never gated.
    Neither,
}

/// One row of the gate table: the metric, where it is read, how it counts, the threshold of a
/// worse track, the non-inferiority margin `delta`, and where the number comes from.
struct Gate {
    key: &'static str,
    field: &'static str,
    /// Only on tracks tagged without drums (the phantom-drum rates).
    nodrum_only: bool,
    better: Better,
    scope: Scope,
    /// A track counts as worse when it moves the wrong way by more than this.
    worse_by: f64,
    delta: f64,
    source: &'static str,
}

const SCORE_DELTA: &str = "proposal: no number in plan-v4 (it says \"not worse\", lines 195-196); \
                           0.01 is the beat-F margin of plan-v4:191-192 applied by analogy";

/// The metrics of the tables, their directions and the margins of the non-inferiority check. The
/// line numbers are those of `plan-v4.md` (the plan of the Rune visualizer analysis work).
const GATES: &[Gate] = &[
    Gate {
        key: "beat_f",
        field: "beat_f",
        nodrum_only: false,
        better: Better::Higher,
        scope: Scope::All,
        worse_by: 0.05,
        delta: 0.01,
        source: "plan-v4:191-192 (drum cells: beat F not worse by more than 0.01); other cells by analogy",
    },
    Gate {
        key: "cmlt",
        field: "cmlt",
        nodrum_only: false,
        better: Better::Higher,
        scope: Scope::All,
        worse_by: 0.05,
        delta: 0.01,
        source: SCORE_DELTA,
    },
    Gate {
        key: "amlt",
        field: "amlt",
        nodrum_only: false,
        better: Better::Higher,
        scope: Scope::All,
        worse_by: 0.05,
        delta: 0.01,
        source: SCORE_DELTA,
    },
    Gate {
        key: "info_gain",
        field: "info_gain",
        nodrum_only: false,
        better: Better::Higher,
        scope: Scope::All,
        worse_by: 0.05,
        delta: 0.01,
        source: SCORE_DELTA,
    },
    Gate {
        key: "tempo_acc1",
        field: "tempo_acc1",
        nodrum_only: false,
        better: Better::Higher,
        scope: Scope::DrumCells,
        worse_by: 0.5,
        delta: 0.01,
        source: "gated on drum cells only, with the per-track tempo-class rule (plan-v4:191); reported elsewhere: weak-drum songs may take the slower octave on a tie (owner's decision, 2026-12-08); margin by analogy",
    },
    Gate {
        key: "tempo_acc2",
        field: "tempo_acc2",
        nodrum_only: false,
        better: Better::Higher,
        scope: Scope::OtherCells,
        worse_by: 0.5,
        delta: 0.01,
        source: "plan-v4:196 (weak-drum cells: tempo Acc2 not worse) and the owner's decision of 2026-12-08; gated on every cell but the drum ones; margin by analogy",
    },
    Gate {
        key: "down_f",
        field: "down_f",
        nodrum_only: false,
        better: Better::Higher,
        scope: Scope::All,
        worse_by: 0.05,
        delta: 0.01,
        source: "plan-v4:196 (downbeat F per cell: not worse); margin by analogy",
    },
    Gate {
        key: "onset_f_harmonic",
        field: "onset_f_harmonic",
        nodrum_only: false,
        better: Better::Higher,
        scope: Scope::All,
        worse_by: 0.05,
        delta: 0.01,
        source: SCORE_DELTA,
    },
    Gate {
        key: "onset_f_union",
        field: "onset_f_union",
        nodrum_only: false,
        better: Better::Higher,
        scope: Scope::All,
        worse_by: 0.05,
        delta: 0.01,
        source: SCORE_DELTA,
    },
    Gate {
        key: "section_p",
        field: "section_p",
        nodrum_only: false,
        better: Better::Higher,
        scope: Scope::All,
        worse_by: 0.25,
        delta: 0.01,
        source: "plan-v4:196 (section P/R per cell: not worse); margin by analogy",
    },
    Gate {
        key: "section_r",
        field: "section_r",
        nodrum_only: false,
        better: Better::Higher,
        scope: Scope::All,
        worse_by: 0.25,
        delta: 0.01,
        source: "plan-v4:196 (section P/R per cell: not worse); margin by analogy",
    },
    Gate {
        key: "phantom_low",
        field: "rate_low",
        nodrum_only: true,
        better: Better::Lower,
        scope: Scope::All,
        worse_by: 0.5,
        delta: 0.1,
        source: "proposal: events/s; 0.1 is the floor of the baseline tolerance table (plan-v4:262 asks for fewer phantom drums)",
    },
    Gate {
        key: "phantom_mid",
        field: "rate_mid",
        nodrum_only: true,
        better: Better::Lower,
        scope: Scope::All,
        worse_by: 0.5,
        delta: 0.1,
        source: "as phantom_low",
    },
    Gate {
        key: "phantom_high",
        field: "rate_high",
        nodrum_only: true,
        better: Better::Lower,
        scope: Scope::All,
        worse_by: 0.5,
        delta: 0.1,
        source: "as phantom_low",
    },
    Gate {
        key: "low_conf_share",
        field: "low_conf_share",
        nodrum_only: false,
        better: Better::Neither,
        scope: Scope::All,
        worse_by: 0.1,
        delta: 0.0,
        source: "reported only: neither direction is better (calibration is the ECE)",
    },
    Gate {
        key: "n_beats",
        field: "n_beats",
        nodrum_only: false,
        better: Better::Neither,
        scope: Scope::All,
        worse_by: f64::INFINITY,
        delta: 0.0,
        source: "reported only",
    },
    Gate {
        key: "beats_conf_ge_half",
        field: "beats_conf_ge_half",
        nodrum_only: false,
        better: Better::Neither,
        scope: Scope::All,
        worse_by: f64::INFINITY,
        delta: 0.0,
        source: "reported only",
    },
    Gate {
        key: "lead_switches_per_min",
        field: "lead_switches_per_min",
        nodrum_only: false,
        better: Better::Neither,
        scope: Scope::All,
        worse_by: f64::INFINITY,
        delta: 0.0,
        source: "reported only",
    },
    Gate {
        key: "cpu_per_minute",
        field: "cpu_per_minute",
        nodrum_only: false,
        better: Better::Neither,
        scope: Scope::All,
        worse_by: f64::INFINITY,
        delta: 0.0,
        source: "reported only: plan-v4:197 asks for <= 1.5x, measured with `eval ab`, not from two runs",
    },
];

/// The margin of the pooled ECE (lower is better), for the same check.
const ECE_DELTA: f64 = 0.01;
/// plan-v4:191-192: the beat F of drum cells is not worse by more than this.
const DRUM_BEAT_F_DELTA: f64 = 0.01;
/// plan-v4:192-193: beat agreement with the baseline on drum tracks.
const DRUM_AGREEMENT_MIN: f64 = 0.98;
/// Fewer paired tracks than this give no interval, so the cell cannot gate.
const MIN_PAIRS: usize = 4;

/// The drum-cell rules, for the table that documents them (plan-v4:190-194).
const DRUM_CELL_RULES: &str = "tempo class identical per track (plan-v4:191); beat agreement >= 0.98 per \
     track (plan-v4:192-193); lower bound of the paired difference of beat F >= -0.01 \
     (plan-v4:191-192)";

fn signed(x: f64) -> String {
    // A difference that rounds to zero is written +0.000, whatever its sign.
    if x.abs() < 0.0005 {
        "+0.000".into()
    } else {
        format!("{x:+.3}")
    }
}

/// `+0.012 [-0.003, +0.027]`, starred when the interval leaves 0.
fn cell_with_ci(mean: f64, ci: Option<(f64, f64)>, n: usize) -> String {
    if n < MIN_PAIRS {
        return format!("{} (n<{MIN_PAIRS})", signed(mean));
    }
    match ci {
        Some((lo, hi)) => {
            let star = if lo > 0.0005 || hi < -0.0005 { "*" } else { "" };
            format!("{} [{}, {}]{star}", signed(mean), signed(lo), signed(hi))
        }
        None => signed(mean),
    }
}

fn chart_beats(dir: &Path, audio: &str) -> Option<Vec<f64>> {
    let bytes = fs::read(dir.join(format!("{}.json", hash_of(audio)))).ok()?;
    let chart: Chart = serde_json::from_slice(&bytes).ok()?;
    Some(chart.beats.iter().map(|b| b.t).collect())
}

/// The reliability bins of a track in the base run and in the new one.
type BinPair = ([Bin; ECE_BINS], [Bin; ECE_BINS]);

type Pair<'a> = (&'a Value, &'a Value);

/// The paired differences (new minus base) of a metric over the pairs that have it in both.
fn diffs(ps: &[Pair], g: &Gate) -> Vec<f64> {
    ps.iter()
        .filter(|(b, _)| !g.nodrum_only || drums_of(b) == "no")
        .filter_map(|(b, n)| Some(field(n, g.field)? - field(b, g.field)?))
        .collect()
}

fn paired_ci(d: &[f64], key: &str) -> Option<(f64, f64)> {
    metrics::mean_ci(d, BOOTSTRAP_REPS, metrics::fnv1a(key.as_bytes()))
}

fn ece_stat(s: &[&BinPair]) -> Option<f64> {
    let side = |pick: fn(&BinPair) -> &[Bin; ECE_BINS]| {
        let v: Vec<&[Bin; ECE_BINS]> = s.iter().map(|p| pick(p)).collect();
        metrics::ece(&sum_bins(&v))
    };
    Some(side(|p| &p.1)? - side(|p| &p.0)?)
}

/// Small cells that gate as part of another one (stage P design R2-5): `(cell, the cell it joins)`.
/// Reported on their own, gated pooled: too few tracks for an interval of their own.
pub const POOLED_CELLS: [(&str, &str); 2] = [
    ("ballroom/Rumba-American", "ballroom/Rumba-Misc"),
    ("corpus/rubato", "corpus/built"),
];

/// The cell that `cell` is pooled into, if it is one of [`POOLED_CELLS`].
pub fn pooled_into(cell: &str) -> Option<&'static str> {
    POOLED_CELLS
        .iter()
        .find(|(from, _)| *from == cell)
        .map(|(_, to)| *to)
}

/// The cell a track gates in: its own, or the one it is pooled into.
pub fn gating_cell(cell: &str) -> &str {
    pooled_into(cell).unwrap_or(cell)
}

fn is_gating(key: &str, pool: bool) -> bool {
    !key.starts_with('*') && key.matches('/').count() < 2 && !(pool && pooled_into(key).is_some())
}

/// A short list of paths for a FAIL line.
fn listed(paths: &[String]) -> String {
    let mut s = paths.iter().take(8).cloned().collect::<Vec<_>>().join(", ");
    if paths.len() > 8 {
        s.push_str(&format!(", and {} more", paths.len() - 8));
    }
    s
}

/// A track keeps its events when NEW has at least this share of BASE's events per second.
const EVENT_LOSS_BELOW: f64 = 0.5;

/// The low, mid and high stream rates (events per second) of a row.
fn stream_rates(row: &Value) -> Option<[f64; 3]> {
    Some([
        field(row, "rate_low")?,
        field(row, "rate_mid")?,
        field(row, "rate_high")?,
    ])
}

/// A track that lost its events: its cell, audio, both rates and the chart's `drum_weight`.
struct EventLoss {
    cell: String,
    audio: String,
    base: [f64; 3],
    new: [f64; 3],
    drum_weight: Option<f64>,
}

impl EventLoss {
    /// The loss of a pair of rows, when NEW has less than [`EVENT_LOSS_BELOW`] of BASE's events, in
    /// total or in any one stream.
    fn of(base: &Value, new: &Value) -> Option<EventLoss> {
        let (b, n) = (stream_rates(base)?, stream_rates(new)?);
        let (sb, sn) = (b.iter().sum::<f64>(), n.iter().sum::<f64>());
        let total = sb > 0.0 && sn < EVENT_LOSS_BELOW * sb;
        // One stream alone may lose its events while the others keep the total up.
        let one = b
            .iter()
            .zip(&n)
            .any(|(&b, &n)| b > 0.0 && n < EVENT_LOSS_BELOW * b);
        (total || one).then(|| EventLoss {
            cell: str_field(base, "cell").to_string(),
            audio: str_field(base, "audio").to_string(),
            base: b,
            new: n,
            drum_weight: field(new, "drum_weight"),
        })
    }

    fn line(&self) -> String {
        let rates = |r: &[f64; 3]| format!("{:.2}/{:.2}/{:.2}", r[0], r[1], r[2]);
        format!(
            "| {} | {} | {} | {} | {} |",
            self.cell,
            self.audio,
            rates(&self.base),
            rates(&self.new),
            self.drum_weight
                .map_or("–".to_string(), |w| format!("{w:.3}"))
        )
    }
}

pub struct Options {
    pub charts: (Option<PathBuf>, Option<PathBuf>),
    pub subset: String,
    pub waive_charts: bool,
    /// Gate the cells of [`POOLED_CELLS`] as part of the cell they join (and report them alone).
    pub pool: bool,
}

/// The Markdown report of [`compare`], and the FAIL lines it ends with.
pub struct Report {
    pub text: String,
    pub fails: Vec<String>,
}

impl Report {
    pub fn pass(&self) -> bool {
        self.fails.is_empty()
    }
}

/// The Markdown report, and whether it passes.
pub fn compare(base: &Path, new: &Path, o: &Options) -> Result<(String, bool)> {
    let r = report(base, new, o)?;
    let pass = r.pass();
    Ok((r.text, pass))
}

/// [`compare`] with the FAIL lines kept apart (a caller may waive some by name).
pub fn report(base: &Path, new: &Path, o: &Options) -> Result<Report> {
    let (rows_b, rows_n) = (read_rows(base)?, read_rows(new)?);
    let by_audio: BTreeMap<&str, &Value> =
        rows_n.iter().map(|r| (str_field(r, "audio"), r)).collect();
    let mut fails: Vec<String> = vec![];
    let (mut missing, mut failed, mut lost_beats): (Vec<String>, Vec<String>, Vec<String>) =
        (vec![], vec![], vec![]);
    // Tracks that went to 0 beats on cells that are not drum-tagged: listed, no FAIL.
    let mut lost_other: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let (mut lost_drum, mut lost_unknown): (Vec<EventLoss>, Vec<EventLoss>) = (vec![], vec![]);
    let mut pairs: Vec<Pair> = vec![];
    let mut base_failed = 0usize;
    for b in &rows_b {
        // The split is NEW's (the current one); BASE may predate a change of the split.
        let split = by_audio
            .get(str_field(b, "audio"))
            .map_or_else(|| str_field(b, "split"), |n| str_field(n, "split"));
        if o.subset != "all" && split != o.subset {
            continue;
        }
        if b.get("error").is_some() {
            base_failed += 1;
            continue;
        }
        let audio = str_field(b, "audio").to_string();
        match by_audio.get(audio.as_str()) {
            None => missing.push(audio),
            Some(n) if n.get("error").is_some() => failed.push(audio),
            Some(n) => {
                if field(b, "n_beats").unwrap_or(0.0) > 0.0 && field(n, "n_beats") == Some(0.0) {
                    if drums_of(b) == "yes" {
                        lost_beats.push(audio);
                    } else {
                        lost_other
                            .entry(str_field(b, "cell").to_string())
                            .or_default()
                            .push(audio);
                    }
                }
                match (drums_of(b), EventLoss::of(b, n)) {
                    ("yes", Some(l)) => lost_drum.push(l),
                    ("unknown", Some(l)) => lost_unknown.push(l),
                    _ => {}
                }
                pairs.push((b, n));
            }
        }
    }
    for (what, list) in [
        ("tracks of BASE missing in NEW", &missing),
        ("tracks that failed in NEW", &failed),
        ("drum-tagged tracks that went to 0 beats", &lost_beats),
    ] {
        if !list.is_empty() {
            fails.push(format!(
                "FAIL (all cells): {} {what}: {}",
                list.len(),
                listed(list)
            ));
        }
    }
    if !lost_drum.is_empty() {
        let audio: Vec<String> = lost_drum.iter().map(|l| l.audio.clone()).collect();
        fails.push(format!(
            "FAIL (drum cells): {} drum-tagged tracks kept less than {:.0} % of their low+mid+high events, or of one stream's events: {}",
            lost_drum.len(),
            100.0 * EVENT_LOSS_BELOW,
            listed(&audio)
        ));
    }
    let mut groups: BTreeMap<String, Vec<Pair>> = BTreeMap::new();
    for &(b, n) in &pairs {
        for k in group_keys(b) {
            if let Some(to) = pooled_into(&k).filter(|_| o.pool) {
                groups.entry(to.to_string()).or_default().push((b, n));
            }
            groups.entry(k).or_default().push((b, n));
        }
    }
    let mut out = format!(
        "base `{}` ({} rows), new `{}` ({} rows), subset `{}`: {} paired tracks \
         ({} failed in BASE and left out).\n\n",
        base.display(),
        rows_b.len(),
        new.display(),
        rows_n.len(),
        o.subset,
        pairs.len(),
        base_failed
    );
    out.push_str(
        "Differences are new minus base. `[lo, hi]` is the paired bootstrap 95 % interval over \
         tracks (1000 draws, fixed seed); `*` marks one that leaves 0. ECE is the pooled \
         difference. Beat agreement is the beat F of the new beats against the baseline beats on \
         drum-tagged tracks. Gating cells are the cells; the sub-cells and the `*` rows are \
         reported only.\n\n",
    );

    // ---- table 1: pairing, bytes, drum checks, transitions
    out.push_str(
        "| cell | paired | chart bytes differ | tempo class changed (drum tracks) | beat agreement (drum tracks): mean, min, tracks < 0.98 | tempo-class transitions |\n|---|---|---|---|---|---|\n",
    );
    let (cb, cn) = (o.charts.0.as_deref(), o.charts.1.as_deref());
    for (key, ps) in &groups {
        let gating = is_gating(key, o.pool);
        let have: Vec<(&str, &str)> = ps
            .iter()
            .filter_map(|(b, n)| {
                Some((b.get("chart_fnv")?.as_str()?, n.get("chart_fnv")?.as_str()?))
            })
            .collect();
        let differ = if have.is_empty() {
            "–".to_string()
        } else {
            format!(
                "{} of {}",
                have.iter().filter(|(a, b)| a != b).count(),
                have.len()
            )
        };
        let drum: Vec<&Pair> = ps.iter().filter(|(b, _)| drums_of(b) == "yes").collect();
        let class_changed: Vec<String> = drum
            .iter()
            .filter(|(b, n)| str_field(b, "tempo_class") != str_field(n, "tempo_class"))
            .map(|(b, _)| str_field(b, "audio").to_string())
            .collect();
        let class_cell = if drum.is_empty() {
            "–".to_string()
        } else {
            class_changed.len().to_string()
        };
        if gating && !class_changed.is_empty() {
            fails.push(format!(
                "FAIL {key}: tempo class changed on {} drum tracks: {}",
                class_changed.len(),
                listed(&class_changed)
            ));
        }
        let agreement = match (cb, cn) {
            (Some(cb), Some(cn)) if !drum.is_empty() => {
                let mut fs: Vec<(f64, String)> = vec![];
                let mut unreadable = vec![];
                for (b, _) in &drum {
                    let audio = str_field(b, "audio");
                    match (chart_beats(cb, audio), chart_beats(cn, audio)) {
                        (Some(a), Some(n)) => fs.push((
                            if a.is_empty() && n.is_empty() {
                                1.0
                            } else {
                                metrics::beat_f(&a, &n)
                            },
                            audio.to_string(),
                        )),
                        _ => unreadable.push(audio.to_string()),
                    }
                }
                let low: Vec<String> = fs
                    .iter()
                    .filter(|(f, _)| *f < DRUM_AGREEMENT_MIN)
                    .map(|(_, a)| a.clone())
                    .collect();
                if gating && !low.is_empty() {
                    fails.push(format!(
                        "FAIL {key}: beat agreement < {DRUM_AGREEMENT_MIN} on {} drum tracks: {}",
                        low.len(),
                        listed(&low)
                    ));
                }
                if gating && !unreadable.is_empty() {
                    fails.push(format!(
                        "FAIL {key}: no chart for {} drum tracks (--dump-charts both runs): {}",
                        unreadable.len(),
                        listed(&unreadable)
                    ));
                }
                let all: Vec<f64> = fs.iter().map(|(f, _)| *f).collect();
                match metrics::mean(&all) {
                    Some(m) => format!(
                        "{m:.3}, {:.3}, {}",
                        all.iter().copied().fold(1.0, f64::min),
                        low.len()
                    ),
                    None => "–".into(),
                }
            }
            _ => {
                if gating && !drum.is_empty() && !o.waive_charts {
                    fails.push(format!(
                        "FAIL {key}: beat agreement not checked (give --base-charts and --new-charts, or waive with --no-charts)"
                    ));
                }
                "–".into()
            }
        };
        let mut moves: BTreeMap<String, usize> = BTreeMap::new();
        for (b, n) in ps {
            let (x, y) = (str_field(b, "tempo_class"), str_field(n, "tempo_class"));
            if x != y {
                let name = |s: &str| {
                    if s.is_empty() {
                        "-".to_string()
                    } else {
                        s.to_string()
                    }
                };
                *moves.entry(format!("{}→{}", name(x), name(y))).or_default() += 1;
            }
        }
        let mut moves: Vec<(String, usize)> = moves.into_iter().collect();
        moves.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let moves = if moves.is_empty() {
            "none".to_string()
        } else {
            moves
                .iter()
                .map(|(k, n)| format!("{k} ×{n}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        out.push_str(&format!(
            "| {key} | {} | {differ} | {class_cell} | {agreement} | {moves} |\n",
            ps.len()
        ));
    }

    // ---- table 2: paired differences, with the non-inferiority check
    out.push_str("\n| cell |");
    for g in GATES {
        out.push_str(&format!(" Δ {} |", g.key));
    }
    out.push_str(" Δ ECE |\n|---|");
    out.push_str(&"---|".repeat(GATES.len() + 1));
    out.push('\n');
    let mut not_gating: Vec<String> = vec![];
    for (key, ps) in &groups {
        let gating = is_gating(key, o.pool);
        let drum_cell = ps.iter().any(|(b, _)| drums_of(b) == "yes");
        out.push_str(&format!("| {key} |"));
        for g in GATES {
            let d = diffs(ps, g);
            let mean = metrics::mean(&d);
            let ci = paired_ci(&d, &format!("compare/{key}/{}", g.key));
            out.push_str(&format!(
                " {} |",
                mean.map_or("–".to_string(), |m| cell_with_ci(m, ci, d.len()))
            ));
            let in_scope = match g.scope {
                Scope::All => true,
                Scope::DrumCells => drum_cell,
                Scope::OtherCells => !drum_cell,
            };
            if mean.is_none() || !gating || g.better == Better::Neither || !in_scope {
                continue;
            }
            if d.len() < MIN_PAIRS {
                not_gating.push(format!("{key}/{} (n={})", g.key, d.len()));
                continue;
            }
            let Some((lo, hi)) = ci else { continue };
            let delta = if g.key == "beat_f" && drum_cell {
                DRUM_BEAT_F_DELTA
            } else {
                g.delta
            };
            let bad = match g.better {
                Better::Higher => lo < -delta - 1e-12,
                Better::Lower => hi > delta + 1e-12,
                Better::Neither => false,
            };
            if bad {
                fails.push(format!(
                    "FAIL {key}: {} {} (the {} bound {} is beyond the margin {delta})",
                    g.key,
                    if g.better == Better::Higher {
                        "lower"
                    } else {
                        "higher"
                    },
                    if g.better == Better::Higher {
                        "lower"
                    } else {
                        "upper"
                    },
                    signed(if g.better == Better::Higher { lo } else { hi }),
                ));
            }
        }
        let bins: Vec<BinPair> = ps
            .iter()
            .filter_map(|(b, n)| Some((row_bins(b)?, row_bins(n)?)))
            .collect();
        let all: Vec<&BinPair> = bins.iter().collect();
        let cell = match ece_stat(&all) {
            Some(d) => {
                let ci = metrics::bootstrap_ci(
                    &bins,
                    BOOTSTRAP_REPS,
                    metrics::fnv1a(format!("compare/{key}/ece").as_bytes()),
                    ece_stat,
                );
                if gating && bins.len() >= MIN_PAIRS {
                    if let Some((_, hi)) = ci.filter(|&(_, hi)| hi > ECE_DELTA + 1e-12) {
                        fails.push(format!(
                            "FAIL {key}: ECE higher (the upper bound {} is beyond the margin {ECE_DELTA})",
                            signed(hi)
                        ));
                    }
                } else if gating {
                    not_gating.push(format!("{key}/ece (n={})", bins.len()));
                }
                cell_with_ci(d, ci, bins.len())
            }
            None => "–".into(),
        };
        out.push_str(&format!(" {cell} |\n"));
    }

    // ---- table 3: per-track worse counts
    out.push_str("\nTracks that got worse (by more than the threshold of the margin table), per cell and metric:\n\n| cell |");
    let counted: Vec<&Gate> = GATES
        .iter()
        .filter(|g| g.better != Better::Neither)
        .collect();
    for g in &counted {
        out.push_str(&format!(" {} |", g.key));
    }
    out.push_str("\n|---|");
    out.push_str(&"---|".repeat(counted.len()));
    out.push('\n');
    for (key, ps) in &groups {
        out.push_str(&format!("| {key} |"));
        for g in &counted {
            let d = diffs(ps, g);
            let worse = d
                .iter()
                .filter(|&&x| match g.better {
                    Better::Higher => x < -g.worse_by,
                    Better::Lower => x > g.worse_by,
                    Better::Neither => false,
                })
                .count();
            out.push_str(&if d.is_empty() {
                " – |".to_string()
            } else {
                format!(" {worse} of {} |", d.len())
            });
        }
        out.push('\n');
    }

    // ---- the margins and the verdict
    out.push_str(&format!(
        "\nMargins of the non-inferiority check (lower bound of Δ >= -delta; for lower-is-better \
         metrics, upper bound <= +delta) and the threshold of a worse track. Drum cells: {DRUM_CELL_RULES}. \
         Pooled ECE: upper bound <= +{ECE_DELTA}. A cell with fewer than {MIN_PAIRS} paired tracks has no interval and does not gate.\n\n\
         | metric | better | gated on | delta | worse track | source |\n|---|---|---|---|---|---|\n",
    ));
    for g in GATES {
        let dir = match g.better {
            Better::Higher => "higher",
            Better::Lower => "lower",
            Better::Neither => "–",
        };
        out.push_str(&format!(
            "| {} | {dir} | {} | {} | {} | {} |\n",
            g.key,
            match (g.better, g.scope) {
                (Better::Neither, _) => "–",
                (_, Scope::All) => "all cells",
                (_, Scope::DrumCells) => "drum cells",
                (_, Scope::OtherCells) => "cells without drums",
            },
            if g.better == Better::Neither {
                "–".to_string()
            } else {
                format!("{}", g.delta)
            },
            if g.worse_by.is_finite() {
                format!("{}", g.worse_by)
            } else {
                "–".into()
            },
            g.source
        ));
    }
    if !not_gating.is_empty() {
        out.push_str(&format!(
            "\nNot gating (fewer than {MIN_PAIRS} paired tracks): {}\n",
            not_gating.join(", ")
        ));
    }
    if !lost_other.is_empty() {
        out.push_str(
            "\nTracks that went to 0 beats on cells that are not drum-tagged (listed, no FAIL):\n\n",
        );
        for (cell, list) in &lost_other {
            out.push_str(&format!(
                "- {cell}: {} tracks: {}\n",
                list.len(),
                listed(list)
            ));
        }
    }
    if !lost_drum.is_empty() || !lost_unknown.is_empty() {
        out.push_str(&format!(
            "\nTracks that kept less than {:.0} % of their low+mid+high events per second, \
             or of one stream's (events/s low/mid/high; `drum_weight` of the new chart). Drum-tagged: FAIL. \
             Unknown cells: listed only.\n\n| cell | track | base | new | drum_weight |\n|---|---|---|---|---|\n",
            100.0 * EVENT_LOSS_BELOW
        ));
        for l in lost_drum.iter().chain(&lost_unknown) {
            out.push_str(&format!("{}\n", l.line()));
        }
    }
    if !lost_unknown.is_empty() {
        out.push_str("\nUnknown cells, tracks that lost their events:\n\n| cell | lost | paired | share |\n|---|---|---|---|\n");
        let mut cells: BTreeMap<&str, usize> = BTreeMap::new();
        for l in &lost_unknown {
            *cells.entry(l.cell.as_str()).or_default() += 1;
        }
        for (cell, n) in cells {
            let paired = pairs
                .iter()
                .filter(|(b, _)| str_field(b, "cell") == cell)
                .count();
            out.push_str(&format!(
                "| {cell} | {n} | {paired} | {:.0} % |\n",
                100.0 * n as f64 / paired.max(1) as f64
            ));
        }
    }
    out.push('\n');
    for f in &fails {
        out.push_str(&format!("{f}\n"));
    }
    let pass = fails.is_empty();
    out.push_str(&format!(
        "\nRESULT: {}{}\n",
        if pass { "PASS" } else { "FAIL" },
        if pass {
            String::new()
        } else {
            format!(" ({} failures)", fails.len())
        }
    ));
    Ok(Report { text: out, fails })
}

/// `eval compare --strict`: the two runs are the same analysis to the byte. Every row of BASE has
/// the one row of NEW with the same audio and no other, none failed, every row is of the dev
/// split, `chart_fnv` and `bundle_fnv` are equal, and, with the folders, the dump of each track
/// (`<hash>.json`) is byte for byte the same. The run identity (`run_meta.json`) must match in
/// the split and manifest hashes and the prior. Returns the report and whether nothing differs.
pub fn strict(
    base: &Path,
    new: &Path,
    folders: &[(&str, Option<PathBuf>, Option<PathBuf>)],
) -> Result<(String, bool)> {
    let (rows_b, rows_n) = (read_rows(base)?, read_rows(new)?);
    let mut diffs: Vec<String> = vec![];
    let by_audio = |rows: &[Value]| -> BTreeMap<String, Value> {
        rows.iter()
            .map(|r| (str_field(r, "audio").to_string(), r.clone()))
            .collect()
    };
    let (mb, mn) = (by_audio(&rows_b), by_audio(&rows_n));
    if mb.len() != rows_b.len() || mn.len() != rows_n.len() {
        diffs.push("a track appears twice in a run".into());
    }
    for (name, rows) in [("BASE", &mb), ("NEW", &mn)] {
        for (audio, r) in rows {
            if r.get("error").is_some() {
                diffs.push(format!("{name}: `{audio}` failed"));
            }
            if str_field(r, "split") != "dev" {
                diffs.push(format!("{name}: `{audio}` is not of the dev split"));
            }
        }
    }
    for audio in mb.keys().filter(|a| !mn.contains_key(*a)) {
        diffs.push(format!("missing in NEW: `{audio}`"));
    }
    for audio in mn.keys().filter(|a| !mb.contains_key(*a)) {
        diffs.push(format!("extra in NEW: `{audio}`"));
    }
    let mut equal = 0usize;
    for (audio, b) in &mb {
        let Some(n) = mn.get(audio) else { continue };
        let before = diffs.len();
        for key in ["chart_fnv", "bundle_fnv"] {
            if b.get(key) != n.get(key) {
                diffs.push(format!(
                    "`{audio}`: {key} {} vs {}",
                    b.get(key).unwrap_or(&Value::Null),
                    n.get(key).unwrap_or(&Value::Null)
                ));
            }
        }
        let hash = super::hash_of(audio);
        for (what, base_dir, new_dir) in folders {
            let (Some(bd), Some(nd)) = (base_dir, new_dir) else {
                continue;
            };
            let file = format!("{hash}.json");
            match (fs::read(bd.join(&file)), fs::read(nd.join(&file))) {
                (Ok(x), Ok(y)) if x == y => {}
                (Ok(_), Ok(_)) => diffs.push(format!("`{audio}`: the {what} file differs")),
                _ => diffs.push(format!("`{audio}`: the {what} file is missing in a folder")),
            }
        }
        if diffs.len() == before {
            equal += 1;
        }
    }
    // The identity of the two runs: the same pinned files and prior.
    let identity = |file: &Path| -> Option<Value> {
        let dir = file.parent()?;
        let text = fs::read_to_string(dir.join("run_meta.json")).ok()?;
        serde_json::from_str(&text).ok()
    };
    match (identity(base), identity(new)) {
        (Some(x), Some(y)) => {
            for key in [
                "split_sha256",
                "manifest_sha256",
                "prior_mode",
                "priors_sha256",
            ] {
                if x.get(key) != y.get(key) {
                    diffs.push(format!("run_meta {key} {} vs {}", x[key], y[key]));
                }
            }
        }
        _ => diffs.push("a run has no run_meta.json".into()),
    }
    let mut out = format!(
        "# eval compare --strict\n\nBASE `{}` ({} tracks), NEW `{}` ({} tracks): {equal} tracks equal to the byte.\n\n",
        base.display(),
        mb.len(),
        new.display(),
        mn.len()
    );
    for d in diffs.iter().take(50) {
        out.push_str(&format!("- DIFF {d}\n"));
    }
    if diffs.len() > 50 {
        out.push_str(&format!("- ... and {} more\n", diffs.len() - 50));
    }
    let pass = diffs.is_empty() && !mb.is_empty();
    out.push_str(if pass {
        "\nRESULT: PASS\n"
    } else {
        "\nRESULT: FAIL\n"
    });
    Ok((out, pass))
}

/// `eval compare ...` (the arguments after `compare`).
pub fn run(args: &[String]) -> Result<bool> {
    let flag = |n: &str| {
        args.iter()
            .position(|a| a == n)
            .and_then(|i| args.get(i + 1))
            .map(PathBuf::from)
    };
    let mut files = vec![];
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
        } else if a == "--no-charts" || a == "--pool" || a == "--strict" {
        } else if a.starts_with("--") {
            skip = true;
        } else {
            files.push(PathBuf::from(a));
        }
    }
    let [base, new] = files.as_slice() else {
        bail!(
            "usage: eval compare BASE NEW [--base-charts DIR --new-charts DIR] [--subset dev|test|all] [--out FILE] [--no-charts] [--pool]\n       eval compare BASE NEW --strict [--base-charts DIR --new-charts DIR] [--base-bundles DIR --new-bundles DIR]"
        );
    };
    if args.iter().any(|a| a == "--strict") {
        let (text, pass) = strict(
            base,
            new,
            &[
                ("chart", flag("--base-charts"), flag("--new-charts")),
                ("bundle", flag("--base-bundles"), flag("--new-bundles")),
            ],
        )?;
        if let Some(o) = flag("--out") {
            fs::write(o, &text)?;
        }
        print!("{text}");
        return Ok(pass);
    }
    let subset = flag("--subset")
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "test".into());
    if !["dev", "test", "all"].contains(&subset.as_str()) {
        bail!("--subset is dev, test or all");
    }
    let options = Options {
        charts: (flag("--base-charts"), flag("--new-charts")),
        subset,
        waive_charts: args.iter().any(|a| a == "--no-charts"),
        pool: args.iter().any(|a| a == "--pool"),
    };
    let (text, pass) = compare(base, new, &options)?;
    if let Some(o) = flag("--out") {
        fs::write(o, &text)?;
    }
    print!("{text}");
    Ok(pass)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A row of a track with the three stream rates `rates` and drum tag `drums`.
    fn row(audio: &str, cell: &str, drums: &str, rates: [f64; 3]) -> Value {
        json!({
            "audio": audio, "cell": cell, "dataset": "test", "split": "test", "drums": drums,
            "n_beats": 10, "rate_low": rates[0], "rate_mid": rates[1], "rate_high": rates[2],
        })
    }

    /// `compare` of one base and one new row, written to a scratch folder.
    fn run(name: &str, base: Value, new: Value) -> (String, bool) {
        let dir = std::env::temp_dir().join(format!("compare-test-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("scratch folder");
        let write = |f: &str, v: &Value| {
            let p = dir.join(f);
            fs::write(&p, format!("{v}\n")).expect("rows");
            p
        };
        let options = Options {
            charts: (None, None),
            subset: "all".into(),
            waive_charts: true,
            pool: false,
        };
        let out = compare(&write("b.jsonl", &base), &write("n.jsonl", &new), &options)
            .expect("compare runs");
        let _ = fs::remove_dir_all(&dir);
        out
    }

    #[test]
    fn a_track_the_owner_ruled_drumless_may_lose_its_events_and_stays_in_its_cell() {
        // `disco.00047` is tagged `yes` in the rows of the earlier run, but the owner ruled by
        // listening (2026-12-08) that it has no drums: losing 60 % of its events is no drum FAIL.
        // The same loss on another disco track still fails.
        let owner = "/Volumes/SSD2T2/rune-eval-data/gtzan/genres/disco/disco.00047.wav";
        let other = "/Volumes/SSD2T2/rune-eval-data/gtzan/genres/disco/disco.00001.wav";
        for (name, audio, fails) in [("owner", owner, false), ("other", other, true)] {
            let (text, pass) = run(
                name,
                row(audio, "gtzan/disco", "yes", [4.0, 4.0, 2.0]),
                row(audio, "gtzan/disco", "yes", [1.6, 1.6, 0.8]),
            );
            assert_eq!(!pass, fails, "{name}: {text}");
            assert_eq!(text.contains("FAIL (drum cells)"), fails, "{name}: {text}");
        }
    }

    #[test]
    fn a_drum_track_that_loses_60_percent_of_its_events_fails() {
        let base = row("a.wav", "gtzan/rock", "yes", [4.0, 4.0, 2.0]);
        let (text, pass) = run(
            "drum-loss",
            base.clone(),
            row("a.wav", "gtzan/rock", "yes", [1.6, 1.6, 0.8]),
        );
        assert!(!pass, "{text}");
        assert!(
            text.contains("FAIL (drum cells): 1 drum-tagged tracks"),
            "{text}"
        );
        // Keeping 55 % passes: the check is a threshold, not any change.
        let (_, pass) = run(
            "drum-keep",
            base,
            row("a.wav", "gtzan/rock", "yes", [2.2, 2.2, 1.1]),
        );
        assert!(pass);
    }

    #[test]
    fn a_drum_track_that_loses_one_whole_stream_fails_though_the_total_holds() {
        // The high stream drops from 4 to 1.5 events/s (37 %); the total goes from 10 to 7.5
        // (75 %).
        let base = row("d.wav", "gtzan/rock", "yes", [3.0, 3.0, 4.0]);
        let (text, pass) = run(
            "drum-one-stream",
            base.clone(),
            row("d.wav", "gtzan/rock", "yes", [3.0, 3.0, 1.5]),
        );
        assert!(!pass, "{text}");
        assert!(
            text.contains("FAIL (drum cells): 1 drum-tagged tracks"),
            "{text}"
        );
        // A stream that was empty in BASE cannot lose anything; 55 % of a stream is kept.
        let (_, pass) = run(
            "drum-one-stream-kept",
            row("d.wav", "gtzan/rock", "yes", [3.0, 0.0, 4.0]),
            row("d.wav", "gtzan/rock", "yes", [3.0, 0.0, 2.2]),
        );
        assert!(pass);
    }

    #[test]
    fn an_unknown_track_that_loses_one_stream_is_listed_and_passes() {
        let base = row("e.wav", "gtzan/blues", "unknown", [3.0, 3.0, 4.0]);
        let (text, pass) = run(
            "unknown-one-stream",
            base,
            row("e.wav", "gtzan/blues", "unknown", [3.0, 3.0, 1.5]),
        );
        assert!(pass, "{text}");
        assert!(
            text.contains("| gtzan/blues | e.wav | 3.00/3.00/4.00 | 3.00/3.00/1.50 |"),
            "{text}"
        );
    }

    #[test]
    fn an_unknown_track_that_loses_60_percent_is_listed_and_passes() {
        let base = row("b.wav", "gtzan/blues", "unknown", [4.0, 4.0, 2.0]);
        let (text, pass) = run(
            "unknown-loss",
            base,
            row("b.wav", "gtzan/blues", "unknown", [1.6, 1.6, 0.8]),
        );
        assert!(pass, "{text}");
        assert!(
            text.contains("| gtzan/blues | b.wav | 4.00/4.00/2.00 | 1.60/1.60/0.80 |"),
            "{text}"
        );
        assert!(text.contains("| gtzan/blues | 1 | 1 | 100 % |"), "{text}");
    }

    #[test]
    fn a_track_without_drums_may_lose_events() {
        let base = row("c.wav", "smd/piano-onsets", "no", [4.0, 4.0, 2.0]);
        let (text, pass) = run(
            "no-drums",
            base,
            row("c.wav", "smd/piano-onsets", "no", [0.0, 0.0, 0.0]),
        );
        assert!(pass, "{text}");
        assert!(!text.contains("kept less than"), "{text}");
    }

    /// A run folder with the rows `rows` and a chart dump of each, for `strict`.
    fn strict_run(name: &str, rows: &[(&str, &str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eval_strict_{name}_{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(dir.join("charts")).unwrap();
        let lines: Vec<String> = rows
            .iter()
            .map(|(audio, fnv, dump)| {
                fs::write(
                    dir.join("charts")
                        .join(format!("{}.json", super::super::hash_of(audio))),
                    dump,
                )
                .unwrap();
                json!({"audio": audio, "split": "dev", "chart_fnv": fnv, "bundle_fnv": "b"})
                    .to_string()
            })
            .collect();
        fs::write(dir.join("tracks.jsonl"), lines.join("\n")).unwrap();
        fs::write(
            dir.join("run_meta.json"),
            json!({"split_sha256": "s", "manifest_sha256": "m", "prior_mode": "none", "priors_sha256": null}).to_string(),
        )
        .unwrap();
        dir
    }

    #[test]
    fn strict_passes_equal_runs_and_fails_a_byte_a_hash_or_a_track() {
        let one = strict_run("one", &[("a.wav", "1", "{}"), ("b.wav", "2", "{}")]);
        let same = strict_run("same", &[("b.wav", "2", "{}"), ("a.wav", "1", "{}")]);
        let run = |x: &Path, y: &Path| {
            strict(
                &x.join("tracks.jsonl"),
                &y.join("tracks.jsonl"),
                &[("chart", Some(x.join("charts")), Some(y.join("charts")))],
            )
            .unwrap()
        };
        assert!(run(&one, &same).1);
        let hash = strict_run("hash", &[("a.wav", "1", "{}"), ("b.wav", "3", "{}")]);
        assert!(!run(&one, &hash).1);
        let bytes = strict_run("bytes", &[("a.wav", "1", "{}"), ("b.wav", "2", "{ }")]);
        let (text, pass) = run(&one, &bytes);
        assert!(!pass && text.contains("file differs"), "{text}");
        let fewer = strict_run("fewer", &[("a.wav", "1", "{}")]);
        assert!(!run(&one, &fewer).1);
        for d in [one, same, hash, bytes, fewer] {
            fs::remove_dir_all(d).ok();
        }
    }
}
