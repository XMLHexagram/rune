//! `eval select BASE CUR RUN...`: the decision rule of the stage P design (R2-2) for the runs of one
//! parameter (or one joint grid, which counts as one decision).
//!
//! ```text
//! eval select BASE CUR RUN... --objective NAME [--rung 1|3] [--min-gain 0.002]
//!             [--constraint same_beat_presence]... [--param NAME] [--table-dir DIR]
//!             [--waive TEXT]... [--plan-eval BIN [--plan-when beats|always]]
//!             [--subset dev] [--out FILE] --split dev --split-file FILE --manifest FILE
//!             --folds P5-FOLDS.json [--power all|fit-oof] [--reps N] [--export-oof FILE]
//! ```
//!
//! Wave B adds three switches, all off by default, so that a P5 run gives the same bytes:
//! `--power fit-oof` judges the power of a `D (fit)` outcome on the out-of-fold estimate of the
//! final choice alone (its own 90 % half-width at most δ) where the default asks it of every
//! screened run; `--reps N` sets the group-bootstrap draws of the nested block (default
//! [`P5_BOOTSTRAP_REPS`]); `--export-oof FILE` writes that estimate and its draws as JSON for
//! `eval holm` (`support/holm.rs`). `Plateau` and `IncumbentConfirmed` always ask the power of
//! every run.
//!
//! `--split dev --split-file --manifest` are always needed (none has a default): the files must be the
//! frozen ones, BASE, CUR and every RUN must have each dev track at most once and nothing else
//! (a duplicate row is an error, not a merge), and each folder's `run_meta.json` must carry the
//! pinned identity. `--plan-eval BIN` gets the same split and files.
//!
//! BASE is the frozen dev run (the stage P base), CUR the current accepted run, each RUN a candidate:
//! a folder of an `eval` run with `tracks.jsonl` and `charts/` (`--charts-in-run`), and for the
//! `plan_eval` gates `plan/`. For each RUN it gives:
//!
//! 1. **The objective** of the group: the cell-balanced mean (each gating cell one vote, the small
//!    cells pooled as `compare` pools them, [`compare::POOLED_CELLS`]) of a metric, as a *gain*
//!    (positive is better, so that "RUN − CUR" reads the same for a lower-is-better ECE), with the
//!    paired bootstrap 95 % interval (1000 draws, tracks resampled within each cell). Objectives:
//!    `beat_f`, `acc1`, `acc2`, `down_f`, `onset_f_harmonic`, `ece_oof5`, `meter_acc`.
//! 2. **The step gate**: `eval compare CUR RUN` (with the pooling), and **the cumulative gate**:
//!    `eval compare BASE RUN`. A FAIL line that contains a `--waive` text is a known exception: it is
//!    listed and does not fail.
//! 3. **`plan_eval compare`** CUR → RUN and BASE → RUN, when the chart beats of the RUN differ from
//!    CUR's (`--plan-when beats`, the default) or always.
//! 4. **Hard constraints** (`--constraint`, repeatable): `same_beat_presence`; `drum_auc` (the AUC of
//!    the song's drum measure, drum cells against drumless ones, owner override applied, falls by no
//!    more than 0.01 from CUR's: needs `drum_measure` in the rows, `eval --drum-measure`);
//!    `stage3_synthetic` (the stage 3 synthetic tests ran at the candidate's `Params` and passed:
//!    `RUN/synth-tests.status` is `0`, written by the driver of the sweep).
//! 5. **The rung rule**: rung 1 (a value of the same quantity from a source): the point estimate of
//!    the gain is at least 0; rung 3 (a dev sweep): the lower bound of the interval is above
//!    `--min-gain` (0.002, the smallest gain worth a change). Either needs both gates (and the plan
//!    gates and constraints) to pass.
//!
//! The decision is one line. A grid is one decision: the best RUN that passes every rule is the one
//! accepted, by the same bound. The Markdown table of the parameter is written to
//! `TABLE_DIR/<param>.md`.
//!
//! **`ece_oof5`** is the objective of a *fitted* constant (`clarity_from`, `clarity_range`): the in-sample
//! ECE of the best grid point is optimistic, so the procedure is scored out of fold. The dev tracks
//! are split into 5 folds by group (the groups of the dev/test split: a group is never split, folds
//! by the hash of the group), each fold is scored with the candidate (the current run or a RUN) that
//! has the lowest cell-balanced ECE on the other four, and the interval is that of the gain of those
//! chosen-per-fold bins over CUR's. Only the RUN that is best on all of dev can be accepted, and by
//! that out-of-fold gain.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use super::compare::{self, Options, gating_cell};
use super::guard;
use super::metrics::{self, Bin, ECE_BINS};
use super::{BOOTSTRAP_REPS, data, field, hash_of, read_rows, row_bins, str_field};

/// Where the per-parameter tables go unless `--table-dir` says otherwise.
pub const DEFAULT_TABLE_DIR: &str = "stageP/tables"; // under RUNE_SCRATCH, see `data::scratch_dir`
/// The smallest gain worth a change (rung 3): about 350 comparisons on 864 tracks would otherwise
/// accept about 9 by chance (stage P design R2-2).
pub const MIN_GAIN: f64 = 0.002;
/// Folds of the out-of-fold ECE.
const FOLDS: usize = 5;

// ---- objectives ------------------------------------------------------------------------------

/// Which way an objective moves when things get better.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dir {
    Higher,
    Lower,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// A number per track in the row.
    Field(&'static str),
    /// 1 when the chart's meter is the Ballroom style's (3 for the waltzes, 4 for the rest);
    /// other cells are not counted.
    MeterAcc,
    /// The ECE of the beat confidence, scored out of fold.
    EceOof5,
    /// The ECE of `meter.confidence` read as P(meter correct), from the bins `meter_ece_bins`.
    MeterEce,
    /// The Youden J of `pulse` against the fixed label `usable_grid`, on the beat-annotated tracks.
    Youden,
}

#[derive(Clone, Copy, Debug)]
pub struct Objective {
    pub name: &'static str,
    pub kind: Kind,
    pub dir: Dir,
    pub what: &'static str,
}

pub const OBJECTIVES: [Objective; 10] = [
    Objective {
        name: "beat_f",
        kind: Kind::Field("beat_f"),
        dir: Dir::Higher,
        what: "beat F (MIREX, 70 ms)",
    },
    Objective {
        name: "acc1",
        kind: Kind::Field("tempo_acc1"),
        dir: Dir::Higher,
        what: "tempo Acc1",
    },
    Objective {
        name: "acc2",
        kind: Kind::Field("tempo_acc2"),
        dir: Dir::Higher,
        what: "tempo Acc2",
    },
    Objective {
        name: "down_f",
        kind: Kind::Field("down_f"),
        dir: Dir::Higher,
        what: "downbeat F",
    },
    Objective {
        name: "onset_f_harmonic",
        kind: Kind::Field("onset_f_harmonic"),
        dir: Dir::Higher,
        what: "onset F of the harmonic stream (SMD)",
    },
    Objective {
        name: "ece_oof5",
        kind: Kind::EceOof5,
        dir: Dir::Lower,
        what: "ECE of the beat confidence, 5-fold grouped out-of-fold",
    },
    Objective {
        name: "meter_acc",
        kind: Kind::MeterAcc,
        dir: Dir::Higher,
        what: "meter accuracy (Ballroom style gives the meter)",
    },
    Objective {
        name: "youden_usable_grid",
        kind: Kind::Youden,
        dir: Dir::Higher,
        what: "Youden J of the pulse against the fixed usable-grid label (threshold from the training folds)",
    },
    Objective {
        name: "meter_ece",
        kind: Kind::MeterEce,
        dir: Dir::Lower,
        what: "ECE of the meter confidence read as P(meter correct)",
    },
    Objective {
        name: "chart_note_f",
        kind: Kind::Field("chart_note_f"),
        dir: Dir::Higher,
        what: "chart note F (SMD)",
    },
];

pub fn objective_named(name: &str) -> Result<Objective> {
    OBJECTIVES
        .iter()
        .copied()
        .find(|o| o.name == name)
        .with_context(|| {
            format!(
                "unknown objective {name:?}; one of {}",
                OBJECTIVES.map(|o| o.name).join(", ")
            )
        })
}

/// The beats per bar the Ballroom style implies; `None` for any other cell.
pub fn expected_meter(cell: &str) -> Option<u32> {
    let style = cell.strip_prefix("ballroom/")?;
    Some(if style == "Waltz" || style == "VienneseWaltz" {
        3
    } else {
        4
    })
}

/// What a track gives one side of the comparison: a number, or the reliability bins of its beats.
#[derive(Clone, Copy, Debug)]
// The reliability bins make a `B` big, and a `Side` is made once per track and run: a copy is cheaper
// to read than an indirection.
#[allow(clippy::large_enum_variant)]
enum Side {
    V(f64),
    B([Bin; ECE_BINS]),
    /// A track of the Youden objective before a threshold is applied: its fixed label and score.
    Y {
        label: bool,
        score: f64,
    },
    /// The same with the threshold applied: the label and the prediction.
    Yp {
        label: bool,
        pred: bool,
    },
}

/// The statistic of one cell over its tracks: the mean of the numbers, or the ECE of the summed bins.
fn cell_stat(sides: &[Side]) -> Option<f64> {
    match sides.first()? {
        Side::Y { .. } => {
            let pairs: Vec<(bool, f64)> = sides
                .iter()
                .filter_map(|s| match s {
                    Side::Y { label, score } => Some((*label, *score)),
                    _ => None,
                })
                .collect();
            youden_max(&pairs).map(|(j, _)| j)
        }
        Side::Yp { .. } => {
            let (mut p, mut n, mut tp, mut fp) = (0.0, 0.0, 0.0, 0.0);
            for s in sides {
                if let Side::Yp { label, pred } = s {
                    if *label {
                        p += 1.0;
                        tp += f64::from(*pred);
                    } else {
                        n += 1.0;
                        fp += f64::from(*pred);
                    }
                }
            }
            (p > 0.0 && n > 0.0).then(|| tp / p - fp / n)
        }
        Side::V(_) => {
            let v: Vec<f64> = sides
                .iter()
                .filter_map(|s| match s {
                    Side::V(x) => Some(*x),
                    _ => None,
                })
                .collect();
            metrics::mean(&v)
        }
        Side::B(_) => {
            let mut sum = [Bin::default(); ECE_BINS];
            for s in sides {
                if let Side::B(b) = s {
                    for (o, x) in sum.iter_mut().zip(b) {
                        o.n += x.n;
                        o.conf += x.conf;
                        o.hit += x.hit;
                    }
                }
            }
            metrics::ece(&sum)
        }
    }
}

/// One paired track: its gating cell (pooled) and the two sides.
#[derive(Clone, Debug)]
struct Item {
    cell: String,
    cur: Side,
    run: Side,
}

/// The mean over cells (each one vote) of the cell statistic of `pick` over `items`.
fn cell_balanced(items: &[&Item], pick: impl Fn(&Item) -> Side) -> Option<f64> {
    let mut cells: BTreeMap<&str, Vec<Side>> = BTreeMap::new();
    for it in items {
        cells.entry(it.cell.as_str()).or_default().push(pick(it));
    }
    let stats: Vec<f64> = cells.values().filter_map(|s| cell_stat(s)).collect();
    metrics::mean(&stats)
}

/// The side of a row that an objective reads, if the row has it.
fn side_of(o: &Objective, row: &Value) -> Option<Side> {
    match o.kind {
        Kind::Field(f) => field(row, f).map(Side::V),
        Kind::MeterAcc => {
            let want = expected_meter(str_field(row, "cell"))?;
            let got = row.get("meter").and_then(Value::as_f64)?;
            Some(Side::V(f64::from(got == want as f64)))
        }
        Kind::EceOof5 => row_bins(row).map(Side::B),
        Kind::MeterEce => bins_field(row, "meter_ece_bins").map(Side::B),
        Kind::Youden => {
            // Only beat-annotated tracks (a `beat_f` in the row) are scored.
            field(row, "beat_f")?;
            let label = field(row, "usable_grid")? > 0.5;
            Some(Side::Y {
                label,
                score: field(row, "pulse")?,
            })
        }
    }
}

/// The reliability bins in the row's field `key` (the layout of `ece_bins`).
fn bins_field(row: &Value, key: &str) -> Option<[Bin; ECE_BINS]> {
    let a = row.get(key)?.as_array()?;
    let mut bins = [Bin::default(); ECE_BINS];
    for (b, v) in bins.iter_mut().zip(a) {
        let v: Vec<f64> = v.as_array()?.iter().filter_map(Value::as_f64).collect();
        *b = Bin {
            n: *v.first()?,
            conf: *v.get(1)?,
            hit: *v.get(2)?,
        };
    }
    Some(bins)
}

/// Whether a row is of the `corpus` cell: left out of every selection and every score.
pub fn is_corpus_row(row: &Value) -> bool {
    str_field(row, "dataset") == "corpus" || str_field(row, "cell").starts_with("corpus/")
}

/// The Youden J (the largest TPR − FPR over thresholds, a track is predicted positive when its
/// score is at least the threshold) of `(label, score)` pairs, with the threshold that gives it
/// (the highest one on a tie); `None` without both classes.
pub fn youden_max(pairs: &[(bool, f64)]) -> Option<(f64, f64)> {
    let p = pairs.iter().filter(|x| x.0).count() as f64;
    let n = pairs.len() as f64 - p;
    if p == 0.0 || n == 0.0 {
        return None;
    }
    let mut v: Vec<(bool, f64)> = pairs.to_vec();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (mut tp, mut fp) = (0.0, 0.0);
    let mut best: Option<(f64, f64)> = None;
    let mut i = 0;
    while i < v.len() {
        let t = v[i].1;
        while i < v.len() && v[i].1 == t {
            if v[i].0 {
                tp += 1.0;
            } else {
                fp += 1.0;
            }
            i += 1;
        }
        let j = tp / p - fp / n;
        if best.is_none_or(|b| j > b.0) {
            best = Some((j, t));
        }
    }
    best
}

/// The paired tracks of the subset that both rows have the objective on (a failed track pairs
/// with nothing: `compare` reports it).
fn pair_items(o: &Objective, cur: &[Value], run: &[Value], subset: &str) -> Vec<Item> {
    let by_audio: BTreeMap<&str, &Value> = run.iter().map(|r| (str_field(r, "audio"), r)).collect();
    let mut out = vec![];
    for c in cur {
        let Some(r) = by_audio.get(str_field(c, "audio")) else {
            continue;
        };
        if c.get("error").is_some()
            || r.get("error").is_some()
            || is_corpus_row(r)
            || (subset != "all" && str_field(r, "split") != subset)
        {
            continue;
        }
        let (Some(a), Some(b)) = (side_of(o, c), side_of(o, r)) else {
            continue;
        };
        let cell = str_field(r, "cell");
        out.push(Item {
            cell: gating_cell(cell).to_string(),
            cur: a,
            run: b,
        });
    }
    out
}

/// A paired objective difference with its interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interval {
    /// RUN's objective, CUR's, and the gain (RUN − CUR for a higher-is-better one, CUR − RUN for a
    /// lower-is-better one), with the bootstrap interval of the gain.
    pub run: f64,
    pub cur: f64,
    pub point: f64,
    pub lo: f64,
    pub hi: f64,
    pub cells: usize,
    pub tracks: usize,
}

fn sign(dir: Dir) -> f64 {
    match dir {
        Dir::Higher => 1.0,
        Dir::Lower => -1.0,
    }
}

/// The gain of `items` with its paired bootstrap interval: tracks are resampled with replacement
/// within each cell (the same tracks on both sides), `reps` times.
fn gain_interval(items: &[Item], dir: Dir, key: &str, reps: usize) -> Option<Interval> {
    let all: Vec<&Item> = items.iter().collect();
    let (cur, run) = (
        cell_balanced(&all, |i| i.cur)?,
        cell_balanced(&all, |i| i.run)?,
    );
    let mut cells: BTreeMap<&str, Vec<&Item>> = BTreeMap::new();
    for it in items {
        cells.entry(it.cell.as_str()).or_default().push(it);
    }
    let mut rng = metrics::SplitMix(metrics::fnv1a(key.as_bytes()));
    let mut gains = Vec::with_capacity(reps);
    for _ in 0..reps {
        let (mut a, mut b) = (vec![], vec![]);
        for members in cells.values() {
            let (mut sa, mut sb) = (
                Vec::with_capacity(members.len()),
                Vec::with_capacity(members.len()),
            );
            for _ in 0..members.len() {
                let m = members[rng.below(members.len())];
                sa.push(m.cur);
                sb.push(m.run);
            }
            if let (Some(x), Some(y)) = (cell_stat(&sa), cell_stat(&sb)) {
                a.push(x);
                b.push(y);
            }
        }
        if let (Some(x), Some(y)) = (metrics::mean(&a), metrics::mean(&b)) {
            gains.push(sign(dir) * (y - x));
        }
    }
    if gains.is_empty() {
        return None;
    }
    gains.sort_by(f64::total_cmp);
    let pick =
        |q: f64| gains[((q * (gains.len() - 1) as f64).round() as usize).min(gains.len() - 1)];
    Some(Interval {
        run,
        cur,
        point: sign(dir) * (run - cur),
        lo: pick(0.025),
        hi: pick(0.975),
        cells: cells.len(),
        tracks: items.len(),
    })
}

// ---- the out-of-fold ECE -----------------------------------------------------------------------

/// The fold of each group: the groups in the order of the hash of their key (then the key), dealt
/// out one by one.
fn fold_of_groups(groups: &BTreeSet<String>) -> BTreeMap<String, usize> {
    let mut order: Vec<(u64, &String)> = groups
        .iter()
        .map(|g| (metrics::fnv1a(g.as_bytes()), g))
        .collect();
    order.sort();
    order
        .into_iter()
        .enumerate()
        .map(|(i, (_, g))| (g.clone(), i % FOLDS))
        .collect()
}

/// Per track (by audio path) of one candidate: its pooled cell, its group and its reliability bins.
type TrackBins = BTreeMap<String, (String, String, [Bin; ECE_BINS])>;

/// The out-of-fold procedure over the candidates `rows[0]` (CUR) and `rows[1..]` (the RUNs).
pub struct Oof {
    /// The candidate chosen for each fold (0 is CUR).
    pub chosen: Vec<usize>,
    /// The candidate with the lowest ECE on all of dev (0 is CUR).
    pub best_in_sample: usize,
    /// The gain of the chosen-per-fold bins over CUR's.
    pub interval: Option<Interval>,
}

pub fn oof_procedure(rows: &[&[Value]], subset: &str, key: &str, reps: usize) -> Oof {
    let o = objective_named("ece_oof5").expect("ece_oof5 is an objective");
    // The tracks every candidate has bins for.
    let mut per: Vec<TrackBins> = vec![];
    for rs in rows {
        let mut m = BTreeMap::new();
        for r in *rs {
            if r.get("error").is_some()
                || is_corpus_row(r)
                || (subset != "all" && str_field(r, "split") != subset)
            {
                continue;
            }
            if let (Some(Side::B(b)), cell) = (side_of(&o, r), str_field(r, "cell")) {
                let group = data::group_of(
                    str_field(r, "dataset"),
                    cell,
                    Path::new(str_field(r, "audio")),
                );
                m.insert(
                    str_field(r, "audio").to_string(),
                    (gating_cell(cell).to_string(), group, b),
                );
            }
        }
        per.push(m);
    }
    let audio: Vec<&String> = per[0]
        .keys()
        .filter(|a| per.iter().all(|m| m.contains_key(*a)))
        .collect();
    let groups: BTreeSet<String> = audio.iter().map(|a| per[0][*a].1.clone()).collect();
    let fold_of = fold_of_groups(&groups);
    let items_of = |c: usize, keep: &dyn Fn(usize) -> bool| -> Vec<Item> {
        audio
            .iter()
            .filter(|a| keep(fold_of[&per[0][**a].1]))
            .map(|a| {
                let (cell, _, bins) = &per[c][*a];
                Item {
                    cell: cell.clone(),
                    cur: Side::B(*bins),
                    run: Side::B(*bins),
                }
            })
            .collect()
    };
    let score = |c: usize, keep: &dyn Fn(usize) -> bool| -> f64 {
        let items = items_of(c, keep);
        let refs: Vec<&Item> = items.iter().collect();
        cell_balanced(&refs, |i| i.cur).unwrap_or(f64::INFINITY)
    };
    let argmin = |keep: &dyn Fn(usize) -> bool| -> usize {
        let mut best = (0, score(0, keep));
        for c in 1..per.len() {
            let s = score(c, keep);
            if s < best.1 {
                best = (c, s);
            }
        }
        best.0
    };
    let best_in_sample = argmin(&|_| true);
    let chosen: Vec<usize> = (0..FOLDS).map(|k| argmin(&|f| f != k)).collect();
    let items: Vec<Item> = audio
        .iter()
        .map(|a| {
            let k = fold_of[&per[0][*a].1];
            Item {
                cell: per[0][*a].0.clone(),
                cur: Side::B(per[0][*a].2),
                run: Side::B(per[chosen[k]][*a].2),
            }
        })
        .collect();
    Oof {
        chosen,
        best_in_sample,
        interval: gain_interval(&items, o.dir, key, reps),
    }
}

// ---- Phase 5: nested selection on the pinned outer folds ---------------------------------------
//
// `--folds P5-FOLDS.json` (design §5.1): the dev tracks are in 5 fixed outer folds (groups never
// split, the `corpus` cell left out). For each outer fold k, the choice among CUR and the RUNs is made
// on the other four folds only, and fold k is scored once with that choice; the estimate is the five
// scored folds put together, and its interval is a paired bootstrap over GROUPS within each cell,
// with the seed of the folds file.

/// Draws of the group bootstrap (design §5.1.1).
pub const P5_BOOTSTRAP_REPS: usize = 2000;

/// How the power of a group is judged for a `D (fit)` outcome.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PowerMode {
    /// P5: every screened run's out-of-fold 90 % half-width is at most δ (`--power all`).
    #[default]
    All,
    /// Wave B: the out-of-fold estimate of the final choice has a 90 % half-width of at most δ
    /// (`--power fit-oof`). `Plateau` and `IncumbentConfirmed` still ask [`PowerMode::All`].
    FitOof,
}
/// The share of the scored tracks that must change for a factor to have a response (design §5.1.3a).
pub const MIN_RESPONSE_SHARE: f64 = 0.05;
/// The level of the TOST (design §5.1.5).
pub const TOST_ALPHA: f64 = 0.05;
/// Outer folds.
pub const OUTER_FOLDS: usize = 5;
/// The default seed of `eval make-folds`.
pub const DEFAULT_FOLDS_SEED: u64 = 0x5EED_0005;
/// SHA-256 of the bytes of `chart-analyzer/P5-FOLDS.json`, pinned with the split and the manifest:
/// `--folds` refuses any other file. A new folds file changes this constant in a reviewed commit
/// (and the record in `P5-PARAMS.md`, section Folds).
pub const FOLDS_SHA256: &str = "b94da0c41b8ed810235ff8ec746848dc8c09d5e3ca1a0723ef4e62d3955e1dd7";

/// The hash of the folds: SHA-256 over the sorted audio paths of each fold, one per line, folds in
/// order with a blank line between them.
pub fn folds_hash(folds: &[Vec<String>]) -> String {
    use sha2::{Digest, Sha256};
    let mut text = String::new();
    for (i, f) in folds.iter().enumerate() {
        if i > 0 {
            text.push('\n');
        }
        let mut v: Vec<&str> = f.iter().map(String::as_str).collect();
        v.sort_unstable();
        for a in v {
            text.push_str(a);
            text.push('\n');
        }
    }
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

/// The outer folds of `P5-FOLDS.json`, checked against the pinned split.
#[derive(Clone, Debug)]
pub struct Folds {
    pub seed: u64,
    pub hash: String,
    pub folds: Vec<Vec<String>>,
    pub excluded_corpus: Vec<String>,
    fold_of: BTreeMap<String, usize>,
    group_of: BTreeMap<String, String>,
}

impl Folds {
    /// The outer fold of a track.
    pub fn fold_of(&self, audio: &str) -> Option<usize> {
        self.fold_of.get(audio).copied()
    }

    /// The group of a track (that of the split file).
    pub fn group_of(&self, audio: &str) -> Option<&str> {
        self.group_of.get(audio).map(String::as_str)
    }
}

/// Reads and checks the folds file: its bytes must hash to `pin` ([`FOLDS_SHA256`]), then it is
/// checked against the pinned split (see [`parse_folds`]).
pub fn load_folds(path: &Path, pinned: &guard::Pinned, pin: &str) -> Result<Folds> {
    use sha2::{Digest, Sha256};
    let bytes = fs::read(path).with_context(|| format!("--folds {}", path.display()))?;
    let got = format!("{:x}", Sha256::digest(&bytes));
    if got != pin {
        bail!(
            "{} is not the pinned folds file (sha256 {got}, pinned {pin})",
            path.display()
        );
    }
    let doc: Value = serde_json::from_slice(&bytes)
        .with_context(|| format!("{} is not JSON", path.display()))?;
    parse_folds(&doc, pinned, guard::SPLIT_SHA256, guard::MANIFEST_SHA256)
        .with_context(|| format!("{}", path.display()))
}

/// The folds of a document `{seed, split_sha256, manifest_sha256, folds, excluded_corpus, hash}`.
/// Refused: other hashes than the given ones; not 5 folds; a track in two folds, in no fold (every
/// dev track that is not `corpus`), that is not a dev track of the split, or of the `corpus`; a group
/// in two folds; `excluded_corpus` that is not the dev `corpus` tracks; a wrong `hash`.
pub fn parse_folds(
    doc: &Value,
    pinned: &guard::Pinned,
    split_sha: &str,
    manifest_sha: &str,
) -> Result<Folds> {
    for (key, want) in [
        ("split_sha256", split_sha),
        ("manifest_sha256", manifest_sha),
    ] {
        match doc.get(key).and_then(Value::as_str) {
            Some(got) if got == want => {}
            Some(got) => bail!("the folds were made with another {key}: {got}, not {want}"),
            None => bail!("the folds file has no {key}"),
        }
    }
    let seed = doc
        .get("seed")
        .and_then(Value::as_u64)
        .context("the folds file has no seed (a number)")?;
    let strings = |v: &Value, what: &str| -> Result<Vec<String>> {
        v.as_array()
            .with_context(|| format!("{what} is not a list"))?
            .iter()
            .map(|x| {
                x.as_str()
                    .map(str::to_string)
                    .with_context(|| format!("{what} has a track that is not a text"))
            })
            .collect()
    };
    let folds: Vec<Vec<String>> = doc
        .get("folds")
        .and_then(Value::as_array)
        .context("the folds file has no folds")?
        .iter()
        .map(|f| strings(f, "a fold"))
        .collect::<Result<_>>()?;
    if folds.len() != OUTER_FOLDS {
        bail!("{} folds, not {OUTER_FOLDS}", folds.len());
    }
    let is_corpus = |a: &str| pinned.group_of(a).is_some_and(|g| g.starts_with("corpus:"));
    let (mut fold_of, mut group_of) = (BTreeMap::new(), BTreeMap::new());
    let mut group_fold: BTreeMap<String, usize> = BTreeMap::new();
    for (k, f) in folds.iter().enumerate() {
        for a in f {
            if !pinned.is_dev(a) {
                bail!("{a} is not a dev track of the pinned split");
            }
            if is_corpus(a) {
                bail!("{a} is a corpus track: the corpus cell is in no fold");
            }
            if let Some(j) = fold_of.insert(a.clone(), k) {
                bail!("{a} is in two folds ({j} and {k})");
            }
            let g = pinned.group_of(a).unwrap_or(a.as_str()).to_string();
            if let Some(j) = group_fold.insert(g.clone(), k)
                && j != k
            {
                bail!("the group {g} is split between folds {j} and {k}");
            }
            group_of.insert(a.clone(), g);
        }
    }
    let missing: Vec<&str> = pinned
        .dev()
        .filter(|a| !is_corpus(a) && !fold_of.contains_key(*a))
        .collect();
    if !missing.is_empty() {
        bail!(
            "{} dev tracks are in no fold, for example {}",
            missing.len(),
            missing[0]
        );
    }
    let excluded = strings(
        doc.get("excluded_corpus")
            .context("the folds file has no excluded_corpus")?,
        "excluded_corpus",
    )?;
    let want: BTreeSet<&str> = pinned.dev().filter(|a| is_corpus(a)).collect();
    let got: BTreeSet<&str> = excluded.iter().map(String::as_str).collect();
    if want != got || got.len() != excluded.len() {
        bail!(
            "excluded_corpus has {} tracks, the dev corpus cell {}: they must be the same",
            excluded.len(),
            want.len()
        );
    }
    let hash = folds_hash(&folds);
    match doc.get("hash").and_then(Value::as_str) {
        Some(h) if h == hash => {}
        Some(h) => bail!("the hash of the folds file is {h}, the folds give {hash}"),
        None => bail!("the folds file has no hash"),
    }
    Ok(Folds {
        seed,
        hash,
        folds,
        excluded_corpus: excluded,
        fold_of,
        group_of,
    })
}

/// One track of a nested selection: its pooled cell, group and outer fold, and what each candidate
/// (0 is CUR) gives for the objective.
#[derive(Clone, Debug)]
pub struct Rec {
    cell: String,
    group: String,
    fold: usize,
    sides: Vec<Side>,
}

/// What a nested selection counted and left out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Coverage {
    /// Tracks scored.
    pub scored: usize,
    /// `corpus` rows: left out of every score, reported only.
    pub corpus: usize,
    /// Rows that failed, or are in some candidate and not in another.
    pub errors: usize,
    /// Rows that lack the objective's fields.
    pub not_scored: usize,
    /// For `youden_usable_grid`: rows without a beat truth (no `beat_f`), counted apart.
    pub no_beat_truth: usize,
}

/// The tracks that every candidate (`cands[0]` is CUR) has the objective for, with their folds.
pub fn build_recs(
    o: &Objective,
    cands: &[&[Value]],
    folds: &Folds,
    subset: &str,
) -> Result<(Vec<Rec>, Coverage)> {
    let by_audio: Vec<BTreeMap<&str, &Value>> = cands
        .iter()
        .map(|rs| rs.iter().map(|r| (str_field(r, "audio"), r)).collect())
        .collect();
    let (mut recs, mut cov) = (vec![], Coverage::default());
    for c in cands[0] {
        let audio = str_field(c, "audio");
        if is_corpus_row(c) {
            cov.corpus += 1;
            continue;
        }
        if subset != "all" && str_field(c, "split") != subset {
            continue;
        }
        let rows: Option<Vec<&Value>> = by_audio.iter().map(|m| m.get(audio).copied()).collect();
        let Some(rows) = rows.filter(|rs| rs.iter().all(|r| r.get("error").is_none())) else {
            cov.errors += 1;
            continue;
        };
        let Some(fold) = folds.fold_of(audio) else {
            bail!("{audio} is a dev row that is in no fold of the folds file");
        };
        let sides: Option<Vec<Side>> = rows.iter().map(|r| side_of(o, r)).collect();
        let Some(sides) = sides else {
            if o.kind == Kind::Youden && field(c, "beat_f").is_none() {
                cov.no_beat_truth += 1;
            } else {
                cov.not_scored += 1;
            }
            continue;
        };
        recs.push(Rec {
            cell: gating_cell(str_field(c, "cell")).to_string(),
            group: folds.group_of(audio).unwrap_or(audio).to_string(),
            fold,
            sides,
        });
    }
    cov.scored = recs.len();
    Ok((recs, cov))
}

fn balanced(pairs: &[(&str, Side)]) -> Option<f64> {
    let mut cells: BTreeMap<&str, Vec<Side>> = BTreeMap::new();
    for (c, s) in pairs {
        cells.entry(c).or_default().push(*s);
    }
    let stats: Vec<f64> = cells.values().filter_map(|s| cell_stat(s)).collect();
    metrics::mean(&stats)
}

/// The Youden threshold of candidate `c` fitted on the tracks of the `train` folds only.
fn fit_threshold(recs: &[Rec], train: &[usize], c: usize) -> Option<f64> {
    let pairs: Vec<(bool, f64)> = recs
        .iter()
        .filter(|r| train.contains(&r.fold))
        .filter_map(|r| match r.sides[c] {
            Side::Y { label, score } => Some((label, score)),
            _ => None,
        })
        .collect();
    youden_max(&pairs).map(|(_, t)| t)
}

/// The sides of the tracks of fold `test` (by index into `recs`) for candidate `c`, as scored with
/// what is fitted on the `train` folds (the Youden threshold): `None` where it cannot be scored.
fn heldout(
    o: &Objective,
    recs: &[Rec],
    train: &[usize],
    test: usize,
    c: usize,
) -> Vec<(usize, Option<Side>)> {
    let thr = (o.kind == Kind::Youden)
        .then(|| fit_threshold(recs, train, c))
        .flatten();
    recs.iter()
        .enumerate()
        .filter(|(_, r)| r.fold == test)
        .map(|(i, r)| {
            let side = match r.sides[c] {
                Side::Y { label, score } => thr.map(|t| Side::Yp {
                    label,
                    pred: score >= t,
                }),
                s => Some(s),
            };
            (i, side)
        })
        .collect()
}

fn better(dir: Dir, a: f64, b: f64) -> bool {
    match dir {
        Dir::Higher => a > b,
        Dir::Lower => a < b,
    }
}

/// The value of candidate `c` on the tracks of `folds`, by what the choice may read: the
/// cell-balanced statistic, and for the Youden objective an inner cross-validation by those folds
/// (the threshold of each inner fold is fitted on the others).
fn inner_value(o: &Objective, recs: &[Rec], folds: &[usize], c: usize) -> Option<f64> {
    let mut pairs: Vec<(&str, Side)> = vec![];
    if o.kind == Kind::Youden {
        for &j in folds {
            let train: Vec<usize> = folds.iter().copied().filter(|&f| f != j).collect();
            for (i, s) in heldout(o, recs, &train, j, c) {
                pairs.extend(s.map(|s| (recs[i].cell.as_str(), s)));
            }
        }
    } else {
        pairs.extend(
            recs.iter()
                .filter(|r| folds.contains(&r.fold))
                .map(|r| (r.cell.as_str(), r.sides[c])),
        );
    }
    balanced(&pairs)
}

/// The candidate with the best value on `folds` among CUR (0) and the `admitted` ones; CUR unless
/// another is strictly better.
fn pick(o: &Objective, recs: &[Rec], admitted: &[usize], folds: &[usize]) -> usize {
    let mut best: (usize, Option<f64>) = (0, inner_value(o, recs, folds, 0));
    for &c in admitted {
        let v = inner_value(o, recs, folds, c);
        if let Some(v) = v
            && best.1.is_none_or(|b| better(o.dir, v, b))
        {
            best = (c, Some(v));
        }
    }
    best.0
}

/// The paired held-out sides `(index into recs, CUR's, candidate c's)` of the tracks of fold `test`,
/// each scored with what is fitted on the `train` folds (the Youden threshold).
fn heldout_pairs(
    o: &Objective,
    recs: &[Rec],
    train: &[usize],
    test: usize,
    c: usize,
) -> Vec<(usize, Side, Side)> {
    let (a, b) = (
        heldout(o, recs, train, test, 0),
        heldout(o, recs, train, test, c),
    );
    a.into_iter()
        .zip(b)
        .filter_map(|((i, x), (_, y))| Some((i, x?, y?)))
        .collect()
}

/// The paired sides of candidate `c` against CUR on the tracks of `folds`, as an inner selection may
/// read them: for the Youden objective an inner cross-validation by those folds (the threshold of
/// each inner fold is fitted on the others), for the other objectives the sides as they stand.
fn inner_pairs(o: &Objective, recs: &[Rec], folds: &[usize], c: usize) -> Vec<(usize, Side, Side)> {
    let mut out = vec![];
    for &j in folds {
        let train: Vec<usize> = folds.iter().copied().filter(|&f| f != j).collect();
        out.extend(heldout_pairs(o, recs, &train, j, c));
    }
    out
}

fn gitems<'a>(recs: &'a [Rec], pairs: &[(usize, Side, Side)]) -> Vec<GItem<'a>> {
    pairs
        .iter()
        .map(|&(i, a, b)| GItem {
            cell: &recs[i].cell,
            group: &recs[i].group,
            cur: a,
            run: b,
        })
        .collect()
}

/// The admission of a candidate (design §5.1.2): its paired group-bootstrap 95 % interval of the gain
/// over CUR excludes 0 on the good side. `items` are what the choice may read, nothing more.
fn admit(o: &Objective, items: &[GItem], seed: u64, key: &str, reps: usize) -> bool {
    group_bootstrap(items, o.dir, seed, key, reps).is_some_and(|b| b.lo > 0.0)
}

/// The choice of the nested selection on `folds` alone: the candidates (not CUR) whose gain over CUR
/// on those folds is admitted, then the best of CUR and the admitted ones.
fn choose(
    o: &Objective,
    recs: &[Rec],
    ncand: usize,
    folds: &[usize],
    seed: u64,
    key: &str,
    reps: usize,
) -> usize {
    let admitted: Vec<usize> = (1..ncand)
        .filter(|&c| {
            let pairs = inner_pairs(o, recs, folds, c);
            admit(o, &gitems(recs, &pairs), seed, &format!("{key}/{c}"), reps)
        })
        .collect();
    pick(o, recs, &admitted, folds)
}

/// One paired track of a group bootstrap.
#[derive(Clone, Copy, Debug)]
struct GItem<'a> {
    cell: &'a str,
    group: &'a str,
    cur: Side,
    run: Side,
}

/// A paired difference with its group-bootstrap distribution.
#[derive(Clone, Debug)]
pub struct Boot {
    pub run: f64,
    pub cur: f64,
    pub point: f64,
    /// The 95 % interval (2.5 % and 97.5 % points).
    pub lo: f64,
    pub hi: f64,
    /// The 90 % interval (5 % and 95 % points), for the power check.
    pub lo90: f64,
    pub hi90: f64,
    /// The gain of every draw, sorted (the distribution the TOST reads).
    pub diffs: Vec<f64>,
    pub cells: usize,
    pub groups: usize,
    pub tracks: usize,
}

impl Boot {
    /// The shape `decide` reads.
    pub fn interval(&self) -> Interval {
        Interval {
            run: self.run,
            cur: self.cur,
            point: self.point,
            lo: self.lo,
            hi: self.hi,
            cells: self.cells,
            tracks: self.tracks,
        }
    }
}

/// The gain of `items` with its paired GROUP bootstrap: within each cell the groups are resampled
/// with replacement (a group brings all its tracks, the same ones on both sides), `reps` times, the
/// generator seeded by `seed` and `key`.
fn group_bootstrap(items: &[GItem], dir: Dir, seed: u64, key: &str, reps: usize) -> Option<Boot> {
    let all = |pick: fn(&GItem) -> Side| {
        let pairs: Vec<(&str, Side)> = items.iter().map(|i| (i.cell, pick(i))).collect();
        balanced(&pairs)
    };
    let (cur, run) = (all(|i| i.cur)?, all(|i| i.run)?);
    let mut cells: BTreeMap<&str, BTreeMap<&str, Vec<&GItem>>> = BTreeMap::new();
    for it in items {
        cells
            .entry(it.cell)
            .or_default()
            .entry(it.group)
            .or_default()
            .push(it);
    }
    let cells: Vec<Vec<&Vec<&GItem>>> = cells.values().map(|g| g.values().collect()).collect();
    let n_groups: usize = cells.iter().map(Vec::len).sum();
    let mut rng = metrics::SplitMix(seed ^ metrics::fnv1a(key.as_bytes()));
    let mut gains = Vec::with_capacity(reps);
    for _ in 0..reps {
        let (mut a, mut b) = (vec![], vec![]);
        for groups in &cells {
            let (mut sa, mut sb) = (vec![], vec![]);
            for _ in 0..groups.len() {
                for m in groups[rng.below(groups.len())] {
                    sa.push(m.cur);
                    sb.push(m.run);
                }
            }
            if let (Some(x), Some(y)) = (cell_stat(&sa), cell_stat(&sb)) {
                a.push(x);
                b.push(y);
            }
        }
        if let (Some(x), Some(y)) = (metrics::mean(&a), metrics::mean(&b)) {
            gains.push(sign(dir) * (y - x));
        }
    }
    if gains.is_empty() {
        return None;
    }
    gains.sort_by(f64::total_cmp);
    let pick =
        |q: f64| gains[((q * (gains.len() - 1) as f64).round() as usize).min(gains.len() - 1)];
    Some(Boot {
        run,
        cur,
        point: sign(dir) * (run - cur),
        lo: pick(0.025),
        hi: pick(0.975),
        lo90: pick(0.05),
        hi90: pick(0.95),
        cells: cells.len(),
        groups: n_groups,
        tracks: items.len(),
        diffs: gains,
    })
}

/// How much a track's side changes between CUR and a candidate: 0 when it does not.
fn side_delta(a: &Side, b: &Side) -> f64 {
    match (a, b) {
        (Side::V(x), Side::V(y)) => y - x,
        (Side::B(x), Side::B(y)) => x
            .iter()
            .zip(y)
            .map(|(p, q)| (p.n - q.n).abs() + (p.conf - q.conf).abs() + (p.hit - q.hit).abs())
            .sum(),
        (Side::Y { score: x, .. }, Side::Y { score: y, .. }) => y - x,
        (Side::Yp { pred: x, .. }, Side::Yp { pred: y, .. }) => f64::from(x != y),
        _ => 0.0,
    }
}

/// The result of the nested selection of one objective.
#[derive(Clone, Debug)]
pub struct Nested {
    /// The candidate each outer fold chose on the other four (0 is CUR).
    pub chosen: Vec<usize>,
    /// The same procedure on all eligible dev tracks.
    pub final_choice: usize,
    /// The out-of-fold gain of the choices over CUR (the five scored folds put together).
    pub oof: Option<Boot>,
    /// Per tracks of the five scored folds: how much the chosen candidate's side differs from CUR's.
    pub deltas: Vec<f64>,
    /// The outer folds in which CUR scores strictly best of all candidates (the fold's own score).
    pub cur_best_folds: usize,
}

/// The nested selection (design §5.1.2) of `recs` (candidate 0 is CUR) with `ncand` candidates.
///
/// For each outer fold `k` the choice reads the four training folds and nothing of fold `k`: a
/// candidate is admitted only when its group-bootstrap 95 % interval over CUR on those folds
/// excludes 0, and the best of CUR and the admitted ones (by the value on those folds) is chosen.
/// Fold `k` is then scored once with the choice.
pub fn nested_select(
    o: &Objective,
    recs: &[Rec],
    ncand: usize,
    seed: u64,
    key: &str,
    reps: usize,
) -> Nested {
    let all: Vec<usize> = (0..OUTER_FOLDS).collect();
    let mut chosen = vec![];
    let (mut items, mut deltas, mut cur_best_folds) = (vec![], vec![], 0usize);
    for k in 0..OUTER_FOLDS {
        let train: Vec<usize> = all.iter().copied().filter(|&f| f != k).collect();
        // The choice reads the four training folds and nothing of fold k.
        let c = choose(
            o,
            recs,
            ncand,
            &train,
            seed,
            &format!("{key}/outer{k}"),
            reps,
        );
        chosen.push(c);
        for (i, a, b) in heldout_pairs(o, recs, &train, k, c) {
            deltas.push(side_delta(&a, &b));
            items.push((i, a, b));
        }
        // Held-out score of every candidate, for "the incumbent is strictly best in k of 5 folds".
        let value = |c: usize| {
            let pairs: Vec<(&str, Side)> = heldout(o, recs, &train, k, c)
                .into_iter()
                .filter_map(|(i, s)| s.map(|s| (recs[i].cell.as_str(), s)))
                .collect();
            balanced(&pairs)
        };
        if let Some(v0) = value(0)
            && ncand > 1
            && (1..ncand).all(|c| value(c).is_some_and(|v| better(o.dir, v0, v)))
        {
            cur_best_folds += 1;
        }
    }
    Nested {
        final_choice: choose(o, recs, ncand, &all, seed, &format!("{key}/final"), reps),
        oof: group_bootstrap(&gitems(recs, &items), o.dir, seed, key, reps),
        chosen,
        deltas,
        cur_best_folds,
    }
}

/// The paired group bootstrap of candidate `c` against CUR over all outer folds, every track scored
/// out of fold: the Youden threshold of a fold is the one fitted on the other four, the other
/// objectives are read as they stand. This is the gain of candidate `c` alone (not of the
/// choices), for its power, its TOST and the incumbent's lower bound.
pub fn oof_boot(
    o: &Objective,
    recs: &[Rec],
    c: usize,
    seed: u64,
    key: &str,
    reps: usize,
) -> Option<Boot> {
    let all: Vec<usize> = (0..OUTER_FOLDS).collect();
    let pairs: Vec<(usize, Side, Side)> = (0..OUTER_FOLDS)
        .flat_map(|k| {
            let train: Vec<usize> = all.iter().copied().filter(|&f| f != k).collect();
            heldout_pairs(o, recs, &train, k, c)
        })
        .collect();
    group_bootstrap(&gitems(recs, &pairs), o.dir, seed, key, reps)
}

/// The per-track change of candidate `c` against CUR over all of `recs`.
pub fn in_sample_deltas(recs: &[Rec], c: usize) -> Vec<f64> {
    recs.iter()
        .map(|r| side_delta(&r.sides[0], &r.sides[c]))
        .collect()
}

// ---- Phase 5: preconditions, TOST and the outcome of a D group ------------------------------------

/// Precondition (a) of design §5.1.3, the response: at least `min_share` (0.05) of the scored tracks
/// change their objective (`deltas`, one per scored track). No tracks is no response.
pub fn response(deltas: &[f64], min_share: f64) -> bool {
    if deltas.is_empty() {
        return false;
    }
    let changed = deltas.iter().filter(|d| d.abs() > 1e-12).count();
    changed as f64 >= min_share * deltas.len() as f64 - 1e-12
}

/// Precondition (b), the power: the half-width of the 90 % interval `(lo, hi)` is at most `delta`.
pub fn power(interval: (f64, f64), delta: f64) -> bool {
    (interval.1 - interval.0) / 2.0 <= delta
}

/// The equivalence margin δ of an objective (design §5.1.5): 0.005 for the F and accuracy
/// metrics and for the ECEs, 0.01 for the live note F (`chart_note_f`). An unknown name gives NaN,
/// for which no test passes.
pub fn delta_for(objective: &str) -> f64 {
    match objective {
        "beat_f" | "acc1" | "acc2" | "down_f" | "onset_f_harmonic" | "meter_acc"
        | "youden_usable_grid" | "ece_oof5" | "meter_ece" => 0.005,
        "chart_note_f" => 0.01,
        _ => f64::NAN,
    }
}

/// TOST: the paired differences `diffs` (the group bootstrap distribution) are equivalent to zero
/// within ±`delta` at level `alpha`: both one-sided bounds are inside, the `alpha` point above
/// −`delta` and the `1 − alpha` point below `delta`.
pub fn tost_equivalent(diffs: &[f64], delta: f64, alpha: f64) -> bool {
    if diffs.is_empty() {
        return false;
    }
    let mut d = diffs.to_vec();
    d.sort_by(f64::total_cmp);
    let q = |p: f64| d[((p * (d.len() - 1) as f64).round() as usize).min(d.len() - 1)];
    q(alpha) > -delta && q(1.0 - alpha) < delta
}

/// The outer folds that must choose the final choice for it to be stable (design §5.1.7 (iii)).
pub const MIN_STABLE_FOLDS: usize = 4;

/// How many outer folds chose the final choice.
pub fn folds_choosing_final(n: &Nested) -> usize {
    n.chosen.iter().filter(|&&c| c == n.final_choice).count()
}

/// Whether candidate `c` (0 is CUR, a RUN is its index + 1) may be accepted under the nested
/// protocol, or why not: it is the final choice, at least [`MIN_STABLE_FOLDS`] of the outer folds
/// chose it, and its out-of-fold gain exists. `decide` (through `Candidate::eligible`) and the
/// report of the nested block both read this and nothing else.
pub fn nested_eligibility(n: &Nested, c: usize, final_name: &str) -> Result<(), String> {
    if n.final_choice != c {
        return Err(format!(
            "the final choice of the nested selection is {final_name}; only it is scored out of fold and can be accepted (the gain shown is that candidate's own out-of-fold gain)"
        ));
    }
    let k = folds_choosing_final(n);
    if k < MIN_STABLE_FOLDS {
        return Err(format!(
            "only {k} of {OUTER_FOLDS} outer folds chose it ({MIN_STABLE_FOLDS} are needed)"
        ));
    }
    if n.oof.is_none() {
        return Err(
            "no out-of-fold estimate (the group bootstrap gave nothing): never read in sample"
                .into(),
        );
    }
    Ok(())
}

/// What a group of class D comes to.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// `D (fit)`.
    Fit,
    /// `D (fit: incumbent confirmed)`.
    IncumbentConfirmed,
    /// `D (plateau)`.
    Plateau,
    /// `none (no response: ...)`.
    NoResponse(String),
    /// `none (underpowered: ...)`.
    Underpowered(String),
    /// `none (swept, unstable: ...)`.
    SweptUnstable(String),
}

impl Outcome {
    pub fn label(&self) -> String {
        match self {
            Outcome::Fit => "D (fit)".into(),
            Outcome::IncumbentConfirmed => "D (fit: incumbent confirmed)".into(),
            Outcome::Plateau => "D (plateau)".into(),
            Outcome::NoResponse(d) => format!("none (no response: {d})"),
            Outcome::Underpowered(d) => format!("none (underpowered: {d})"),
            Outcome::SweptUnstable(d) => format!("none (swept, unstable: {d})"),
        }
    }
}

/// The facts of a group that its outcome is read from.
#[derive(Clone, Debug)]
pub struct DInputs {
    /// Precondition (a) holds.
    pub response: bool,
    /// Precondition (b) holds for every screened run (`Plateau`, `IncumbentConfirmed`).
    pub power: bool,
    /// Precondition (b) as a `D (fit)` outcome needs it: the out-of-fold estimate of the final
    /// choice has a 90 % half-width of at most δ (`--power fit-oof`); `power` itself by default.
    pub power_fit: bool,
    /// All five of design §5.1.7 (i) to (v) hold for a changed value.
    pub fit_accepted: bool,
    /// The outer folds in which the incumbent is strictly best of the screened candidates.
    pub incumbent_best_folds: usize,
    /// The outer folds there are.
    pub folds: usize,
    /// The lower bound of the OOF gain of the incumbent over each screened neighbour.
    pub incumbent_lower_bounds: Vec<f64>,
    /// Every screened point passes the TOST within ±δ.
    pub tost_all: bool,
}

/// The outcome of a D group, in the strict precedence of design §5.1.7, after the preconditions
/// of §5.1.3 (no response, then underpowered): fit (powered by `power_fit`; an accepted fit that is
/// not is underpowered); then `power` for what is left; incumbent confirmed (best in every fold and the
/// lower bound over every neighbour above 0, ahead of the plateau); plateau (TOST); else swept,
/// unstable. `detail` is the text after the colon of a `none (...)` label.
pub fn d_outcome(i: &DInputs, detail: &str) -> Outcome {
    if !i.response {
        return Outcome::NoResponse(detail.into());
    }
    // An accepted fit stands or falls on its own power: it must not slip into `SweptUnstable`
    // when only the grid as a whole is underpowered.
    if i.fit_accepted {
        return if i.power_fit {
            Outcome::Fit
        } else {
            Outcome::Underpowered(detail.into())
        };
    }
    if !i.power {
        return Outcome::Underpowered(detail.into());
    }
    if i.folds > 0
        && i.incumbent_best_folds == i.folds
        && !i.incumbent_lower_bounds.is_empty()
        && i.incumbent_lower_bounds.iter().all(|&b| b > 0.0)
    {
        return Outcome::IncumbentConfirmed;
    }
    if i.tost_all {
        return Outcome::Plateau;
    }
    Outcome::SweptUnstable(detail.into())
}

// ---- Phase 5: the generator of the folds file ----------------------------------------------------

/// The folds of the dev tracks of `tracks` (the `corpus` dataset left out). A group is never split.
///
/// The folds balance, at the same time, every cell, each drum label (`yes`, `no`, `unknown`) and the
/// fold size: the groups are dealt biggest first (equal sizes in the order of a shuffle by `seed`),
/// each to the fold where the weighted sum of squared category counts grows least (a category weighs
/// 1 / its total squared, so a small cell counts as much as a big one); then single groups are moved
/// and pairs of groups swapped between folds while that sum falls. The bound is therefore that of a
/// whole group: a fold's count in a category is off the even share by about the biggest group that
/// has tracks in that category, and never by more than that group plus one track in practice (the
/// unit tests state the tolerance they hold). A group with tracks in two cells counts in both. Each
/// fold's tracks are sorted.
pub fn make_folds(tracks: &[data::Track], seed: u64) -> Vec<Vec<String>> {
    // group -> its tracks and its count per category (a cell, a drum label, the whole)
    let mut cat_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut groups: BTreeMap<&str, (Vec<String>, BTreeMap<usize, usize>)> = BTreeMap::new();
    let mut dev: Vec<&data::Track> = tracks
        .iter()
        .filter(|t| t.split == "dev" && t.dataset != "corpus")
        .collect();
    dev.sort_by(|a, b| a.audio.cmp(&b.audio));
    for t in dev {
        let audio = t.audio.display().to_string();
        let drums = data::recorded_drums(&audio, t.drums.name()).to_string();
        let g = groups.entry(t.group.as_str()).or_default();
        g.0.push(audio);
        for cat in [
            format!("cell:{}", t.cell),
            format!("drum:{drums}"),
            "all".to_string(),
        ] {
            let next = cat_index.len();
            let c = *cat_index.entry(cat).or_insert(next);
            *g.1.entry(c).or_default() += 1;
        }
    }
    let ncat = cat_index.len();
    let mut total = vec![0usize; ncat];
    for (_, cats) in groups.values() {
        for (&c, &n) in cats {
            total[c] += n;
        }
    }
    // The whole (fold size) counts four times a cell or a drum label: sizes stay within a track or two.
    let weight: Vec<f64> = total
        .iter()
        .enumerate()
        .map(|(c, &t)| {
            let w = if c == cat_index["all"] { 4.0 } else { 1.0 };
            w / (t.max(1) as f64).powi(2)
        })
        .collect();
    // The deal order: by size, biggest first; equal sizes in the order of a seeded shuffle.
    let mut order: Vec<&str> = groups.keys().copied().collect();
    let mut rng = metrics::SplitMix(seed);
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i + 1));
    }
    order.sort_by_key(|n| std::cmp::Reverse(groups[n].0.len()));
    let cats_of: Vec<Vec<(usize, usize)>> = order
        .iter()
        .map(|n| groups[n].1.iter().map(|(&c, &n)| (c, n)).collect())
        .collect();
    let mut counts = vec![vec![0usize; ncat]; OUTER_FOLDS];
    let mut place = vec![0usize; order.len()];
    for (g, cats) in cats_of.iter().enumerate() {
        let cost = |k: usize| -> f64 {
            cats.iter()
                .map(|&(c, n)| {
                    let have = counts[k][c] as f64;
                    weight[c] * n as f64 * (2.0 * have + n as f64)
                })
                .sum()
        };
        let best = (0..OUTER_FOLDS)
            .map(|k| (k, cost(k)))
            .fold(
                (0, f64::INFINITY),
                |b, x| if x.1 < b.1 - 1e-12 { x } else { b },
            );
        place[g] = best.0;
        for &(c, n) in cats {
            counts[best.0][c] += n;
        }
    }
    // Improvement: a move or a swap that lowers the weighted sum of squares, until none does.
    let local = |counts: &[Vec<usize>], k: usize, cats: &BTreeSet<usize>| -> f64 {
        cats.iter()
            .map(|&c| weight[c] * (counts[k][c] as f64).powi(2))
            .sum()
    };
    let apply = |counts: &mut [Vec<usize>], g: usize, from: usize, to: usize| {
        for &(c, n) in &cats_of[g] {
            counts[from][c] -= n;
            counts[to][c] += n;
        }
    };
    for _ in 0..50 {
        let mut improved = false;
        for g in 0..order.len() {
            for h in (g + 1)..order.len() {
                let (a, b) = (place[g], place[h]);
                if a == b || cats_of[g] == cats_of[h] {
                    continue;
                }
                let touched: BTreeSet<usize> = cats_of[g]
                    .iter()
                    .chain(&cats_of[h])
                    .map(|&(c, _)| c)
                    .collect();
                let before = local(&counts, a, &touched) + local(&counts, b, &touched);
                apply(&mut counts, g, a, b);
                apply(&mut counts, h, b, a);
                let after = local(&counts, a, &touched) + local(&counts, b, &touched);
                if after < before - 1e-12 {
                    place[g] = b;
                    place[h] = a;
                    improved = true;
                } else {
                    apply(&mut counts, g, b, a);
                    apply(&mut counts, h, a, b);
                }
            }
            // A single move.
            let a = place[g];
            let touched: BTreeSet<usize> = cats_of[g].iter().map(|&(c, _)| c).collect();
            for b in 0..OUTER_FOLDS {
                if b == a {
                    continue;
                }
                let before = local(&counts, a, &touched) + local(&counts, b, &touched);
                apply(&mut counts, g, a, b);
                let after = local(&counts, a, &touched) + local(&counts, b, &touched);
                if after < before - 1e-12 {
                    place[g] = b;
                    improved = true;
                    break;
                }
                apply(&mut counts, g, b, a);
            }
        }
        if !improved {
            break;
        }
    }
    let mut folds: Vec<Vec<String>> = vec![vec![]; OUTER_FOLDS];
    for (g, name) in order.iter().enumerate() {
        folds[place[g]].extend(groups[name].0.iter().cloned());
    }
    for f in &mut folds {
        f.sort();
    }
    folds
}

/// The document of the committed folds file for `tracks`, with the counts for people.
pub fn folds_document(tracks: &[data::Track], seed: u64) -> Value {
    let folds = make_folds(tracks, seed);
    let meta: BTreeMap<String, (&str, String)> = tracks
        .iter()
        .map(|t| {
            let audio = t.audio.display().to_string();
            let drums = data::recorded_drums(&audio, t.drums.name()).to_string();
            (audio, (t.cell.as_str(), drums))
        })
        .collect();
    let mut by_cell: BTreeMap<&str, [usize; OUTER_FOLDS]> = BTreeMap::new();
    let mut by_drum: BTreeMap<&str, [usize; OUTER_FOLDS]> = BTreeMap::new();
    for (k, f) in folds.iter().enumerate() {
        for a in f {
            let (cell, drums) = &meta[a];
            by_cell.entry(cell).or_default()[k] += 1;
            by_drum.entry(drums.as_str()).or_default()[k] += 1;
        }
    }
    let mut excluded: Vec<String> = tracks
        .iter()
        .filter(|t| t.split == "dev" && t.dataset == "corpus")
        .map(|t| t.audio.display().to_string())
        .collect();
    excluded.sort();
    json!({
        "seed": seed,
        "split_sha256": guard::SPLIT_SHA256,
        "manifest_sha256": guard::MANIFEST_SHA256,
        "folds": folds,
        "excluded_corpus": excluded,
        "hash": folds_hash(&folds),
        "counts": {
            "fold": folds.iter().map(Vec::len).collect::<Vec<_>>(),
            "by_cell": by_cell,
            "by_drum": by_drum,
        },
    })
}

// ---- constraints -------------------------------------------------------------------------------

/// A hard constraint's verdict.
#[derive(Clone, Debug)]
pub struct Constraint {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

/// The synthetic songs that have no beat by construction: the `pad` of `synthetic_genres` and the
/// made songs of `diag_measure` (`NOBEAT_MADE`).
pub const BEATLESS_SYNTHETIC: [&str; 7] = [
    "pad",
    "drone_chord",
    "drone_sweep",
    "swell_pad",
    "poisson_piano",
    "poisson_bells",
    "wind_noise",
];

/// What a song must do about its beats.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Presence {
    /// It has a beat truth: it must not lose all its beats (gaining is fine).
    HasTruth,
    /// It is beatless by construction: it must not gain beats where it had none (losing them is a
    /// gain).
    Beatless,
    /// No truth either way: its beat/no-beat state stays as it is.
    Unchanged,
}

/// The beat/no-beat state of a track or song in RUN against CUR's, by its [`Presence`]: `Err` with
/// the words for a problem, `Ok(Some(..))` for a change the rule allows and the report mentions.
fn presence_change(
    name: &str,
    rule: Presence,
    cur_beats: f64,
    run_beats: f64,
) -> std::result::Result<Option<String>, String> {
    let (had, has) = (cur_beats > 0.0, run_beats > 0.0);
    let change = format!("{name} {cur_beats} -> {run_beats}");
    match (rule, had, has) {
        (Presence::HasTruth, true, false) => Err(format!("{name} lost all its beats ({change})")),
        (Presence::Beatless, false, true) => Err(format!("{name} gained beats ({change})")),
        (Presence::Unchanged, false, true) => Err(format!("{name} gained beats ({change})")),
        (Presence::Unchanged, true, false) => Err(format!("{name} lost all its beats ({change})")),
        // Allowed, and worth saying: a beat truth that gains beats, a beatless song that loses them.
        (Presence::HasTruth, false, true) | (Presence::Beatless, true, false) => Ok(Some(change)),
        _ => Ok(None),
    }
}

/// `same_beat_presence`, by what each track or song is:
///
/// - **With a beat truth** (dev tracks with `n_beats_truth` > 0, synthetic songs with
///   `truth_beats` > 0): must not lose all its beats. Gaining beats is fine.
/// - **Beatless by construction** (dev `corpus/rubato`, the synthetic [`BEATLESS_SYNTHETIC`]):
///   must not gain beats where it had none. Losing them is allowed and is listed as a gain
///   ("pad 76 -> 0").
/// - **Everything else** (no truth either way: `chord_changes`, SMD, the real corpus songs): the
///   beat/no-beat state stays unchanged.
///
/// `synthetic` is the `synthetic.jsonl` rows `{name, truth_beats, n_beats}` of CUR and of RUN.
///
/// The stage P design words this as "every no-beat synthetic at 0 beats" and "the set of dev
/// tracks with beats unchanged". Lead decision 2026-12-09: it is read as above, because today all
/// 5 synthetic songs without a beat truth have beats (`pad` 76, `chord_changes` 40,
/// `chords_with_drums` 40, `loudness_ramp` 38, `note_rate_steps` 38), "at 0" cannot hold of
/// CUR, "no beat truth" is not "no beat" (`chords_with_drums` has drums), and an unchanged set
/// would reject a candidate that takes the pad to 0.
pub fn same_beat_presence(
    cur: &[Value],
    run: &[Value],
    subset: &str,
    synthetic: Option<(&[Value], &[Value])>,
) -> Constraint {
    let by_audio: BTreeMap<&str, &Value> = run.iter().map(|r| (str_field(r, "audio"), r)).collect();
    let (mut problems, mut improved) = (vec![], vec![]);
    let mut paired = 0usize;
    for c in cur {
        let audio = str_field(c, "audio");
        let Some(r) = by_audio.get(audio) else {
            continue;
        };
        if c.get("error").is_some()
            || r.get("error").is_some()
            || (subset != "all" && str_field(r, "split") != subset)
        {
            continue;
        }
        paired += 1;
        let rule = if str_field(c, "cell") == "corpus/rubato" {
            Presence::Beatless
        } else if field(c, "n_beats_truth").unwrap_or(0.0) > 0.0 {
            Presence::HasTruth
        } else {
            Presence::Unchanged
        };
        let beats = |v: &Value| field(v, "n_beats").unwrap_or(0.0);
        match presence_change(audio, rule, beats(c), beats(r)) {
            Err(p) => problems.push(p),
            Ok(Some(i)) => improved.push(i),
            Ok(None) => {}
        }
    }
    let mut detail = format!("{paired} paired tracks");
    match synthetic {
        None => problems.push(
            "no synthetic.jsonl in CUR and RUN (run eval with --synthetic DIR): the synthetic songs are not checked"
                .to_string(),
        ),
        Some((cur_s, run_s)) => {
            let by_name: BTreeMap<&str, &Value> =
                run_s.iter().map(|r| (str_field(r, "name"), r)).collect();
            for c in cur_s {
                let name = str_field(c, "name");
                let Some(r) = by_name.get(name) else {
                    problems.push(format!("synthetic song {name} is missing in RUN"));
                    continue;
                };
                let rule = if BEATLESS_SYNTHETIC.contains(&name) {
                    Presence::Beatless
                } else if field(c, "truth_beats").unwrap_or(0.0) > 0.0 {
                    Presence::HasTruth
                } else {
                    Presence::Unchanged
                };
                let beats = |v: &Value| field(v, "n_beats").unwrap_or(0.0);
                match presence_change(name, rule, beats(c), beats(r)) {
                    Err(p) => problems.push(format!("synthetic {p}")),
                    Ok(Some(i)) => improved.push(format!("synthetic {i}")),
                    Ok(None) => {}
                }
            }
            detail.push_str(&format!(", {} synthetic songs", cur_s.len()));
        }
    }
    if !improved.is_empty() {
        detail.push_str(&format!("; allowed changes: {}", listed(&improved)));
    }
    Constraint {
        name: "same_beat_presence".into(),
        ok: problems.is_empty(),
        detail: if problems.is_empty() {
            detail
        } else {
            problems.join("; ")
        },
    }
}

/// The names `--constraint` takes.
pub const CONSTRAINTS: [&str; 3] = ["same_beat_presence", "drum_auc", "stage3_synthetic"];

/// The largest fall of the drum AUC from CUR's that a candidate may have.
pub const DRUM_AUC_FALL: f64 = 0.01;

/// The ROC AUC of `measure` as a drum / no-drum classifier (the Mann-Whitney statistic: the chance
/// that a drum track reads above a drumless one, ties half), or `None` without both kinds.
fn auc(drum: &[f64], nodrum: &[f64]) -> Option<f64> {
    if drum.is_empty() || nodrum.is_empty() {
        return None;
    }
    let mut all: Vec<(f64, bool)> = drum
        .iter()
        .map(|&v| (v, true))
        .chain(nodrum.iter().map(|&v| (v, false)))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Average ranks over ties; the rank sum of the drum tracks gives U.
    let (mut rank_sum, mut i) = (0.0, 0);
    while i < all.len() {
        let mut j = i;
        while j < all.len() && all[j].0 == all[i].0 {
            j += 1;
        }
        let avg = (i + 1 + j) as f64 / 2.0;
        rank_sum += all[i..j].iter().filter(|x| x.1).count() as f64 * avg;
        i = j;
    }
    let (n, m) = (drum.len() as f64, nodrum.len() as f64);
    Some((rank_sum - n * (n + 1.0) / 2.0) / (n * m))
}

/// `drum_auc`: the M5 separation. The AUC of `drum_measure` (the song's drum measure) between dev
/// tracks tagged with drums and tracks tagged without, the tag being `drums_of` (the owner's
/// ruling applied), in CUR and in RUN; the constraint holds when RUN's AUC is at most
/// [`DRUM_AUC_FALL`] below CUR's. The detail has both AUCs and the paired bootstrap interval of the
/// difference (tracks resampled, 1000 draws).
pub fn drum_auc(cur: &[Value], run: &[Value], subset: &str) -> Constraint {
    let name = "drum_auc".to_string();
    let by_audio: BTreeMap<&str, &Value> = run.iter().map(|r| (str_field(r, "audio"), r)).collect();
    // (drum tag is yes, measure in CUR, measure in RUN)
    let mut items: Vec<(bool, f64, f64)> = vec![];
    for c in cur {
        let Some(r) = by_audio.get(str_field(c, "audio")) else {
            continue;
        };
        if c.get("error").is_some()
            || r.get("error").is_some()
            || (subset != "all" && str_field(r, "split") != subset)
        {
            continue;
        }
        let tag = super::drums_of(c);
        if tag != "yes" && tag != "no" {
            continue;
        }
        if let (Some(a), Some(b)) = (field(c, "drum_measure"), field(r, "drum_measure")) {
            items.push((tag == "yes", a, b));
        }
    }
    let both = |items: &[&(bool, f64, f64)]| -> Option<(f64, f64)> {
        let side = |pick: fn(&(bool, f64, f64)) -> f64| {
            let d: Vec<f64> = items.iter().filter(|i| i.0).map(|i| pick(i)).collect();
            let n: Vec<f64> = items.iter().filter(|i| !i.0).map(|i| pick(i)).collect();
            auc(&d, &n)
        };
        Some((side(|i| i.1)?, side(|i| i.2)?))
    };
    let all: Vec<&(bool, f64, f64)> = items.iter().collect();
    let Some((a_cur, a_run)) = both(&all) else {
        return Constraint {
            name,
            ok: false,
            detail: "no drum_measure in the rows of CUR and RUN (run eval with --drum-measure), or no drum and drumless tracks".into(),
        };
    };
    let ci = metrics::bootstrap_ci(
        &items,
        BOOTSTRAP_REPS,
        metrics::fnv1a(b"select/drum_auc"),
        |s| both(s).map(|(c, r)| r - c),
    );
    let fall = a_cur - a_run;
    Constraint {
        name,
        ok: fall <= DRUM_AUC_FALL + 1e-12,
        detail: format!(
            "AUC {a_cur:.4} -> {a_run:.4}, difference {} {} (RUN may be at most {DRUM_AUC_FALL} below CUR); {} tracks",
            signed(a_run - a_cur),
            ci.map_or(String::new(), |(lo, hi)| format!(
                "[{}, {}]",
                signed(lo),
                signed(hi)
            )),
            items.len()
        ),
    }
}

/// `stage3_synthetic`: the stage 3 synthetic tests (`chord_changes`, `chords_with_drums`,
/// `note_rate_steps`) were run at the candidate's `Params` (`SYNTH_SET`) and passed.
pub fn stage3_synthetic(run: &Path) -> Constraint {
    let status = fs::read_to_string(run.join("synth-tests.status")).ok();
    Constraint {
        name: "stage3_synthetic".into(),
        ok: status.as_deref().map(str::trim) == Some("0"),
        detail: match status {
            None => "no synth-tests.status in RUN (the sweep driver runs the tests with SYNTH_SET)"
                .into(),
            Some(s) => format!(
                "exit status {} (log: {}/synth-tests.log)",
                s.trim(),
                run.display()
            ),
        },
    }
}

fn listed(items: &[String]) -> String {
    let mut s = items.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
    if items.len() > 5 {
        s.push_str(&format!(", and {} more", items.len() - 5));
    }
    s
}

// ---- gates -------------------------------------------------------------------------------------

/// The outcome of a gate: `compare` or `plan_eval compare`.
#[derive(Clone, Debug)]
pub struct GateOutcome {
    pub pass: bool,
    /// The FAIL lines that count, and those a `--waive` text made known exceptions.
    pub fails: Vec<String>,
    pub waived: Vec<String>,
    pub note: String,
}

impl GateOutcome {
    /// For a table cell: PASS or FAIL with the number of FAIL lines (the lines are listed below the table).
    fn short(&self) -> String {
        let mut s = if self.pass { "PASS" } else { "FAIL" }.to_string();
        if !self.pass {
            s.push_str(&format!(" ({} lines)", self.fails.len()));
        }
        if !self.waived.is_empty() {
            s.push_str(&format!(" ({} waived)", self.waived.len()));
        }
        s
    }

    fn cell(&self) -> String {
        let mut s = if self.pass { "PASS" } else { "FAIL" }.to_string();
        if !self.waived.is_empty() {
            s.push_str(&format!(" ({} waived)", self.waived.len()));
        }
        if !self.pass && !self.note.is_empty() {
            s.push_str(&format!(": {}", self.note));
        }
        s
    }
}

/// `eval compare BASE NEW` over the subset, with the pooling, charts from the runs' `charts/`.
fn eval_gate(
    base: &Path,
    new: &Path,
    subset: &str,
    waive: &[String],
    md: &Path,
) -> Result<GateOutcome> {
    for d in [base, new] {
        if !d.join("charts").is_dir() {
            bail!(
                "{} has no charts/ (run eval with --dump-charts or --charts-in-run)",
                d.display()
            );
        }
    }
    let o = Options {
        charts: (Some(base.join("charts")), Some(new.join("charts"))),
        subset: subset.to_string(),
        waive_charts: false,
        drum_truth: compare::drum_truth_flag(),
        pool: true,
    };
    let r = compare::report(&base.join("tracks.jsonl"), &new.join("tracks.jsonl"), &o)?;
    fs::write(md, &r.text)?;
    Ok(partition(r.fails, waive))
}

fn partition(fails: Vec<String>, waive: &[String]) -> GateOutcome {
    let (waived, fails): (Vec<String>, Vec<String>) = fails
        .into_iter()
        .partition(|f| waive.iter().any(|w| f.contains(w.as_str())));
    GateOutcome {
        pass: fails.is_empty(),
        note: fails.first().cloned().unwrap_or_default(),
        fails,
        waived,
    }
}

/// How to run `plan_eval`.
pub struct PlanCfg {
    pub bin: PathBuf,
    pub manifest: PathBuf,
    /// The pinned split (`--split-file`): `plan_eval` reads dev through its own guard.
    pub split_file: PathBuf,
}

/// Makes `dir/plan` (`plan_eval --tracks ...`) unless it is there.
fn ensure_plan(cfg: &PlanCfg, dir: &Path) -> Result<()> {
    if dir.join("plan/plan.jsonl").exists() {
        return Ok(());
    }
    let out = Command::new(&cfg.bin)
        .arg("--tracks")
        .arg(dir.join("tracks.jsonl"))
        .arg("--charts")
        .arg(dir.join("charts"))
        .arg("--manifest")
        .arg(&cfg.manifest)
        .args(["--split", "dev", "--split-file"])
        .arg(&cfg.split_file)
        .args(["--effects", "always", "--seed", "1", "--seeds", "5"])
        .args(["--workers", "3", "--summary-only", "--out"])
        .arg(dir.join("plan"))
        .output()
        .with_context(|| cfg.bin.display().to_string())?;
    if !out.status.success() {
        bail!(
            "plan_eval failed on {}: {}",
            dir.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(())
}

/// `plan_eval compare BASE/plan NEW/plan`; it passes when the tool exits 0.
fn plan_gate(cfg: &PlanCfg, base: &Path, new: &Path, md: &Path) -> Result<GateOutcome> {
    for d in [base, new] {
        ensure_plan(cfg, d)?;
    }
    let out = Command::new(&cfg.bin)
        .arg("compare")
        .args(["--split", "dev"])
        .arg(base.join("plan"))
        .arg(new.join("plan"))
        .arg("--base-charts")
        .arg(base.join("charts"))
        .arg("--new-charts")
        .arg(new.join("charts"))
        .arg("--md")
        .arg(md)
        .output()
        .with_context(|| cfg.bin.display().to_string())?;
    let pass = out.status.success();
    let text = String::from_utf8_lossy(&out.stderr);
    let note = text.lines().last().unwrap_or("").to_string();
    Ok(GateOutcome {
        pass,
        fails: if pass { vec![] } else { vec![note.clone()] },
        waived: vec![],
        note,
    })
}

/// How many tracks of `rows` have other beats in `cur`'s charts than in `run`'s.
fn beats_changed(cur: &Path, run: &Path, rows: &[Value], subset: &str) -> Result<usize> {
    let beats = |dir: &Path, audio: &str| -> Result<Value> {
        let p = dir.join("charts").join(format!("{}.json", hash_of(audio)));
        let v: Value =
            serde_json::from_slice(&fs::read(&p).with_context(|| p.display().to_string())?)?;
        Ok(v["beats"].clone())
    };
    let mut n = 0;
    for r in rows {
        if r.get("error").is_some() || (subset != "all" && str_field(r, "split") != subset) {
            continue;
        }
        let audio = str_field(r, "audio");
        if beats(cur, audio)? != beats(run, audio)? {
            n += 1;
        }
    }
    Ok(n)
}

// ---- the rules and the decision ------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rung {
    /// A value of the same quantity from a source: the point estimate of the gain is at least 0.
    One,
    /// A dev sweep: the lower bound of the interval is above the minimum gain.
    Three,
}

/// Everything known about one RUN.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub label: String,
    pub objective: Option<Interval>,
    /// False for a RUN the objective's procedure cannot accept (an `ece_oof5` RUN that is not the
    /// best in sample); the reason is in `why_not`.
    pub eligible: bool,
    pub why_not: String,
    pub step: GateOutcome,
    pub cumulative: GateOutcome,
    /// The two `plan_eval` gates, when the beats changed (or `--plan-when always`); `Err(reason)`
    /// when they were needed and not run.
    pub plan: Option<Result<(GateOutcome, GateOutcome), String>>,
    pub constraints: Vec<Constraint>,
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub name: String,
    pub pass: bool,
    pub detail: String,
}

fn signed(x: f64) -> String {
    format!("{x:+.4}")
}

/// The rules of the design for one candidate, each PASS or FAIL.
pub fn rules(c: &Candidate, rung: Rung, min_gain: f64) -> Vec<Rule> {
    let mut out = vec![];
    out.push(match (&c.objective, rung) {
        (None, _) => Rule {
            name: "objective".into(),
            pass: false,
            detail: "no paired tracks have the objective".into(),
        },
        (Some(i), Rung::One) => Rule {
            name: "objective (rung 1: point >= 0)".into(),
            pass: i.point >= 0.0,
            detail: format!(
                "gain {} [{}, {}]",
                signed(i.point),
                signed(i.lo),
                signed(i.hi)
            ),
        },
        (Some(i), Rung::Three) => Rule {
            name: format!("objective (rung 3: lower bound > {min_gain})"),
            pass: i.lo > min_gain,
            detail: format!(
                "gain {} [{}, {}]",
                signed(i.point),
                signed(i.lo),
                signed(i.hi)
            ),
        },
    });
    if !c.eligible {
        out.push(Rule {
            name: "eligible".into(),
            pass: false,
            detail: c.why_not.clone(),
        });
    }
    for (name, g) in [
        ("step gate (compare CUR -> RUN)", &c.step),
        ("cumulative gate (compare BASE -> RUN)", &c.cumulative),
    ] {
        out.push(Rule {
            name: name.into(),
            pass: g.pass,
            detail: g.cell(),
        });
    }
    match &c.plan {
        None => out.push(Rule {
            name: "plan_eval gates".into(),
            pass: true,
            detail: "not needed: the chart beats are unchanged".into(),
        }),
        Some(Err(why)) => out.push(Rule {
            name: "plan_eval gates".into(),
            pass: false,
            detail: why.clone(),
        }),
        Some(Ok((s, cum))) => {
            for (name, g) in [
                ("plan_eval step (CUR -> RUN)", s),
                ("plan_eval cumulative (BASE -> RUN)", cum),
            ] {
                out.push(Rule {
                    name: name.into(),
                    pass: g.pass,
                    detail: g.cell(),
                });
            }
        }
    }
    for k in &c.constraints {
        out.push(Rule {
            name: format!("constraint {}", k.name),
            pass: k.ok,
            detail: k.detail.clone(),
        });
    }
    out
}

/// The decision over all the candidates of one parameter (or grid).
#[derive(Clone, Debug)]
pub struct Decision {
    /// The index of the accepted candidate.
    pub accepted: Option<usize>,
    pub line: String,
}

pub fn decide(param: &str, cands: &[Candidate], rung: Rung, min_gain: f64) -> Decision {
    let passing: Vec<usize> = (0..cands.len())
        .filter(|&i| rules(&cands[i], rung, min_gain).iter().all(|r| r.pass))
        .collect();
    let best = passing.iter().copied().max_by(|&a, &b| {
        let p = |i: usize| cands[i].objective.map_or(f64::NEG_INFINITY, |o| o.point);
        p(a).total_cmp(&p(b))
    });
    match best {
        Some(i) => {
            let c = &cands[i];
            let o = c.objective.expect("a passing candidate has an objective");
            Decision {
                accepted: Some(i),
                line: format!(
                    "DECISION: ACCEPT {param} = {} (rung {}: gain {} [{}, {}]; step, cumulative{} gates and constraints pass)",
                    c.label,
                    if rung == Rung::One { 1 } else { 3 },
                    signed(o.point),
                    signed(o.lo),
                    signed(o.hi),
                    if c.plan.is_some() { ", plan_eval" } else { "" },
                ),
            }
        }
        None => {
            let why: Vec<String> = cands
                .iter()
                .map(|c| {
                    let failed: Vec<String> = rules(c, rung, min_gain)
                        .into_iter()
                        .filter(|r| !r.pass)
                        .map(|r| r.name)
                        .collect();
                    format!("{}: {}", c.label, failed.join(", "))
                })
                .collect();
            Decision {
                accepted: None,
                line: format!(
                    "DECISION: REJECT {param} (keep the current value; failed rules: {}){}",
                    why.join("; "),
                    if rung == Rung::One {
                        ". A rung-1 value that fails goes to the owner with the failing cells (rule 5), it is not dropped"
                    } else {
                        ""
                    }
                ),
            }
        }
    }
}

// ---- the table -----------------------------------------------------------------------------------

/// The Markdown of the parameter's table (for `PARAMS.md`).
pub fn table_markdown(
    param: &str,
    o: &Objective,
    rung: Rung,
    min_gain: f64,
    cands: &[Candidate],
    decision: &Decision,
) -> String {
    let mut out = format!(
        "#### `{param}`: stage P sweep\n\nObjective `{}` ({}), the cell-balanced mean over the gating cells of dev (small cells pooled), \
         shown as a gain: positive is better, with the paired bootstrap 95 % interval of the gain over the current value. \
         Rung {}: {}. Gates: `eval compare` CUR → RUN (step) and BASE → RUN (cumulative), `plan_eval compare` when the beats change.\n\n",
        o.name,
        o.what,
        if rung == Rung::One { 1 } else { 3 },
        if rung == Rung::One {
            "point estimate of the gain >= 0".to_string()
        } else {
            format!("lower bound of the gain > +{min_gain}")
        },
    );
    out.push_str(
        "| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints | rules |\n|---|---|---|---|---|---|---|---|\n",
    );
    if let Some(cur) = cands.iter().find_map(|c| c.objective) {
        out.push_str(&format!(
            "| current | {:.4} | – | – | – | – | – | – |\n",
            cur.cur
        ));
    }
    for c in cands {
        let rs = rules(c, rung, min_gain);
        let plan = match &c.plan {
            None => "unchanged beats".to_string(),
            Some(Err(w)) => format!("not run: {w}"),
            Some(Ok((s, cum))) => format!("step {}, cumulative {}", s.short(), cum.short()),
        };
        let cons = if c.constraints.is_empty() {
            "–".to_string()
        } else {
            c.constraints
                .iter()
                .map(|k| format!("{} {}", k.name, if k.ok { "PASS" } else { "FAIL" }))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (obj, gain) = match &c.objective {
            Some(i) => (
                format!("{:.4}", i.run),
                format!("{} [{}, {}]", signed(i.point), signed(i.lo), signed(i.hi)),
            ),
            None => ("–".into(), "–".into()),
        };
        out.push_str(&format!(
            "| {} | {obj} | {gain} | {} | {} | {plan} | {cons} | {} |\n",
            c.label,
            c.step.short(),
            c.cumulative.short(),
            if rs.iter().all(|r| r.pass) {
                "PASS".to_string()
            } else {
                format!(
                    "FAIL: {}",
                    rs.iter()
                        .filter(|r| !r.pass)
                        .map(|r| r.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        ));
    }
    let waived: Vec<&String> = cands
        .iter()
        .flat_map(|c| c.step.waived.iter().chain(&c.cumulative.waived))
        .collect();
    if !waived.is_empty() {
        out.push_str("\nKnown exceptions (waived FAIL lines):\n\n");
        for w in waived.iter().collect::<BTreeSet<_>>() {
            out.push_str(&format!("- {w}\n"));
        }
    }
    // Every constraint's value, passing or not: the numbers are the table's source.
    if cands.iter().any(|c| !c.constraints.is_empty()) {
        out.push_str("\nConstraint values:\n\n");
        for c in cands {
            for k in &c.constraints {
                out.push_str(&format!(
                    "- {}: {} {}: {}\n",
                    c.label,
                    k.name,
                    if k.ok { "PASS" } else { "FAIL" },
                    k.detail
                ));
            }
        }
    }
    // Every failing cell of the two gates with its count, the track lists left out (they are in
    // the compare output of the run).
    if cands
        .iter()
        .any(|c| !c.step.fails.is_empty() || !c.cumulative.fails.is_empty())
    {
        out.push_str("\nFailing cells (step gate; the cumulative gate where it differs):\n\n");
        let bare = |l: &str| l.split(": /").next().unwrap_or(l).to_string();
        for c in cands {
            let step: Vec<String> = c.step.fails.iter().map(|l| bare(l)).collect();
            let cum: Vec<String> = c.cumulative.fails.iter().map(|l| bare(l)).collect();
            for l in &step {
                out.push_str(&format!("- {}: step: {l}\n", c.label));
            }
            for l in cum.iter().filter(|l| !step.contains(l)) {
                out.push_str(&format!("- {}: cumulative only: {l}\n", c.label));
            }
        }
    }
    let mut any = false;
    for c in cands {
        for r in rules(c, rung, min_gain).iter().filter(|r| !r.pass) {
            if !any {
                out.push_str("\nFailed rules:\n\n");
                any = true;
            }
            out.push_str(&format!("- {}: {}: {}\n", c.label, r.name, r.detail));
        }
    }
    out.push_str(&format!("\n{}\n", decision.line));
    out
}

/// What the nested block reads of a group, apart from its text.
#[derive(Clone, Debug)]
pub struct NestedFacts {
    pub responds: bool,
    /// Every screened run's out-of-fold 90 % half-width is at most δ.
    pub powered: bool,
    /// The out-of-fold estimate of the final choice has a 90 % half-width of at most δ.
    pub powered_fit: bool,
    /// The out-of-fold paired bootstrap of each candidate (RUN) against CUR; `None` when it failed.
    pub boots: Vec<Option<Boot>>,
    /// Per candidate: the TOST within ±δ.
    pub tost: Vec<bool>,
    pub outcome: Outcome,
}

/// The lower bound of the out-of-fold gain of the incumbent over each neighbour (minus the upper
/// bound of the neighbour's gain). A failed bootstrap is −∞ (the incumbent is not shown ahead of
/// that neighbour), never skipped: skipping made "all above 0" too easy to pass.
pub fn incumbent_lower_bounds(boots: &[Option<Boot>]) -> Vec<f64> {
    boots
        .iter()
        .map(|b| b.as_ref().map_or(f64::NEG_INFINITY, |b| -b.hi))
        .collect()
}

/// The preconditions, the TOST of each candidate and the outcome of a D group under the nested
/// protocol. Power is judged on EACH candidate's own out-of-fold paired group-bootstrap 90 %
/// interval over CUR (half-width at most δ for all of them), never on the choices' gain (which is 0
/// with a zero width whenever CUR wins every fold). A candidate whose bootstrap fails is not
/// powered, not equivalent and gives an incumbent lower bound of −∞. `accepted` is the index of the
/// RUN the decision accepted, if any.
#[cfg(test)]
pub fn nested_facts(
    o: &Objective,
    recs: &[Rec],
    n: &Nested,
    labels: &[String],
    seed: u64,
    reps: usize,
    accepted: Option<usize>,
) -> NestedFacts {
    nested_facts_with(o, recs, n, labels, seed, reps, accepted, PowerMode::All)
}

/// [`nested_facts`] with the power of a `D (fit)` outcome judged by `mode`.
#[allow(clippy::too_many_arguments)]
pub fn nested_facts_with(
    o: &Objective,
    recs: &[Rec],
    n: &Nested,
    labels: &[String],
    seed: u64,
    reps: usize,
    accepted: Option<usize>,
    mode: PowerMode,
) -> NestedFacts {
    let delta = delta_for(o.name);
    let responds =
        (1..=labels.len()).any(|c| response(&in_sample_deltas(recs, c), MIN_RESPONSE_SHARE));
    let boots: Vec<Option<Boot>> = (1..=labels.len())
        .map(|c| {
            let key = format!("select/{}/screen/{}", o.name, labels[c - 1]);
            oof_boot(o, recs, c, seed, &key, reps)
        })
        .collect();
    let powered = !boots.is_empty()
        && boots
            .iter()
            .all(|b| b.as_ref().is_some_and(|b| power((b.lo90, b.hi90), delta)));
    // The estimate of the choices themselves (what a fit is accepted on), judged alone.
    let powered_fit = n
        .oof
        .as_ref()
        .is_some_and(|b| power((b.lo90, b.hi90), delta));
    let tost: Vec<bool> = boots
        .iter()
        .map(|b| {
            b.as_ref()
                .is_some_and(|b| tost_equivalent(&b.diffs, delta, TOST_ALPHA))
        })
        .collect();
    let lower_bounds = incumbent_lower_bounds(&boots);
    let outcome = d_outcome(
        &DInputs {
            response: responds,
            power: powered,
            power_fit: match mode {
                PowerMode::All => powered,
                PowerMode::FitOof => powered_fit,
            },
            fit_accepted: accepted.is_some_and(|i| nested_eligibility(n, i + 1, "").is_ok()),
            incumbent_best_folds: n.cur_best_folds,
            folds: OUTER_FOLDS,
            incumbent_lower_bounds: lower_bounds,
            tost_all: tost.iter().all(|&t| t),
        },
        &format!("{}, {} candidates", o.name, labels.len()),
    );
    NestedFacts {
        responds,
        powered,
        powered_fit,
        boots,
        tost,
        outcome,
    }
}

/// The preconditions of design §5.1.3 come before any acceptance: a group with no response, or one
/// that is underpowered, is never accepted, so the decision line and the exit status of the
/// command say what the nested block below reports.
#[allow(clippy::too_many_arguments)]
fn gate_on_preconditions(
    decision: Decision,
    param: &str,
    o: &Objective,
    recs: &[Rec],
    n: &Nested,
    labels: &[String],
    seed: u64,
    reps: usize,
    mode: PowerMode,
) -> Decision {
    let Some(i) = decision.accepted else {
        return decision;
    };
    let f = nested_facts_with(o, recs, n, labels, seed, reps, Some(i), mode);
    match &f.outcome {
        Outcome::NoResponse(_) | Outcome::Underpowered(_) => Decision {
            accepted: None,
            line: format!(
                "DECISION: REJECT {param} (keep the current value; {}); the nested block below shows the facts",
                f.outcome.label()
            ),
        },
        _ => decision,
    }
}

/// The nested-selection block of the table: coverage, the fold choices and their stability, the
/// preconditions, the TOST of each screened point and the outcome of the group (the part of it that
/// this command can know: the perf, plan, P3b and drum-cell gates are other commands').
#[allow(clippy::too_many_arguments)]
fn nested_report(
    o: &Objective,
    folds: &Folds,
    recs: &[Rec],
    cov: &Coverage,
    n: &Nested,
    labels: &[String],
    accepted: Option<usize>,
    reps: usize,
    mode: PowerMode,
) -> String {
    let name = |c: usize| {
        if c == 0 {
            "current".to_string()
        } else {
            labels[c - 1].clone()
        }
    };
    let mut t = format!(
        "\nNested selection ({}, folds {} of sizes {:?}, seed {:#x}, {} group-bootstrap draws): {} tracks scored; left out and reported only: {} corpus rows ({} in the folds file); not scored (missing fields): {}; failed or unpaired: {}",
        o.name,
        &folds.hash[..12],
        folds.folds.iter().map(Vec::len).collect::<Vec<_>>(),
        folds.seed,
        reps,
        cov.scored,
        cov.corpus,
        folds.excluded_corpus.len(),
        cov.not_scored,
        cov.errors
    );
    if o.kind == Kind::Youden {
        t.push_str(&format!("; no beat truth: {}", cov.no_beat_truth));
    }
    t.push_str(&format!(
        ".\nFold choices (0 is the current run): {}; final choice: {}; folds that chose it: {}/{OUTER_FOLDS} ({MIN_STABLE_FOLDS} needed).\n",
        n.chosen
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(", "),
        n.final_choice,
        folds_choosing_final(n),
    ));
    let delta = delta_for(o.name);
    let f = nested_facts_with(o, recs, n, labels, folds.seed, reps, accepted, mode);
    t.push_str(&format!(
        "Response (>= {:.0} % of the tracks change, any run): {} ({:.1} % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= {delta}): {}{}.\n",
        MIN_RESPONSE_SHARE * 100.0,
        f.responds,
        100.0 * n.deltas.iter().filter(|d| d.abs() > 1e-12).count() as f64
            / n.deltas.len().max(1) as f64,
        f.powered,
        n.oof.as_ref().map_or(String::new(), |b| format!(
            " ({} groups in {} cells)",
            b.groups, b.cells
        )),
    ));
    if mode == PowerMode::FitOof {
        t.push_str(&format!(
            "Power of the fit (--power fit-oof: the final choice's out-of-fold 90 % half-width <= {delta}): {}.\n",
            f.powered_fit
        ));
    }
    for (i, b) in f.boots.iter().enumerate() {
        t.push_str(&format!(
            "TOST {} vs current within +-{delta}: {}{}\n",
            name(i + 1),
            f.tost[i],
            b.as_ref().map_or(
                " (the out-of-fold bootstrap failed)".to_string(),
                |b| format!(
                    " (out-of-fold gain {}, 90 % half-width {:.4})",
                    signed(b.point),
                    (b.hi90 - b.lo90) / 2.0
                )
            )
        ));
    }
    t.push_str(&format!(
        "Outcome by the nested protocol: {}\n",
        f.outcome.label()
    ));
    t
}

/// The out-of-fold estimate of the final choice of a group, as `eval holm` reads it: `factor` (the
/// group's name), `objective`, `final_choice` (0 is the current run), `folds_choosing`, the 95 %
/// and 90 % bounds, `draws` (the gain of each group-bootstrap draw, sorted) and `outcome` (the
/// label of the nested protocol, `D (fit)` only when the final choice is a stable, powered fit).
/// A group without an estimate has `null` bounds and no draws.
pub fn export_oof_json(param: &str, o: &Objective, n: &Nested, f: &NestedFacts) -> Value {
    let (b, draws): (Option<&Boot>, &[f64]) = match &n.oof {
        Some(b) => (Some(b), &b.diffs),
        None => (None, &[]),
    };
    let bound = |pick: fn(&Boot) -> f64| b.map(pick);
    json!({
        "factor": param,
        "objective": o.name,
        "final_choice": n.final_choice,
        "folds_choosing": folds_choosing_final(n),
        "lo95": bound(|b| b.lo),
        "hi95": bound(|b| b.hi),
        "lo90": bound(|b| b.lo90),
        "hi90": bound(|b| b.hi90),
        "draws": draws,
        "outcome": f.outcome.label(),
    })
}

// ---- the command ---------------------------------------------------------------------------------

#[derive(Debug)]
struct Args {
    dirs: Vec<PathBuf>,
    objective: String,
    rung: Rung,
    min_gain: f64,
    constraints: Vec<String>,
    param: Option<String>,
    table_dir: PathBuf,
    waive: Vec<String>,
    plan_eval: Option<PathBuf>,
    /// `--split dev`, `--split-file`, `--manifest`: all three, always (the guard, design §2.1).
    split: Option<String>,
    split_file: Option<PathBuf>,
    manifest: Option<PathBuf>,
    plan_always: bool,
    subset: String,
    out: Option<PathBuf>,
    /// `--folds P5-FOLDS.json`: the nested selection on the committed outer folds.
    folds: Option<PathBuf>,
    /// `--power all|fit-oof`: how the power of a `D (fit)` outcome is judged.
    power: PowerMode,
    /// `--reps N`: the group-bootstrap draws of the nested block.
    reps: usize,
    /// `--export-oof FILE`: the out-of-fold estimate of the final choice, for `eval holm`.
    export_oof: Option<PathBuf>,
}

fn parse(args: &[String]) -> Result<Args> {
    let mut a = Args {
        dirs: vec![],
        objective: String::new(),
        rung: Rung::Three,
        min_gain: MIN_GAIN,
        constraints: vec![],
        param: None,
        table_dir: data::scratch_dir(DEFAULT_TABLE_DIR),
        waive: vec![],
        plan_eval: None,
        split: None,
        split_file: None,
        manifest: None,
        plan_always: false,
        subset: "dev".into(),
        out: None,
        folds: None,
        power: PowerMode::All,
        reps: P5_BOOTSTRAP_REPS,
        export_oof: None,
    };
    let mut it = args.iter();
    while let Some(k) = it.next() {
        if !k.starts_with("--") {
            a.dirs.push(k.into());
            continue;
        }
        let mut val = |what: &str| {
            it.next()
                .cloned()
                .with_context(|| format!("{k} needs {what}"))
        };
        match k.as_str() {
            "--objective" => a.objective = val("a name")?,
            "--rung" => {
                a.rung = match val("1 or 3")?.as_str() {
                    "1" => Rung::One,
                    "3" => Rung::Three,
                    other => bail!("--rung is 1 or 3, not {other}"),
                }
            }
            "--min-gain" => a.min_gain = val("a number")?.parse()?,
            "--constraint" => a.constraints.push(val("a name")?),
            "--param" => a.param = Some(val("a name")?),
            "--table-dir" => a.table_dir = val("a folder")?.into(),
            "--waive" => a.waive.push(val("a text")?),
            "--plan-eval" => a.plan_eval = Some(val("a binary")?.into()),
            "--split" => a.split = Some(val("dev")?),
            "--manifest" => a.manifest = Some(val("a file")?.into()),
            "--plan-when" => {
                a.plan_always = match val("beats or always")?.as_str() {
                    "beats" => false,
                    "always" => true,
                    other => bail!("--plan-when is beats or always, not {other}"),
                }
            }
            "--subset" => a.subset = val("dev, test or all")?,
            "--out" => a.out = Some(val("a file")?.into()),
            "--folds" => a.folds = Some(val("a file")?.into()),
            "--power" => {
                a.power = match val("all or fit-oof")?.as_str() {
                    "all" => PowerMode::All,
                    "fit-oof" => PowerMode::FitOof,
                    other => bail!("--power is all or fit-oof, not {other}"),
                }
            }
            "--reps" => {
                a.reps = val("a number")?.parse()?;
                if a.reps == 0 {
                    bail!("--reps is at least 1");
                }
            }
            "--export-oof" => a.export_oof = Some(val("a file")?.into()),
            "--drum-truth" => compare::DRUM_TRUTH.store(true, Ordering::Relaxed),
            "--split-file" => a.split_file = Some(val("a file")?.into()),
            other => bail!("unknown argument {other}"),
        }
    }
    if a.dirs.len() < 3 {
        bail!(
            "usage: eval select BASE CUR RUN... --objective NAME [--rung 1|3] [--min-gain X] \
             [--constraint same_beat_presence]... [--param NAME] [--table-dir DIR] [--waive TEXT]... \
             [--plan-eval BIN [--manifest FILE] [--plan-when beats|always]] [--subset dev] [--out FILE] \
             --split dev --split-file FILE --manifest FILE [--folds P5-FOLDS.json] \
             [--power all|fit-oof] [--reps N] [--export-oof FILE]"
        );
    }
    // The guard (design §2.1): select reads dev and nothing else, and always through the pinned files.
    match a.split.as_deref() {
        None => bail!("--split dev is needed: a runner never defaults its split"),
        Some("dev") => {}
        Some(other) => bail!("--split {other} is refused: only dev may be read in this phase"),
    }
    if a.split_file.is_none() {
        bail!("--split-file FILE (the pinned split.json) is needed");
    }
    if a.manifest.is_none() {
        bail!("--manifest FILE (the frozen manifest.json) is needed: it has no default");
    }
    if a.subset != "dev" {
        bail!("--subset {} is refused: select reads dev only", a.subset);
    }
    if a.export_oof.is_some() && a.folds.is_none() {
        bail!("--export-oof needs --folds P5-FOLDS.json: it exports the out-of-fold estimate");
    }
    if a.objective.is_empty() {
        bail!(
            "--objective is needed: one of {}",
            OBJECTIVES.map(|o| o.name).join(", ")
        );
    }
    Ok(a)
}

/// The `set` of a run (`summary.json`), as `name=value` texts.
fn run_sets(dir: &Path) -> Vec<String> {
    fs::read(dir.join("summary.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.pointer("/run/set").cloned())
        .and_then(|s| s.as_array().cloned())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// The parameter names and the label (the values) that RUN sets and CUR does not.
fn label_of(cur: &Path, run: &Path) -> (Vec<String>, String) {
    let before = run_sets(cur);
    let new: Vec<String> = run_sets(run)
        .into_iter()
        .filter(|s| !before.contains(s))
        .collect();
    if new.is_empty() {
        let name = run
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        return (vec![], name);
    }
    let names = new
        .iter()
        .filter_map(|s| s.split_once('=').map(|(n, _)| n.to_string()))
        .collect();
    let values = new
        .iter()
        .filter_map(|s| s.split_once('='))
        .map(|(n, v)| {
            if new.len() == 1 {
                v.replace(':', " ")
            } else {
                format!("{n}={}", v.replace(':', " "))
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    (names, values)
}

fn read_synthetic(run: &Path) -> Option<Vec<Value>> {
    read_rows(&run.join("synthetic.jsonl")).ok()
}

/// The rows of a run folder, after the guard: no audio twice (a duplicate is an error, never a merge
/// by audio), every row a dev track of the pinned split, and the folder's identity the pinned one.
fn checked_rows(dir: &Path, what: &str, pinned: &guard::Pinned) -> Result<Vec<Value>> {
    let rows = read_rows(&dir.join("tracks.jsonl"))
        .with_context(|| format!("{what} {}", dir.display()))?;
    let mut seen = BTreeSet::new();
    for r in &rows {
        let audio = str_field(r, "audio");
        if !seen.insert(audio) {
            bail!(
                "{what} {}: {audio} has two rows in tracks.jsonl",
                dir.display()
            );
        }
    }
    pinned
        .check_rows(rows.iter().map(|r| str_field(r, "audio")), false)
        .with_context(|| format!("{what} {}", dir.display()))?;
    guard::check_identity(guard::meta_beside(dir).as_ref(), true)
        .with_context(|| format!("{what} {}", dir.display()))?;
    Ok(rows)
}

/// The pinned split and the folds file's pin. The tests stand in for the files that cannot be
/// pinned there.
fn open_guard(a: &Args) -> Result<(guard::Pinned, String)> {
    #[cfg(test)]
    if let Some(p) = tests::STAND_IN.with(|s| s.borrow().clone()) {
        return Ok(p);
    }
    let pinned = guard::open(
        a.split.as_deref(),
        a.split_file.as_deref(),
        a.manifest.as_deref(),
    )?;
    Ok((pinned, FOLDS_SHA256.to_string()))
}

/// `eval select ...` (the arguments after `select`); true when a candidate was accepted.
pub fn run(args: &[String]) -> Result<bool> {
    let a = parse(args)?;
    let objective = objective_named(&a.objective)?;
    for k in &a.constraints {
        if !CONSTRAINTS.contains(&k.as_str()) {
            bail!(
                "unknown constraint {k:?}; one of {}",
                CONSTRAINTS.join(", ")
            );
        }
    }
    // Every objective is scored on the committed outer folds (design 5.1.2): a choice made on all
    // of dev and scored on all of dev is in-sample, and a Youden threshold is fitted on training
    // folds, never on the tracks it scores.
    if a.folds.is_none() {
        bail!(
            "{} needs --folds P5-FOLDS.json: the choice is made on four folds and scored on the fifth",
            objective.name
        );
    }
    let (pinned, folds_sha) = open_guard(&a)?;
    let (base, cur, runs) = (&a.dirs[0], &a.dirs[1], &a.dirs[2..]);
    checked_rows(base, "BASE", &pinned)?;
    let cur_rows = checked_rows(cur, "CUR", &pinned)?;
    let run_rows: Vec<Vec<Value>> = runs
        .iter()
        .map(|d| checked_rows(d, "RUN", &pinned))
        .collect::<Result<_>>()?;
    let plan_cfg = match (&a.plan_eval, &a.split_file, &a.manifest) {
        (Some(bin), Some(split_file), Some(manifest)) => Some(PlanCfg {
            bin: bin.clone(),
            manifest: manifest.clone(),
            split_file: split_file.clone(),
        }),
        _ => None,
    };
    // The nested selection on the committed outer folds (design §5.1.2), for every objective.
    let nested = match &a.folds {
        None => None,
        Some(path) => {
            let folds = load_folds(path, &pinned, &folds_sha)?;
            let mut all: Vec<&[Value]> = vec![&cur_rows];
            all.extend(run_rows.iter().map(Vec::as_slice));
            let (recs, cov) = build_recs(&objective, &all, &folds, &a.subset)?;
            let key = format!("select/{}/nested", objective.name);
            let n = nested_select(&objective, &recs, all.len(), folds.seed, &key, a.reps);
            Some((folds, recs, cov, n))
        }
    };
    let oof = (objective.kind == Kind::EceOof5 && nested.is_none()).then(|| {
        let mut all: Vec<&[Value]> = vec![&cur_rows];
        all.extend(run_rows.iter().map(Vec::as_slice));
        oof_procedure(&all, &a.subset, "select/oof", BOOTSTRAP_REPS)
    });
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut cands = vec![];
    for (k, (dir, rr)) in runs.iter().zip(&run_rows).enumerate() {
        let (n, label) = label_of(cur, dir);
        names.extend(n);
        let items = pair_items(&objective, &cur_rows, rr, &a.subset);
        let key = format!("select/{}/{label}", objective.name);
        let mut objective_interval = gain_interval(&items, objective.dir, &key, BOOTSTRAP_REPS);
        let (mut eligible, mut why_not) = (true, String::new());
        if let Some((folds, recs, _, n)) = &nested {
            // Candidate 0 is CUR; RUN k is candidate k + 1. Every RUN shows its own out-of-fold gain
            // (never an in-sample one); only the final choice, chosen by at least MIN_STABLE_FOLDS
            // of the folds and with its out-of-fold estimate, can be accepted: the same rule the
            // report of the nested block reads.
            objective_interval =
                oof_boot(&objective, recs, k + 1, folds.seed, &key, a.reps).map(|b| b.interval());
            let final_name = if n.final_choice == 0 {
                "the current run".to_string()
            } else {
                label_of(cur, &runs[n.final_choice - 1]).1
            };
            match nested_eligibility(n, k + 1, &final_name) {
                Ok(()) => {
                    // The choices' out-of-fold gain, which exists (checked just above).
                    objective_interval = n.oof.as_ref().map(Boot::interval);
                }
                Err(why) => {
                    eligible = false;
                    why_not = why;
                }
            }
        }
        if let Some(oof) = &oof {
            // Candidate 0 is CUR; RUN k is candidate k + 1.
            if oof.best_in_sample == k + 1 {
                objective_interval = oof.interval.or(objective_interval);
            } else {
                eligible = false;
                why_not = format!(
                    "the best run in sample is {}; only it is scored out of fold and can be accepted (the gain shown is in sample)",
                    if oof.best_in_sample == 0 {
                        "the current one".to_string()
                    } else {
                        label_of(cur, &runs[oof.best_in_sample - 1]).1
                    }
                );
            }
        }
        let step = eval_gate(cur, dir, &a.subset, &a.waive, &dir.join("select-step.md"))?;
        let cumulative = eval_gate(
            base,
            dir,
            &a.subset,
            &a.waive,
            &dir.join("select-cumulative.md"),
        )?;
        let changed = beats_changed(cur, dir, rr, &a.subset)?;
        let plan = if changed > 0 || a.plan_always {
            Some(match &plan_cfg {
                None => Err(format!(
                    "{changed} tracks changed their beats and --plan-eval was not given"
                )),
                Some(cfg) => plan_gate(cfg, cur, dir, &dir.join("plan-step.md"))
                    .and_then(|s| {
                        Ok((
                            s,
                            plan_gate(cfg, base, dir, &dir.join("plan-cumulative.md"))?,
                        ))
                    })
                    .map_err(|e| format!("{e:#}")),
            })
        } else {
            None
        };
        let constraints = a
            .constraints
            .iter()
            .map(|k| match k.as_str() {
                "drum_auc" => drum_auc(&cur_rows, rr, &a.subset),
                "stage3_synthetic" => stage3_synthetic(dir),
                _ => {
                    let synthetic = read_synthetic(cur).zip(read_synthetic(dir));
                    same_beat_presence(
                        &cur_rows,
                        rr,
                        &a.subset,
                        synthetic
                            .as_ref()
                            .map(|(c, r)| (c.as_slice(), r.as_slice())),
                    )
                }
            })
            .collect();
        cands.push(Candidate {
            label,
            objective: objective_interval,
            eligible,
            why_not,
            step,
            cumulative,
            plan,
            constraints,
        });
    }
    let param = a
        .param
        .clone()
        .unwrap_or_else(|| names.iter().cloned().collect::<Vec<_>>().join("+"));
    let param = if param.is_empty() {
        "param".to_string()
    } else {
        param
    };
    let mut decision = decide(&param, &cands, a.rung, a.min_gain);
    if let Some((folds, recs, _, n)) = &nested {
        let labels: Vec<String> = runs.iter().map(|d| label_of(cur, d).1).collect();
        decision = gate_on_preconditions(
            decision, &param, &objective, recs, n, &labels, folds.seed, a.reps, a.power,
        );
    }
    let mut text = table_markdown(&param, &objective, a.rung, a.min_gain, &cands, &decision);
    if let Some(oof) = &oof {
        text.push_str(&format!(
            "\nOut-of-fold: folds chose {} (0 is the current run); best in sample: {}.\n",
            oof.chosen
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            oof.best_in_sample
        ));
    }
    if let Some((folds, recs, cov, n)) = &nested {
        let labels: Vec<String> = runs.iter().map(|d| label_of(cur, d).1).collect();
        text.push_str(&nested_report(
            &objective,
            folds,
            recs,
            cov,
            n,
            &labels,
            decision.accepted,
            a.reps,
            a.power,
        ));
    }
    if let (Some(path), Some((folds, recs, _, n))) = (&a.export_oof, &nested) {
        let labels: Vec<String> = runs.iter().map(|d| label_of(cur, d).1).collect();
        // The inference of the final choice itself: its outcome ignores the gates of the other
        // commands, which a factor passes or fails apart from its significance.
        let facts = nested_facts_with(
            &objective,
            recs,
            n,
            &labels,
            folds.seed,
            a.reps,
            n.final_choice.checked_sub(1),
            a.power,
        );
        let doc = export_oof_json(&param, &objective, n, &facts);
        fs::write(path, serde_json::to_string_pretty(&doc)? + "\n")
            .with_context(|| format!("--export-oof {}", path.display()))?;
    }
    for c in &cands {
        for g in [&c.step, &c.cumulative] {
            for f in g.fails.iter().take(6) {
                text.push_str(&format!("\n{}: {f}", c.label));
            }
        }
    }
    text.push('\n');
    fs::create_dir_all(&a.table_dir)?;
    let file: String = param
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '+' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    fs::write(a.table_dir.join(format!("{file}.md")), &text)?;
    if let Some(o) = &a.out {
        fs::write(o, &text)?;
    }
    print!("{text}");
    Ok(decision.accepted.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    thread_local! {
        /// The split and folds pin that `open_guard` returns in a test (the real files cannot be
        /// pinned there); the flags are still required by `parse`.
        pub(super) static STAND_IN: RefCell<Option<(guard::Pinned, String)>> =
            const { RefCell::new(None) };
    }

    fn gate(pass: bool) -> GateOutcome {
        GateOutcome {
            pass,
            fails: if pass {
                vec![]
            } else {
                vec!["FAIL x: y".into()]
            },
            waived: vec![],
            note: if pass {
                String::new()
            } else {
                "FAIL x: y".into()
            },
        }
    }

    fn interval(point: f64, lo: f64, hi: f64) -> Interval {
        Interval {
            run: 0.5 + point,
            cur: 0.5,
            point,
            lo,
            hi,
            cells: 3,
            tracks: 100,
        }
    }

    fn cand(label: &str, i: Interval, step: bool, cumulative: bool) -> Candidate {
        Candidate {
            label: label.into(),
            objective: Some(i),
            eligible: true,
            why_not: String::new(),
            step: gate(step),
            cumulative: gate(cumulative),
            plan: None,
            constraints: vec![],
        }
    }

    #[test]
    fn a_better_but_wide_candidate_is_rejected_at_rung_3() {
        // The point estimate is +0.012, the interval reaches below the minimum gain.
        let wide = cand("wide", interval(0.012, -0.002, 0.026), true, true);
        let d = decide("p", &[wide], Rung::Three, MIN_GAIN);
        assert!(d.accepted.is_none(), "{}", d.line);
        assert!(
            d.line.contains("REJECT") && d.line.contains("objective"),
            "{}",
            d.line
        );
        // A narrow one clears the bound; exactly the bound does not (strictly above).
        let narrow = cand("narrow", interval(0.006, 0.0021, 0.0099), true, true);
        assert_eq!(
            decide("p", &[narrow], Rung::Three, MIN_GAIN).accepted,
            Some(0)
        );
        let on_the_bound = cand("edge", interval(0.006, MIN_GAIN, 0.0099), true, true);
        assert!(
            decide("p", &[on_the_bound], Rung::Three, MIN_GAIN)
                .accepted
                .is_none()
        );
    }

    #[test]
    fn a_point_estimate_of_zero_passes_rung_1_only_if_both_gates_pass() {
        let zero = |step, cum| cand("v", interval(0.0, -0.01, 0.01), step, cum);
        assert_eq!(
            decide("p", &[zero(true, true)], Rung::One, MIN_GAIN).accepted,
            Some(0)
        );
        for (step, cum) in [(false, true), (true, false), (false, false)] {
            let d = decide("p", &[zero(step, cum)], Rung::One, MIN_GAIN);
            assert!(d.accepted.is_none(), "{}", d.line);
            // A failing rung-1 value is reported, not dropped silently.
            assert!(d.line.contains("owner"), "{}", d.line);
        }
        // A point estimate under 0 fails whatever the gates say; the same one at rung 3 is no better.
        let below = cand("v", interval(-0.0001, -0.01, 0.01), true, true);
        assert!(
            decide("p", &[below], Rung::One, MIN_GAIN)
                .accepted
                .is_none()
        );
    }

    #[test]
    fn a_grid_is_one_decision_and_the_best_passing_point_wins() {
        let good = cand("a", interval(0.004, 0.003, 0.006), true, true);
        let better_but_gated = cand("b", interval(0.009, 0.008, 0.010), true, false);
        let best = cand("c", interval(0.006, 0.004, 0.008), true, true);
        let d = decide("p", &[good, better_but_gated, best], Rung::Three, MIN_GAIN);
        assert_eq!(d.accepted, Some(2), "{}", d.line);
    }

    #[test]
    fn a_plan_gate_that_was_needed_and_not_run_blocks_the_candidate() {
        let mut c = cand("v", interval(0.01, 0.005, 0.015), true, true);
        c.plan = Some(Err("not run".into()));
        assert!(
            decide("p", &[c.clone()], Rung::Three, MIN_GAIN)
                .accepted
                .is_none()
        );
        c.plan = Some(Ok((gate(true), gate(true))));
        assert_eq!(
            decide("p", &[c.clone()], Rung::Three, MIN_GAIN).accepted,
            Some(0)
        );
        c.plan = Some(Ok((gate(true), gate(false))));
        assert!(decide("p", &[c], Rung::Three, MIN_GAIN).accepted.is_none());
    }

    #[test]
    fn an_ineligible_candidate_is_never_accepted() {
        let mut c = cand("v", interval(0.01, 0.005, 0.015), true, true);
        c.eligible = false;
        c.why_not = "not the best in sample".into();
        assert!(decide("p", &[c], Rung::Three, MIN_GAIN).accepted.is_none());
    }

    /// A row of a dev track.
    fn row(audio: &str, cell: &str, fields: &[(&str, f64)]) -> Value {
        let mut r = json!({"audio": audio, "cell": cell, "dataset": "ballroom", "split": "dev", "drums": "yes"});
        for (k, v) in fields {
            r[*k] = json!(v);
        }
        r
    }

    #[test]
    fn the_small_cells_are_pooled_into_the_cell_they_join() {
        assert_eq!(
            gating_cell("ballroom/Rumba-American"),
            "ballroom/Rumba-Misc"
        );
        assert_eq!(gating_cell("corpus/rubato"), "corpus/built");
        assert_eq!(gating_cell("ballroom/Tango"), "ballroom/Tango");
        let o = objective_named("beat_f").unwrap();
        // 4 Misc tracks at 0.5 -> 0.6, 4 American ones at 0.9 -> 0.9: one cell, mean 0.7 -> 0.75.
        // Unpooled the two cells would be balanced to (0.5 + 0.9) / 2 = 0.7 -> 0.75 as well, so the
        // test also moves the tracks' counts: the pooled cell weighs the 4 + 4 tracks as one vote.
        let mut cur = vec![];
        let mut run = vec![];
        for k in 0..4 {
            cur.push(row(
                &format!("m{k}"),
                "ballroom/Rumba-Misc",
                &[("beat_f", 0.5)],
            ));
            run.push(row(
                &format!("m{k}"),
                "ballroom/Rumba-Misc",
                &[("beat_f", 0.6)],
            ));
        }
        for k in 0..4 {
            cur.push(row(
                &format!("a{k}"),
                "ballroom/Rumba-American",
                &[("beat_f", 0.9)],
            ));
            run.push(row(
                &format!("a{k}"),
                "ballroom/Rumba-American",
                &[("beat_f", 0.9)],
            ));
        }
        cur.push(row("t", "ballroom/Tango", &[("beat_f", 0.2)]));
        run.push(row("t", "ballroom/Tango", &[("beat_f", 0.2)]));
        let items = pair_items(&o, &cur, &run, "dev");
        assert_eq!(
            items
                .iter()
                .filter(|i| i.cell == "ballroom/Rumba-Misc")
                .count(),
            8
        );
        assert!(items.iter().all(|i| i.cell != "ballroom/Rumba-American"));
        let i = gain_interval(&items, o.dir, "t", 200).unwrap();
        assert_eq!(
            i.cells, 2,
            "the Misc and Tango cells vote, the American one does not"
        );
        // Pooled Misc: 0.7 -> 0.75; Tango 0.2 -> 0.2; balanced 0.45 -> 0.475.
        assert!(
            (i.cur - 0.45).abs() < 1e-12 && (i.run - 0.475).abs() < 1e-12,
            "{i:?}"
        );
        assert!((i.point - 0.025).abs() < 1e-12);
    }

    #[test]
    fn a_lower_is_better_objective_reads_as_a_positive_gain_when_it_falls() {
        let bins = |hit: f64| {
            let mut b = [Bin::default(); ECE_BINS];
            // 10 beats at confidence 0.9, `hit` of them right.
            b[9] = Bin {
                n: 10.0,
                conf: 9.0,
                hit,
            };
            b
        };
        let item = |cell: &str, c: f64, r: f64| Item {
            cell: cell.into(),
            cur: Side::B(bins(c)),
            run: Side::B(bins(r)),
        };
        // ECE 0.4 -> 0.0 on one cell and 0.0 -> 0.0 on the other.
        let items: Vec<Item> = (0..6)
            .map(|_| item("a", 5.0, 9.0))
            .chain((0..6).map(|_| item("b", 9.0, 9.0)))
            .collect();
        let i = gain_interval(&items, Dir::Lower, "k", 100).unwrap();
        assert!((i.cur - 0.2).abs() < 1e-9 && i.run.abs() < 1e-9, "{i:?}");
        assert!((i.point - 0.2).abs() < 1e-9 && i.lo > 0.0, "{i:?}");
    }

    #[test]
    fn meter_accuracy_counts_the_ballroom_cells_only() {
        assert_eq!(expected_meter("ballroom/Waltz"), Some(3));
        assert_eq!(expected_meter("ballroom/VienneseWaltz"), Some(3));
        assert_eq!(expected_meter("ballroom/Tango"), Some(4));
        assert_eq!(expected_meter("gtzan/jazz"), None);
        let o = objective_named("meter_acc").unwrap();
        let mk = |audio: &str, cell: &str, meter: f64| row(audio, cell, &[("meter", meter)]);
        let cur = vec![
            mk("w", "ballroom/Waltz", 4.0),
            mk("t", "ballroom/Tango", 4.0),
            mk("j", "gtzan/jazz", 3.0),
        ];
        let run = vec![
            mk("w", "ballroom/Waltz", 3.0),
            mk("t", "ballroom/Tango", 3.0),
            mk("j", "gtzan/jazz", 4.0),
        ];
        let items = pair_items(&o, &cur, &run, "dev");
        assert_eq!(items.len(), 2, "the jazz track is not counted");
        // Waltz: 0 -> 1, Tango: 1 -> 0, balanced 0.5 -> 0.5.
        let i = gain_interval(&items, o.dir, "m", 50).unwrap();
        assert!((i.cur - 0.5).abs() < 1e-12 && (i.run - 0.5).abs() < 1e-12);
    }

    /// A dev row with `n_beats` and the truth's beat count.
    fn track(audio: &str, cell: &str, truth: f64, n: f64) -> Value {
        row(audio, cell, &[("n_beats_truth", truth), ("n_beats", n)])
    }

    fn song(name: &str, truth: u32, n: u32) -> Value {
        json!({"name": name, "truth_beats": truth, "n_beats": n})
    }

    #[test]
    fn a_track_with_a_beat_truth_may_gain_beats_but_not_lose_them_all() {
        let cur = vec![
            track("a", "ballroom/Tango", 40.0, 10.0),
            track("b", "ballroom/Tango", 40.0, 0.0),
        ];
        let ok = vec![
            track("a", "ballroom/Tango", 40.0, 3.0),
            track("b", "ballroom/Tango", 40.0, 12.0),
        ];
        let s = vec![song("piano", 30, 31)];
        let k = same_beat_presence(&cur, &ok, "dev", Some((&s, &s)));
        assert!(k.ok && k.detail.contains("b 0 -> 12"), "{}", k.detail);
        let lost = vec![
            track("a", "ballroom/Tango", 40.0, 0.0),
            track("b", "ballroom/Tango", 40.0, 0.0),
        ];
        let k = same_beat_presence(&cur, &lost, "dev", Some((&s, &s)));
        assert!(
            !k.ok && k.detail.contains("a lost all its beats"),
            "{}",
            k.detail
        );
        // A synthetic song with a beat truth: the same.
        let s_lost = vec![song("piano", 30, 0)];
        let k = same_beat_presence(&cur, &ok, "dev", Some((&s, &s_lost)));
        assert!(
            !k.ok && k.detail.contains("synthetic piano lost all its beats"),
            "{}",
            k.detail
        );
        let s_more = vec![song("piano", 30, 40)];
        assert!(same_beat_presence(&cur, &ok, "dev", Some((&s, &s_more))).ok);
    }

    #[test]
    fn a_beatless_song_may_lose_beats_and_must_not_gain_them() {
        let cur = vec![
            track("r", "corpus/rubato", 0.0, 0.0),
            track("q", "corpus/rubato", 0.0, 9.0),
        ];
        let s_cur = vec![song("pad", 0, 76), song("wind_noise", 0, 0)];
        // The pad goes 76 -> 0 and a rubato piece goes 9 -> 0: both pass, and the report says so.
        let better = vec![
            track("r", "corpus/rubato", 0.0, 0.0),
            track("q", "corpus/rubato", 0.0, 0.0),
        ];
        let s_better = vec![song("pad", 0, 0), song("wind_noise", 0, 0)];
        let k = same_beat_presence(&cur, &better, "dev", Some((&s_cur, &s_better)));
        assert!(k.ok, "{}", k.detail);
        assert!(
            k.detail.contains("q 9 -> 0") && k.detail.contains("synthetic pad 76 -> 0"),
            "{}",
            k.detail
        );
        // A beatless piece or song that gains beats where it had none fails.
        let worse = vec![
            track("r", "corpus/rubato", 0.0, 5.0),
            track("q", "corpus/rubato", 0.0, 9.0),
        ];
        let k = same_beat_presence(&cur, &worse, "dev", Some((&s_cur, &s_better)));
        assert!(!k.ok && k.detail.contains("r gained beats"), "{}", k.detail);
        let s_worse = vec![song("pad", 0, 76), song("wind_noise", 0, 4)];
        let k = same_beat_presence(&cur, &better, "dev", Some((&s_cur, &s_worse)));
        assert!(
            !k.ok && k.detail.contains("synthetic wind_noise gained beats"),
            "{}",
            k.detail
        );
    }

    #[test]
    fn a_song_with_no_truth_either_way_keeps_its_beat_state() {
        // `chord_changes` has no beat truth and is not beatless by construction (`chords_with_drums`
        // has drums); an SMD track has no beat truth.
        let cur = vec![
            track("s", "smd/piano-onsets", 0.0, 6.0),
            track("t", "smd/piano-onsets", 0.0, 0.0),
        ];
        let s_cur = vec![song("chord_changes", 0, 40), song("loudness_ramp", 0, 0)];
        let same = vec![
            track("s", "smd/piano-onsets", 0.0, 9.0),
            track("t", "smd/piano-onsets", 0.0, 0.0),
        ];
        let s_same = vec![song("chord_changes", 0, 12), song("loudness_ramp", 0, 0)];
        assert!(same_beat_presence(&cur, &same, "dev", Some((&s_cur, &s_same))).ok);
        for (rows, songs, what) in [
            (
                vec![
                    track("s", "smd/piano-onsets", 0.0, 0.0),
                    track("t", "smd/piano-onsets", 0.0, 0.0),
                ],
                s_same.clone(),
                "s lost all its beats",
            ),
            (
                vec![
                    track("s", "smd/piano-onsets", 0.0, 6.0),
                    track("t", "smd/piano-onsets", 0.0, 2.0),
                ],
                s_same.clone(),
                "t gained beats",
            ),
            (
                same.clone(),
                vec![song("chord_changes", 0, 0), song("loudness_ramp", 0, 0)],
                "synthetic chord_changes lost all its beats",
            ),
            (
                same.clone(),
                vec![song("chord_changes", 0, 40), song("loudness_ramp", 0, 3)],
                "synthetic loudness_ramp gained beats",
            ),
        ] {
            let k = same_beat_presence(&cur, &rows, "dev", Some((&s_cur, &songs)));
            assert!(!k.ok && k.detail.contains(what), "{what}: {}", k.detail);
        }
        // A missing synthetic song, and no synthetic rows at all, are failures.
        let k = same_beat_presence(&cur, &same, "dev", Some((&s_cur, &s_same[..1])));
        assert!(!k.ok && k.detail.contains("missing in RUN"), "{}", k.detail);
        assert!(!same_beat_presence(&cur, &same, "dev", None).ok);
    }

    /// Writes `rows` as the `tracks.jsonl` of a scratch run folder.
    fn write_rows(dir: &Path, rows: &[Value]) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let p = dir.join("tracks.jsonl");
        let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
        fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn the_cumulative_gate_catches_three_steps_of_minus_0_004() {
        let dir = std::env::temp_dir().join(format!("select-test-cum-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        // 12 tracks of one cell; each step lowers every track's beat F by 0.004.
        let run_at = |k: usize| -> Vec<Value> {
            (0..12)
                .map(|t| {
                    row(
                        &format!("t{t}"),
                        "ballroom/Tango",
                        &[("beat_f", 0.8 - 0.004 * k as f64 + 0.001 * t as f64)],
                    )
                })
                .collect()
        };
        let paths: Vec<PathBuf> = (0..4)
            .map(|k| write_rows(&dir.join(format!("r{k}")), &run_at(k)))
            .collect();
        let o = Options {
            charts: (None, None),
            subset: "dev".into(),
            waive_charts: true,
            drum_truth: false,
            pool: true,
        };
        // Every step passes: -0.004 is inside the margin of 0.01.
        for k in 0..3 {
            let r = compare::report(&paths[k], &paths[k + 1], &o).unwrap();
            assert!(r.pass(), "step {k}: {:?}", r.fails);
        }
        // Three steps together are -0.012: the cumulative gate fails, on beat F.
        let r = compare::report(&paths[0], &paths[3], &o).unwrap();
        assert!(!r.pass(), "the cumulative drift went through");
        assert!(
            r.fails.iter().any(|f| f.contains("beat_f")),
            "{:?}",
            r.fails
        );
        // A waiver by text turns exactly that failure into a listed exception.
        let g = partition(r.fails.clone(), &["beat_f".to_string()]);
        assert!(g.pass && g.waived.len() == r.fails.len());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_pooled_cells_gate_together_and_are_reported_alone() {
        let dir = std::env::temp_dir().join(format!("select-test-pool-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        // Rumba-American has 5 tracks (above the 4 that give an interval): alone, a drop of 0.02 on
        // them fails the margin of 0.01; pooled with 20 unchanged Rumba-Misc tracks it is a mean drop
        // of 0.004.
        let mk = |drop: f64| -> Vec<Value> {
            let mut v: Vec<Value> = (0..20)
                .map(|t| row(&format!("m{t}"), "ballroom/Rumba-Misc", &[("beat_f", 0.7)]))
                .collect();
            v.extend((0..5).map(|t| {
                row(
                    &format!("a{t}"),
                    "ballroom/Rumba-American",
                    &[("beat_f", 0.7 - drop)],
                )
            }));
            v
        };
        let base = write_rows(&dir.join("base"), &mk(0.0));
        let new = write_rows(&dir.join("new"), &mk(0.02));
        let o = |pool| Options {
            charts: (None, None),
            subset: "dev".into(),
            waive_charts: true,
            drum_truth: false,
            pool,
        };
        let unpooled = compare::report(&base, &new, &o(false)).unwrap();
        assert!(
            unpooled
                .fails
                .iter()
                .any(|f| f.contains("ballroom/Rumba-American")),
            "{:?}",
            unpooled.fails
        );
        let pooled = compare::report(&base, &new, &o(true)).unwrap();
        assert!(pooled.pass(), "{:?}", pooled.fails);
        // Still reported on its own, and the pooled row counts all 25 tracks.
        assert!(
            pooled.text.contains("| ballroom/Rumba-American | 5 |"),
            "{}",
            pooled.text
        );
        assert!(
            pooled.text.contains("| ballroom/Rumba-Misc | 25 |"),
            "{}",
            pooled.text
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_out_of_fold_procedure_scores_the_choice_it_makes_without_the_fold() {
        // 40 tracks, each its own group, one cell. CUR has ECE 0.4 on all; candidate 1 has 0 on all;
        // candidate 2 is as bad as CUR. Every fold picks candidate 1, the gain is the whole 0.4.
        let bins = |hit: f64| {
            let mut b = vec![vec![0.0, 0.0, 0.0]; ECE_BINS];
            b[9] = vec![10.0, 9.0, hit];
            b
        };
        let mk = |hit: f64| -> Vec<Value> {
            (0..40)
                .map(|t| {
                    let mut r = row(&format!("/x/t{t}.wav"), "gtzan/jazz", &[]);
                    r["dataset"] = json!("gtzan");
                    r["ece_bins"] = json!(bins(hit));
                    r
                })
                .collect()
        };
        let (cur, good, bad) = (mk(5.0), mk(9.0), mk(5.0));
        let o = oof_procedure(&[&cur[..], &good[..], &bad[..]], "dev", "k", 100);
        assert_eq!(o.chosen, vec![1; FOLDS]);
        assert_eq!(o.best_in_sample, 1);
        let i = o.interval.unwrap();
        assert!((i.point - 0.4).abs() < 1e-9 && i.lo > 0.39, "{i:?}");
        // With only the current run and a worse one, the procedure keeps the current run: gain 0.
        let worse = mk(1.0);
        let o = oof_procedure(&[&cur[..], &worse[..]], "dev", "k", 100);
        assert_eq!((o.best_in_sample, o.chosen), (0, vec![0; FOLDS]));
        assert!(o.interval.unwrap().point.abs() < 1e-12);
    }

    #[test]
    fn folds_never_split_a_group() {
        let groups: BTreeSet<String> = (0..50).map(|g| format!("g{g}")).collect();
        let folds = fold_of_groups(&groups);
        assert_eq!(folds.len(), 50);
        let mut sizes = [0usize; FOLDS];
        for f in folds.values() {
            sizes[*f] += 1;
        }
        assert_eq!(sizes, [10; FOLDS]);
        // Deterministic.
        assert_eq!(folds, fold_of_groups(&groups));
    }

    #[test]
    fn the_objective_names_are_the_ten_of_the_design() {
        let names: Vec<&str> = OBJECTIVES.iter().map(|o| o.name).collect();
        assert_eq!(
            names,
            [
                "beat_f",
                "acc1",
                "acc2",
                "down_f",
                "onset_f_harmonic",
                "ece_oof5",
                "meter_acc",
                "youden_usable_grid",
                "meter_ece",
                "chart_note_f"
            ]
        );
        assert!(objective_named("nope").is_err());
    }

    #[test]
    fn the_parameter_and_value_come_from_the_runs_sets() {
        let dir = std::env::temp_dir().join(format!("select-test-label-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mk = |name: &str, set: &[&str]| {
            let d = dir.join(name);
            fs::create_dir_all(&d).unwrap();
            fs::write(
                d.join("summary.json"),
                json!({"run": {"set": set}}).to_string(),
            )
            .unwrap();
            d
        };
        let cur = mk("cur", &["max_bpm=250"]);
        let one = mk("one", &["max_bpm=250", "prior_bpm=120"]);
        let two = mk(
            "two",
            &["max_bpm=250", "clarity_from=0.1", "clarity_range=0.3"],
        );
        assert_eq!(
            label_of(&cur, &one),
            (vec!["prior_bpm".to_string()], "120".to_string())
        );
        let (names, label) = label_of(&cur, &two);
        assert_eq!(
            names,
            vec!["clarity_from".to_string(), "clarity_range".to_string()]
        );
        assert_eq!(label, "clarity_from=0.1, clarity_range=0.3");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_drum_auc_is_the_ranking_chance_and_falls_are_caught() {
        assert_eq!(auc(&[3.0, 4.0], &[1.0, 2.0]), Some(1.0));
        assert_eq!(auc(&[1.0, 2.0], &[3.0, 4.0]), Some(0.0));
        assert_eq!(auc(&[1.0, 2.0], &[1.0, 2.0]), Some(0.5));
        assert_eq!(auc(&[], &[1.0]), None);
        let mk = |audio: &str, drums: &str, m: f64| {
            let mut r = row(audio, "gtzan/rock", &[("drum_measure", m)]);
            r["drums"] = json!(drums);
            r
        };
        // CUR separates perfectly. RUN swaps one drum track under a drumless one: AUC 0.75.
        let cur = vec![
            mk("d1", "yes", 0.9),
            mk("d2", "yes", 0.8),
            mk("n1", "no", 0.2),
            mk("n2", "no", 0.1),
        ];
        let run = vec![
            mk("d1", "yes", 0.9),
            mk("d2", "yes", 0.15),
            mk("n1", "no", 0.2),
            mk("n2", "no", 0.1),
        ];
        assert!(drum_auc(&cur, &cur, "dev").ok);
        let k = drum_auc(&cur, &run, "dev");
        assert!(
            !k.ok && k.detail.contains("1.0000 -> 0.7500"),
            "{}",
            k.detail
        );
        // No measure in the rows is a failure with a reason, not a pass.
        let bare = vec![row("d1", "gtzan/rock", &[])];
        assert!(!drum_auc(&bare, &bare, "dev").ok);
    }

    #[test]
    fn the_owners_drumless_track_counts_as_drumless_in_the_auc() {
        let owner = "<root>/gtzan/genres/pop/pop.00007.wav";
        let mk = |audio: &str, drums: &str, m: f64| {
            let mut r = row(audio, "gtzan/pop", &[("drum_measure", m)]);
            r["drums"] = json!(drums);
            r
        };
        // Tagged `yes` in the rows, but ruled drumless: its low measure is then right, not a miss.
        let rows = vec![
            mk(owner, "yes", 0.1),
            mk("d", "yes", 0.9),
            mk("n", "no", 0.3),
        ];
        let k = drum_auc(&rows, &rows, "dev");
        assert!(
            k.ok && k.detail.contains("AUC 1.0000 -> 1.0000"),
            "{}",
            k.detail
        );
    }

    #[test]
    fn the_synthetic_tests_constraint_reads_the_status_file() {
        let dir = std::env::temp_dir().join(format!("select-test-synth-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(!stage3_synthetic(&dir).ok);
        fs::write(dir.join("synth-tests.status"), "101\n").unwrap();
        assert!(!stage3_synthetic(&dir).ok);
        fs::write(dir.join("synth-tests.status"), "0\n").unwrap();
        assert!(stage3_synthetic(&dir).ok);
        let _ = fs::remove_dir_all(&dir);
    }

    // ---- Phase 5 ------------------------------------------------------------------------------

    /// 50 dev tracks of one cell, each its own group, and 2 corpus tracks.
    fn p5_pinned() -> guard::Pinned {
        let mut v: Vec<(String, String)> = (0..50)
            .map(|i| (format!("/d/t{i}.wav"), format!("gtzan:t{i}")))
            .collect();
        v.push(("/c/c0.wav".into(), "corpus:c0".into()));
        v.push(("/c/c1.wav".into(), "corpus:c1".into()));
        let refs: Vec<(&str, &str)> = v.iter().map(|(a, g)| (a.as_str(), g.as_str())).collect();
        guard::Pinned::of_dev_tracks_in_groups(&refs)
    }

    fn p5_doc() -> Value {
        let mut folds = vec![vec![]; OUTER_FOLDS];
        for i in 0..50 {
            folds[i % OUTER_FOLDS].push(format!("/d/t{i}.wav"));
        }
        json!({
            "seed": 7,
            "split_sha256": "S",
            "manifest_sha256": "M",
            "folds": folds,
            "excluded_corpus": ["/c/c0.wav", "/c/c1.wav"],
            "hash": folds_hash(&folds),
        })
    }

    fn p5_folds() -> Folds {
        parse_folds(&p5_doc(), &p5_pinned(), "S", "M").unwrap()
    }

    fn refuses(doc: &Value, what: &str) {
        let e = parse_folds(doc, &p5_pinned(), "S", "M")
            .unwrap_err()
            .to_string();
        assert!(e.contains(what), "{what}: {e}");
    }

    /// Re-hashes a document after a change to its folds.
    fn rehashed(mut doc: Value) -> Value {
        let folds: Vec<Vec<String>> = serde_json::from_value(doc["folds"].clone()).unwrap();
        doc["hash"] = json!(folds_hash(&folds));
        doc
    }

    #[test]
    fn the_folds_file_is_read_and_checked() {
        let f = p5_folds();
        assert_eq!((f.seed, f.folds.len(), f.excluded_corpus.len()), (7, 5, 2));
        assert_eq!(f.fold_of("/d/t7.wav"), Some(2));
        assert_eq!(f.group_of("/d/t7.wav"), Some("gtzan:t7"));
        assert_eq!(f.fold_of("/c/c0.wav"), None);
        // A missing file.
        let e = load_folds(Path::new("/nonexistent/P5-FOLDS.json"), &p5_pinned(), "x");
        assert!(e.is_err());
        // Other hashes than the pinned ones.
        let mut d = p5_doc();
        d["split_sha256"] = json!("X");
        refuses(&d, "split_sha256");
        let mut d = p5_doc();
        d["manifest_sha256"] = json!("X");
        refuses(&d, "manifest_sha256");
        let mut d = p5_doc();
        d.as_object_mut().unwrap().remove("manifest_sha256");
        refuses(&d, "manifest_sha256");
        // A track in two folds.
        let mut d = p5_doc();
        d["folds"][1]
            .as_array_mut()
            .unwrap()
            .push(json!("/d/t0.wav"));
        refuses(&rehashed(d), "two folds");
        // A track in no fold.
        let mut d = p5_doc();
        d["folds"][0].as_array_mut().unwrap().pop();
        refuses(&rehashed(d), "no fold");
        // A track that is not a dev track of the split.
        let mut d = p5_doc();
        d["folds"][0]
            .as_array_mut()
            .unwrap()
            .push(json!("/d/test.wav"));
        refuses(&rehashed(d), "not a dev track");
        // A corpus track in a fold.
        let mut d = p5_doc();
        d["folds"][0]
            .as_array_mut()
            .unwrap()
            .push(json!("/c/c0.wav"));
        refuses(&rehashed(d), "corpus");
        // The corpus list must be the dev corpus cell.
        let mut d = p5_doc();
        d["excluded_corpus"] = json!(["/c/c0.wav"]);
        refuses(&d, "excluded_corpus");
        // A wrong hash, and the number of folds.
        let mut d = p5_doc();
        d["hash"] = json!("0");
        refuses(&d, "hash");
        let mut d = p5_doc();
        d["folds"].as_array_mut().unwrap().pop();
        refuses(&d, "folds");
    }

    #[test]
    fn a_group_in_two_folds_is_refused() {
        let pinned = guard::Pinned::of_dev_tracks_in_groups(&[
            ("/a.wav", "asap:p"),
            ("/b.wav", "asap:p"),
            ("/c.wav", "asap:q"),
            ("/d.wav", "asap:r"),
            ("/e.wav", "asap:s"),
            ("/f.wav", "asap:t"),
        ]);
        let folds = json!([
            ["/a.wav"],
            ["/b.wav"],
            ["/c.wav"],
            ["/d.wav"],
            ["/e.wav", "/f.wav"]
        ]);
        let fv: Vec<Vec<String>> = serde_json::from_value(folds.clone()).unwrap();
        let doc = json!({"seed": 1, "split_sha256": "S", "manifest_sha256": "M", "folds": folds,
            "excluded_corpus": [], "hash": folds_hash(&fv)});
        let e = parse_folds(&doc, &pinned, "S", "M")
            .unwrap_err()
            .to_string();
        assert!(e.contains("split between folds"), "{e}");
    }

    #[test]
    fn the_folds_hash_is_over_sorted_paths_with_a_blank_line_between_folds() {
        use sha2::{Digest, Sha256};
        let a = vec![
            vec!["b".to_string(), "a".to_string()],
            vec!["c".to_string()],
        ];
        let want = format!("{:x}", Sha256::digest(b"a\nb\n\nc\n"));
        assert_eq!(folds_hash(&a), want);
        // The order inside a fold does not matter, the order of the folds does.
        let b = vec![
            vec!["a".to_string(), "b".to_string()],
            vec!["c".to_string()],
        ];
        assert_eq!(folds_hash(&b), want);
        let c = vec![
            vec!["c".to_string()],
            vec!["a".to_string(), "b".to_string()],
        ];
        assert_ne!(folds_hash(&c), want);
    }

    /// Rows of one candidate: track i has `f(i)` in `field`, in the cell `gtzan/x`.
    fn p5_rows(field: &str, f: impl Fn(usize) -> f64) -> Vec<Value> {
        (0..50)
            .map(|i| {
                let mut r = row(&format!("/d/t{i}.wav"), "gtzan/x", &[(field, f(i))]);
                r["dataset"] = json!("gtzan");
                r
            })
            .collect()
    }

    fn recs_of(o: &Objective, cands: &[&[Value]]) -> (Vec<Rec>, Coverage) {
        build_recs(o, cands, &p5_folds(), "dev").unwrap()
    }

    #[test]
    fn the_nested_choice_of_a_fold_never_reads_the_fold() {
        // Fold k holds tracks i % 5 == k. Candidate 1 is 0.6 outside fold 0 and 0.0 in fold 0 (the
        // trap: read with fold 0 it would be a loser); CUR is 0.5.
        let o = objective_named("beat_f").unwrap();
        let cur = p5_rows("beat_f", |_| 0.5);
        let trap = p5_rows("beat_f", |i| if i % 5 == 0 { 0.0 } else { 0.6 });
        let (recs, cov) = recs_of(&o, &[&cur, &trap]);
        assert_eq!(cov.scored, 50);
        let n = nested_select(&o, &recs, 2, 7, "k", 200);
        // Fold 0 chooses candidate 1 on folds 1 to 4; folds 1 to 4 see the trap in their training
        // set (mean 0.45 < 0.5) and keep CUR; on all of dev the final choice is CUR.
        assert_eq!(n.chosen, vec![1, 0, 0, 0, 0]);
        assert_eq!(n.final_choice, 0);
        // Fold 0 was scored with its choice: 0.0 against 0.5 on a fifth of the tracks.
        let b = n.oof.unwrap();
        assert!((b.point + 0.1).abs() < 1e-9, "{b:?}");
        assert_eq!(n.deltas.len(), 50);
        assert!(response(&n.deltas, 0.05));
    }

    #[test]
    fn a_better_candidate_is_chosen_in_every_fold_and_the_gain_is_scored_out_of_fold() {
        let o = objective_named("beat_f").unwrap();
        let cur = p5_rows("beat_f", |_| 0.5);
        let good = p5_rows("beat_f", |_| 0.6);
        let bad = p5_rows("beat_f", |_| 0.4);
        let (recs, _) = recs_of(&o, &[&cur, &bad, &good]);
        let n = nested_select(&o, &recs, 3, 7, "k", 300);
        assert_eq!((n.chosen.clone(), n.final_choice), (vec![2; 5], 2));
        let b = n.oof.unwrap();
        assert!((b.point - 0.1).abs() < 1e-9 && b.lo > 0.09, "{b:?}");
        assert_eq!(n.cur_best_folds, 0);
        // The incumbent is the strict best when it is the best.
        let (recs, _) = recs_of(&o, &[&good, &cur, &bad]);
        let n = nested_select(&o, &recs, 3, 7, "k", 50);
        assert_eq!((n.final_choice, n.cur_best_folds), (0, 5));
    }

    #[test]
    fn every_objective_reads_its_fields_and_counts_what_lacks_them() {
        let mut r = row(
            "/d/t0.wav",
            "ballroom/Waltz",
            &[
                ("beat_f", 0.8),
                ("tempo_acc1", 1.0),
                ("tempo_acc2", 0.0),
                ("down_f", 0.3),
                ("onset_f_harmonic", 0.4),
                ("chart_note_f", 0.7),
                ("meter", 3.0),
                ("usable_grid", 1.0),
                ("pulse", 0.9),
            ],
        );
        let bins = |hit: f64| {
            let mut b = vec![vec![0.0, 0.0, 0.0]; ECE_BINS];
            b[9] = vec![10.0, 9.0, hit];
            b
        };
        r["ece_bins"] = json!(bins(5.0));
        r["meter_ece_bins"] = json!(bins(9.0));
        let v = |name: &str| side_of(&objective_named(name).unwrap(), &r);
        for (name, want) in [
            ("beat_f", 0.8),
            ("acc1", 1.0),
            ("acc2", 0.0),
            ("down_f", 0.3),
            ("onset_f_harmonic", 0.4),
            ("chart_note_f", 0.7),
            ("meter_acc", 1.0),
        ] {
            match v(name) {
                Some(Side::V(x)) => assert!((x - want).abs() < 1e-12, "{name}"),
                other => panic!("{name}: {other:?}"),
            }
        }
        assert_eq!(
            cell_stat(&[v("ece_oof5").unwrap()]).map(|e| (e * 1e6).round()),
            Some(400000.0)
        );
        assert_eq!(
            cell_stat(&[v("meter_ece").unwrap()]).map(|e| e.round()),
            Some(0.0)
        );
        assert!(matches!(
            v("youden_usable_grid"),
            Some(Side::Y { label: true, score }) if score == 0.9
        ));
        // A row without the field is not scored; the Youden objective needs a beat truth too.
        let bare = row("/d/t1.wav", "ballroom/Waltz", &[]);
        for o in OBJECTIVES {
            assert!(side_of(&o, &bare).is_none(), "{}", o.name);
        }
        let mut no_truth = r.clone();
        no_truth.as_object_mut().unwrap().remove("beat_f");
        assert!(side_of(&objective_named("youden_usable_grid").unwrap(), &no_truth).is_none());
        assert!(
            side_of(&objective_named("meter_ece").unwrap(), &{
                let mut x = r.clone();
                x.as_object_mut().unwrap().remove("meter_ece_bins");
                x
            })
            .is_none()
        );
    }

    #[test]
    fn the_coverage_counts_corpus_rows_and_rows_without_the_field_apart() {
        let o = objective_named("youden_usable_grid").unwrap();
        let mk = |truth_from: usize| -> Vec<Value> {
            let mut v: Vec<Value> = (0..50)
                .map(|i| {
                    let mut r = row(&format!("/d/t{i}.wav"), "gtzan/x", &[("pulse", 0.5)]);
                    r["dataset"] = json!("gtzan");
                    if i >= truth_from {
                        r["beat_f"] = json!(0.9);
                        r["usable_grid"] = json!(f64::from(i % 2 == 0));
                    }
                    r
                })
                .collect();
            let mut c = row("/c/c0.wav", "corpus/built", &[("beat_f", 0.5)]);
            c["dataset"] = json!("corpus");
            v.push(c);
            let mut e = row("/d/t0.wav", "gtzan/x", &[]);
            e["error"] = json!("boom");
            v[0] = e;
            v
        };
        let (cur, run) = (mk(10), mk(10));
        let (recs, cov) = recs_of(&o, &[&cur, &run]);
        // t0 failed; t1..t9 have no beat truth; the corpus row is left out.
        assert_eq!(
            cov,
            Coverage {
                scored: 40,
                corpus: 1,
                errors: 1,
                not_scored: 0,
                no_beat_truth: 9
            }
        );
        assert_eq!(recs.len(), 40);
        // A dev row that is in no fold is an error, not a silent drop.
        let mut stray = mk(0);
        stray.push(row("/d/zz.wav", "gtzan/x", &[("beat_f", 0.5)]));
        assert!(build_recs(&o, &[&stray, &stray], &p5_folds(), "dev").is_err());
    }

    #[test]
    fn the_youden_threshold_comes_from_the_training_folds_only() {
        assert_eq!(youden_max(&[(true, 1.0), (false, 0.0)]), Some((1.0, 1.0)));
        assert_eq!(youden_max(&[(true, 1.0), (true, 0.5)]), None);
        // Positives at 0.9 and 0.4, negatives at 0.5 and 0.1: the best J is 0.5, at 0.9 or 0.4.
        let j = youden_max(&[(true, 0.9), (true, 0.4), (false, 0.5), (false, 0.1)]).unwrap();
        assert!((j.0 - 0.5).abs() < 1e-12);
        let o = objective_named("youden_usable_grid").unwrap();
        // Candidate 1 separates the labels with scores 1 and 0, except that every score of fold 0
        // is shifted up by 10: the threshold of the training folds (1.0) then calls all of fold 0
        // positive, J = 0 there. CUR's pulse is constant: J = 0 everywhere.
        let mk = |score: &dyn Fn(usize) -> f64| -> Vec<Value> {
            (0..50)
                .map(|i| {
                    let mut r = row(
                        &format!("/d/t{i}.wav"),
                        "gtzan/x",
                        &[
                            ("beat_f", 0.9),
                            ("usable_grid", f64::from(i % 2 == 0)),
                            ("pulse", score(i)),
                        ],
                    );
                    r["dataset"] = json!("gtzan");
                    r
                })
                .collect()
        };
        let cur = mk(&|_| 0.5);
        let run = mk(&|i| f64::from(i % 2 == 0) + if i % 5 == 0 { 10.0 } else { 0.0 });
        let (recs, _) = recs_of(&o, &[&cur, &run]);
        let held = |k: usize| {
            let train: Vec<usize> = (0..5).filter(|&f| f != k).collect();
            let pairs: Vec<(&str, Side)> = heldout(&o, &recs, &train, k, 1)
                .into_iter()
                .filter_map(|(i, s)| s.map(|s| (recs[i].cell.as_str(), s)))
                .collect();
            balanced(&pairs).unwrap()
        };
        assert!(
            held(0).abs() < 1e-12,
            "the shifted fold is scored with the training threshold"
        );
        // Fold 1: the training folds include the shifted fold 0, whose positives at 11 and
        // negatives at 10 give a threshold of 1.0 or more still separating the others.
        assert!(held(1) > 0.99, "{}", held(1));
        let n = nested_select(&o, &recs, 2, 7, "k", 100);
        // CUR (constant pulse) has J = 0 on every fold; the candidate wins the inner selections
        // that are made without the shifted fold.
        assert_eq!(n.chosen[0], 1);
        assert!(n.oof.is_some());
        let (_, cov) = recs_of(&o, &[&cur, &run]);
        assert_eq!(cov.scored, 50);
    }

    #[test]
    fn meter_ece_is_a_lower_is_better_objective_on_its_own_bins() {
        let o = objective_named("meter_ece").unwrap();
        let mk = |hit: f64| -> Vec<Value> {
            (0..50)
                .map(|i| {
                    let mut b = vec![vec![0.0, 0.0, 0.0]; ECE_BINS];
                    b[9] = vec![10.0, 9.0, hit];
                    let mut r = row(&format!("/d/t{i}.wav"), "gtzan/x", &[]);
                    r["dataset"] = json!("gtzan");
                    r["meter_ece_bins"] = json!(b);
                    r
                })
                .collect()
        };
        let (cur, run) = (mk(5.0), mk(9.0));
        let (recs, _) = recs_of(&o, &[&cur, &run]);
        let n = nested_select(&o, &recs, 2, 7, "k", 100);
        assert_eq!(n.chosen, vec![1; 5]);
        let b = n.oof.unwrap();
        assert!((b.point - 0.4).abs() < 1e-9 && b.lo > 0.39, "{b:?}");
    }

    #[test]
    fn the_group_bootstrap_is_deterministic_for_a_seed_and_moves_with_another() {
        let o = objective_named("beat_f").unwrap();
        let cur = p5_rows("beat_f", |i| 0.5 + 0.01 * (i % 7) as f64);
        let run = p5_rows("beat_f", |i| {
            0.52 + 0.02 * (i % 5) as f64 - 0.01 * (i % 3) as f64
        });
        let (recs, _) = recs_of(&o, &[&cur, &run]);
        let a = oof_boot(&o, &recs, 1, 7, "k", 300).unwrap();
        let b = oof_boot(&o, &recs, 1, 7, "k", 300).unwrap();
        assert_eq!(a.diffs, b.diffs);
        assert_eq!((a.lo, a.hi), (b.lo, b.hi));
        let c = oof_boot(&o, &recs, 1, 8, "k", 300).unwrap();
        assert_ne!(a.diffs, c.diffs);
        assert_eq!(a.diffs.len(), 300);
        assert!(a.lo90 >= a.lo && a.hi90 <= a.hi);
        assert_eq!((a.cells, a.groups, a.tracks), (1, 50, 50));
        assert_eq!(P5_BOOTSTRAP_REPS, 2000);
    }

    #[test]
    fn groups_are_resampled_whole() {
        // Two groups in one cell; every draw has the two groups drawn with replacement, and a group
        // brings both its tracks. CUR 0 everywhere, RUN 1 in group a and 0 in group b: each draw's
        // mean gain is 1 (aa), 0.5 (ab, ba) or 0 (bb), never a track-level mixture like 0.25.
        let it = |group: &'static str, run: f64| GItem {
            cell: "c",
            group,
            cur: Side::V(0.0),
            run: Side::V(run),
        };
        let items = [it("a", 1.0), it("a", 1.0), it("b", 0.0), it("b", 0.0)];
        let b = group_bootstrap(&items, Dir::Higher, 1, "k", 400).unwrap();
        assert!(
            b.diffs.iter().all(|d| [0.0, 0.5, 1.0].contains(d)),
            "{:?}",
            &b.diffs[..5]
        );
        assert_eq!(b.groups, 2);
    }

    #[test]
    fn the_preconditions() {
        assert!(response(&[0.0, 0.0, 0.1, 0.0], 0.25));
        assert!(!response(&[0.0, 0.0, 0.1, 0.0], 0.26));
        // 2 of 25 is below 5 %? 2/25 = 8 %: it is at least 5 %; 1 of 25 (4 %) is not.
        let mut v = vec![0.0; 25];
        v[0] = -0.3;
        assert!(!response(&v, MIN_RESPONSE_SHARE));
        v[1] = 0.2;
        assert!(response(&v, MIN_RESPONSE_SHARE));
        assert!(!response(&[], 0.05));
        assert!(power((-0.004, 0.004), 0.005));
        assert!(power((-0.005, 0.005), 0.005));
        assert!(!power((-0.007, 0.004), 0.005));
    }

    #[test]
    fn tost_needs_both_one_sided_bounds_inside_the_margin() {
        let spread = |lo: f64, hi: f64| -> Vec<f64> {
            (0..=200)
                .map(|i| lo + (hi - lo) * i as f64 / 200.0)
                .collect()
        };
        assert!(tost_equivalent(&spread(-0.004, 0.004), 0.005, 0.05));
        // The upper bound is outside.
        assert!(!tost_equivalent(&spread(-0.004, 0.009), 0.005, 0.05));
        // The lower bound is outside.
        assert!(!tost_equivalent(&spread(-0.009, 0.004), 0.005, 0.05));
        // A shifted but narrow distribution is not equivalent either.
        assert!(!tost_equivalent(&spread(0.006, 0.007), 0.005, 0.05));
        // 4 % of the draws outside does not break the one-sided 95 % bounds.
        let mut d = spread(-0.002, 0.002);
        d.extend([0.02; 8]);
        assert!(tost_equivalent(&d, 0.005, 0.05));
        assert!(!tost_equivalent(&[], 0.005, 0.05));
        // The margins.
        for n in [
            "beat_f",
            "acc1",
            "acc2",
            "down_f",
            "meter_acc",
            "ece_oof5",
            "meter_ece",
        ] {
            assert_eq!(delta_for(n), 0.005, "{n}");
        }
        assert_eq!(delta_for("chart_note_f"), 0.01);
        assert!(delta_for("nope").is_nan());
        assert!(!tost_equivalent(
            &spread(-0.001, 0.001),
            delta_for("nope"),
            0.05
        ));
    }

    fn inputs() -> DInputs {
        DInputs {
            response: true,
            power: true,
            power_fit: true,
            fit_accepted: false,
            incumbent_best_folds: 0,
            folds: 5,
            incumbent_lower_bounds: vec![0.01, 0.02],
            tost_all: false,
        }
    }

    #[test]
    fn every_outcome_of_a_d_group_in_the_precedence_of_the_design() {
        let d = "acc1, 4 candidates";
        // No response and underpowered come first, whatever else holds.
        let all = DInputs {
            fit_accepted: true,
            incumbent_best_folds: 5,
            tost_all: true,
            ..inputs()
        };
        let o = d_outcome(
            &DInputs {
                response: false,
                power: false,
                power_fit: false,
                ..all.clone()
            },
            d,
        );
        assert_eq!(o, Outcome::NoResponse(d.into()));
        assert_eq!(o.label(), "none (no response: acc1, 4 candidates)");
        let o = d_outcome(
            &DInputs {
                power: false,
                power_fit: false,
                ..all.clone()
            },
            d,
        );
        assert_eq!(o.label(), "none (underpowered: acc1, 4 candidates)");
        // Fit beats incumbent confirmed and plateau.
        assert_eq!(d_outcome(&all, d).label(), "D (fit)");
        // Incumbent confirmed beats plateau.
        let inc = DInputs {
            incumbent_best_folds: 5,
            tost_all: true,
            ..inputs()
        };
        assert_eq!(d_outcome(&inc, d), Outcome::IncumbentConfirmed);
        assert_eq!(d_outcome(&inc, d).label(), "D (fit: incumbent confirmed)");
        // 4 of 5 folds is not confirmation; a lower bound that is not above 0 is not either.
        let four = DInputs {
            incumbent_best_folds: 4,
            ..inc.clone()
        };
        assert_eq!(d_outcome(&four, d), Outcome::Plateau);
        let weak = DInputs {
            incumbent_lower_bounds: vec![0.01, 0.0],
            ..inc.clone()
        };
        assert_eq!(d_outcome(&weak, d).label(), "D (plateau)");
        let none = DInputs {
            incumbent_lower_bounds: vec![],
            ..inc
        };
        assert_eq!(d_outcome(&none, d), Outcome::Plateau);
        // Otherwise swept, unstable.
        let o = d_outcome(&inputs(), d);
        assert_eq!(o, Outcome::SweptUnstable(d.into()));
        assert_eq!(o.label(), "none (swept, unstable: acc1, 4 candidates)");
    }

    // ---- make-folds ---------------------------------------------------------------------------

    fn mk_track(
        dataset: &str,
        cell: &str,
        group: &str,
        name: &str,
        split: &'static str,
    ) -> data::Track {
        data::Track {
            dataset: dataset.into(),
            cell: cell.into(),
            sub: None,
            audio: PathBuf::from(format!("/x/{dataset}/{name}.wav")),
            truth: data::Truth::None,
            drums: if cell.starts_with("asap") {
                data::Drums::No
            } else {
                data::Drums::Yes
            },
            split,
            group: format!("{dataset}:{group}"),
        }
    }

    /// 60 GTZAN-like tracks in 2 cells, 12 ASAP tracks in 4 pieces of 3, 6 corpus, 10 test.
    fn fold_tracks() -> Vec<data::Track> {
        let mut v = vec![];
        for i in 0..60 {
            let cell = if i % 2 == 0 {
                "gtzan/rock"
            } else {
                "gtzan/jazz"
            };
            v.push(mk_track(
                "gtzan",
                cell,
                &format!("g{i}"),
                &format!("g{i}"),
                "dev",
            ));
        }
        for p in 0..4 {
            for k in 0..3 {
                v.push(mk_track(
                    "asap",
                    "asap/piano-classical",
                    &format!("p{p}"),
                    &format!("p{p}_{k}"),
                    "dev",
                ));
            }
        }
        for i in 0..6 {
            v.push(mk_track(
                "corpus",
                "corpus/built",
                &format!("c{i}"),
                &format!("c{i}"),
                "dev",
            ));
        }
        for i in 0..10 {
            v.push(mk_track(
                "gtzan",
                "gtzan/rock",
                &format!("t{i}"),
                &format!("t{i}"),
                "test",
            ));
        }
        v
    }

    #[test]
    fn make_folds_is_deterministic_and_leaves_out_corpus_and_test() {
        let tracks = fold_tracks();
        let a = make_folds(&tracks, DEFAULT_FOLDS_SEED);
        assert_eq!(a, make_folds(&tracks, DEFAULT_FOLDS_SEED));
        assert_ne!(a, make_folds(&tracks, 1));
        assert_eq!(a.len(), OUTER_FOLDS);
        let all: Vec<&String> = a.iter().flatten().collect();
        assert_eq!(all.len(), 72);
        assert!(all.iter().all(|p| !p.contains("/corpus/")));
        assert!(all.iter().all(|p| !p.contains("/t")));
        let set: BTreeSet<&&String> = all.iter().collect();
        assert_eq!(set.len(), 72);
        for f in &a {
            let mut s = f.clone();
            s.sort();
            assert_eq!(&s, f);
        }
    }

    #[test]
    fn make_folds_never_splits_a_group_and_keeps_the_folds_balanced() {
        let tracks = fold_tracks();
        let folds = make_folds(&tracks, DEFAULT_FOLDS_SEED);
        let fold_of: BTreeMap<String, usize> = folds
            .iter()
            .enumerate()
            .flat_map(|(k, f)| f.iter().map(move |a| (a.clone(), k)))
            .collect();
        let mut group_fold: BTreeMap<&str, usize> = BTreeMap::new();
        for t in tracks
            .iter()
            .filter(|t| t.split == "dev" && t.dataset != "corpus")
        {
            let k = fold_of[&t.audio.display().to_string()];
            assert_eq!(
                *group_fold.entry(t.group.as_str()).or_insert(k),
                k,
                "{}",
                t.group
            );
        }
        let sizes: Vec<usize> = folds.iter().map(Vec::len).collect();
        let (lo, hi) = (sizes.iter().min().unwrap(), sizes.iter().max().unwrap());
        assert!(hi - lo <= 3, "{sizes:?}");
        // Each (cell, drum) stratum is spread: every fold has some of each gtzan cell.
        for cell in ["gtzan/rock", "gtzan/jazz"] {
            for f in &folds {
                assert!(f.iter().any(|a| {
                    tracks
                        .iter()
                        .any(|t| t.cell == cell && t.audio.display().to_string() == *a)
                }));
            }
        }
    }

    /// A track of `cell` with the drum tag `drums` in `group`.
    fn bal_track(cell: &str, drums: data::Drums, group: &str, name: &str) -> data::Track {
        data::Track {
            dataset: cell.split('/').next().unwrap().into(),
            cell: cell.into(),
            sub: None,
            audio: PathBuf::from(format!("/x/{name}.wav")),
            truth: data::Truth::None,
            drums,
            split: "dev",
            group: format!("g:{group}"),
        }
    }

    /// Tracks of `cell`: one group per entry of `sizes`.
    fn cell_groups(cell: &str, drums: data::Drums, sizes: &[usize]) -> Vec<data::Track> {
        let mut v = vec![];
        for (g, &n) in sizes.iter().enumerate() {
            for k in 0..n {
                v.push(bal_track(
                    cell,
                    drums,
                    &format!("{cell}#{g}"),
                    &format!("{}-{g}-{k}", cell.replace('/', "_")),
                ));
            }
        }
        v
    }

    #[test]
    fn make_folds_balances_every_cell_and_drum_label_within_the_biggest_group() {
        use data::Drums::{No, Unknown, Yes};
        let mut tracks = cell_groups(
            "ballroom/Tango",
            Yes,
            &[15, 5, 4, 3, 3, 2, 2, 1, 1, 1, 1, 1],
        );
        tracks.extend(cell_groups(
            "ballroom/Waltz",
            Yes,
            &[7, 6, 5, 4, 3, 2, 2, 1, 1, 1],
        ));
        tracks.extend(cell_groups("ballroom/Rumba-American", Yes, &[3, 2]));
        tracks.extend(cell_groups("asap/x", No, &[3; 8]));
        tracks.extend(cell_groups("gtzan/blues", Unknown, &[1; 40]));
        tracks.extend(cell_groups("gtzan/rock", Yes, &[1; 41]));
        // One album with tracks in two cells goes whole to one fold.
        tracks.push(bal_track("ballroom/Tango", Yes, "album", "album-0"));
        tracks.push(bal_track("ballroom/Waltz", Yes, "album", "album-1"));
        tracks.push(bal_track("ballroom/Waltz", Yes, "album", "album-2"));
        for seed in [DEFAULT_FOLDS_SEED, 1, 2, 3] {
            let folds = make_folds(&tracks, seed);
            let fold_of: BTreeMap<String, usize> = folds
                .iter()
                .enumerate()
                .flat_map(|(k, f)| f.iter().map(move |a| (a.clone(), k)))
                .collect();
            assert_eq!(fold_of.len(), tracks.len());
            // The tolerance, by category: the counts of the folds differ by at most the biggest
            // group that has tracks in the category (a group is never split), or by 2 where that is
            // less (cells of single tracks are dealt to within 2). The folds' sizes differ by at
            // most 2.
            let mut cats: BTreeMap<String, Vec<&data::Track>> = BTreeMap::new();
            for t in &tracks {
                cats.entry(format!("cell {}", t.cell)).or_default().push(t);
                cats.entry(format!("drum {}", t.drums.name()))
                    .or_default()
                    .push(t);
            }
            for (cat, ts) in &cats {
                let mut per_fold = [0usize; OUTER_FOLDS];
                let mut per_group: BTreeMap<&str, usize> = BTreeMap::new();
                for t in ts {
                    per_fold[fold_of[&t.audio.display().to_string()]] += 1;
                    *per_group.entry(t.group.as_str()).or_default() += 1;
                }
                let biggest = *per_group.values().max().unwrap();
                let spread = per_fold.iter().max().unwrap() - per_fold.iter().min().unwrap();
                assert!(
                    spread <= biggest.max(2),
                    "seed {seed}: {cat} {per_fold:?} differs by more than its biggest group ({biggest}) or 2"
                );
            }
            let sizes: Vec<usize> = folds.iter().map(Vec::len).collect();
            let spread = sizes.iter().max().unwrap() - sizes.iter().min().unwrap();
            assert!(spread <= 4, "seed {seed}: {sizes:?}");
        }
    }

    #[test]
    fn the_committed_folds_file_is_the_pinned_one_and_balanced() {
        use sha2::{Digest, Sha256};
        let bytes = fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/P5-FOLDS.json")).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), FOLDS_SHA256);
        let doc: Value = serde_json::from_slice(&bytes).unwrap();
        let folds: Vec<Vec<String>> = serde_json::from_value(doc["folds"].clone()).unwrap();
        assert_eq!(doc["hash"].as_str(), Some(folds_hash(&folds).as_str()));
        assert_eq!(doc["seed"].as_u64(), Some(DEFAULT_FOLDS_SEED));
        // The sizes, and the cells and drum labels: no fold is more than one track off in the folds'
        // sizes, in a drum label, or in a cell of single-track groups (the big-group cells are
        // bounded by their biggest group: P5-PARAMS.md, section Folds).
        let spread = |v: &Value| -> usize {
            let a: Vec<u64> = serde_json::from_value(v.clone()).unwrap();
            (a.iter().max().unwrap() - a.iter().min().unwrap()) as usize
        };
        assert!(spread(&doc["counts"]["fold"]) <= 1);
        for (label, v) in doc["counts"]["by_drum"].as_object().unwrap() {
            assert!(spread(v) <= 1, "drum {label}");
        }
        for cell in [
            "gtzan/blues",
            "gtzan/rock",
            "ballroom/Rumba-Misc",
            "smd/piano-onsets",
        ] {
            assert!(spread(&doc["counts"]["by_cell"][cell]) <= 1, "{cell}");
        }
    }

    #[test]
    fn the_folds_document_reads_back_through_the_checks() {
        let tracks = fold_tracks();
        let doc = folds_document(&tracks, DEFAULT_FOLDS_SEED);
        assert_eq!(doc["seed"].as_u64(), Some(DEFAULT_FOLDS_SEED));
        assert_eq!(doc["counts"]["fold"].as_array().unwrap().len(), 5);
        assert_eq!(
            doc["counts"]["by_cell"]["gtzan/rock"]
                .as_array()
                .unwrap()
                .len(),
            5
        );
        assert_eq!(doc["counts"]["by_drum"]["no"].as_array().unwrap().len(), 5);
        assert_eq!(doc["excluded_corpus"].as_array().unwrap().len(), 6);
        let pinned_in: Vec<(String, String)> = tracks
            .iter()
            .filter(|t| t.split == "dev")
            .map(|t| (t.audio.display().to_string(), t.group.clone()))
            .collect();
        let refs: Vec<(&str, &str)> = pinned_in
            .iter()
            .map(|(a, g)| (a.as_str(), g.as_str()))
            .collect();
        let pinned = guard::Pinned::of_dev_tracks_in_groups(&refs);
        let f = parse_folds(&doc, &pinned, guard::SPLIT_SHA256, guard::MANIFEST_SHA256).unwrap();
        assert_eq!(f.hash, doc["hash"].as_str().unwrap());
        assert_eq!(f.folds.iter().map(Vec::len).sum::<usize>(), 72);
    }

    // ---- R2: admission, power, eligibility, Youden, plan_eval and the guard -------------------

    #[test]
    fn a_candidate_admitted_only_with_the_fold_mixed_in_is_not_admitted_inside_the_fold() {
        let o = objective_named("beat_f").unwrap();
        let cur = p5_rows("beat_f", |_| 0.5);
        // Fold 0 (tracks i % 5 == 0) gains 0.3 on every track; the rest gain +0.1 or -0.08 by
        // parity: better than CUR on average (+0.01) but with a 95 % interval that holds 0.
        let cand = p5_rows("beat_f", |i| {
            0.5 + if i % 5 == 0 {
                0.3
            } else if i % 2 == 0 {
                0.1
            } else {
                -0.08
            }
        });
        let (recs, _) = recs_of(&o, &[&cur, &cand]);
        let boot = |folds: &[usize]| {
            group_bootstrap(
                &gitems(&recs, &inner_pairs(&o, &recs, folds, 1)),
                o.dir,
                7,
                "k",
                400,
            )
            .unwrap()
        };
        let train0 = [1, 2, 3, 4];
        let inside = boot(&train0);
        assert!(inside.point > 0.0 && inside.lo <= 0.0, "{inside:?}");
        // Without the admission, the best value on the training folds would pick the candidate.
        assert!(
            better(
                o.dir,
                inner_value(&o, &recs, &train0, 1).unwrap(),
                inner_value(&o, &recs, &train0, 0).unwrap()
            ),
            "the trap needs the candidate to look better on the training folds"
        );
        // With fold 0 mixed in the interval excludes 0.
        assert!(boot(&[0, 1, 2, 3, 4]).lo > 0.0);
        let n = nested_select(&o, &recs, 2, 7, "k", 400);
        // Fold 0 does not admit it; the other four folds (which hold fold 0) do.
        assert_eq!(n.chosen, vec![0, 1, 1, 1, 1]);
        assert_eq!(n.final_choice, 1);
    }

    #[test]
    fn an_incumbent_that_wins_every_fold_against_a_noisy_candidate_is_underpowered_not_a_plateau() {
        let o = objective_named("beat_f").unwrap();
        let cur = p5_rows("beat_f", |_| 0.5);
        // The candidate is +0.2 and -0.2 by parity: no gain, and a wide interval.
        let noisy = p5_rows("beat_f", |i| if i % 2 == 0 { 0.7 } else { 0.3 });
        let (recs, _) = recs_of(&o, &[&cur, &noisy]);
        let n = nested_select(&o, &recs, 2, 7, "k", 300);
        assert_eq!(n.chosen, vec![0; 5]);
        assert_eq!(n.final_choice, 0);
        // The old reading of the power: the choices' gain is 0 on every draw, so its half-width is
        // 0 and "powered" held whatever the candidates were.
        let old = n.oof.as_ref().unwrap();
        assert_eq!((old.lo90, old.hi90), (0.0, 0.0));
        assert!(power((old.lo90, old.hi90), delta_for("beat_f")));
        let f = nested_facts(&o, &recs, &n, &["noisy".to_string()], 7, 300, None);
        assert!(f.responds);
        assert!(!f.powered, "{:?}", f.boots);
        assert!(
            matches!(f.outcome, Outcome::Underpowered(_)),
            "{:?}",
            f.outcome
        );
        assert_ne!(f.outcome, Outcome::Plateau);
    }

    fn boot_with(hi: f64) -> Boot {
        Boot {
            run: 0.0,
            cur: 0.0,
            point: 0.0,
            lo: -hi,
            hi,
            lo90: -hi,
            hi90: hi,
            diffs: vec![],
            cells: 1,
            groups: 1,
            tracks: 1,
        }
    }

    fn nested_of(chosen: Vec<usize>, final_choice: usize, oof: bool) -> Nested {
        Nested {
            chosen,
            final_choice,
            oof: oof.then(|| boot_with(0.1)),
            deltas: vec![],
            cur_best_folds: 0,
        }
    }

    #[test]
    fn the_decision_and_the_report_share_one_eligibility_rule() {
        // Four of five folds is enough, three is not, another final choice is not, and no
        // out-of-fold estimate is never replaced by anything.
        assert!(nested_eligibility(&nested_of(vec![1, 1, 1, 1, 0], 1, true), 1, "x").is_ok());
        let e = nested_eligibility(&nested_of(vec![1, 1, 1, 0, 0], 1, true), 1, "x").unwrap_err();
        assert!(e.contains("3 of 5"), "{e}");
        let e = nested_eligibility(&nested_of(vec![2; 5], 2, true), 1, "run two").unwrap_err();
        assert!(e.contains("run two"), "{e}");
        let e = nested_eligibility(&nested_of(vec![1; 5], 1, false), 1, "x").unwrap_err();
        assert!(e.contains("no out-of-fold estimate"), "{e}");
        // The report's "fit" outcome follows the same rule: the same group, once with the choice
        // made by 4 folds and once by 3.
        let o = objective_named("beat_f").unwrap();
        let cur = p5_rows("beat_f", |_| 0.5);
        let good = p5_rows("beat_f", |_| 0.6);
        let (recs, _) = recs_of(&o, &[&cur, &good]);
        let labels = ["good".to_string()];
        let fit = |chosen: Vec<usize>| {
            let n = nested_of(chosen, 1, true);
            nested_facts(&o, &recs, &n, &labels, 7, 100, Some(0)).outcome
        };
        assert_eq!(fit(vec![1, 1, 1, 1, 0]), Outcome::Fit);
        assert_ne!(fit(vec![1, 1, 1, 0, 0]), Outcome::Fit);
    }

    #[test]
    fn a_stable_winner_beside_a_wide_noisy_neighbour_is_not_accepted() {
        // Candidate 1 gains +0.05 on every track; candidate 2 is +0.3 / -0.3 by parity (no gain,
        // a wide interval). The nested selection picks candidate 1 in every fold, and `decide`
        // alone would accept it; the group is underpowered, so the command must not.
        let o = objective_named("beat_f").unwrap();
        let cur = p5_rows("beat_f", |_| 0.5);
        let win = p5_rows("beat_f", |_| 0.55);
        let noisy = p5_rows("beat_f", |i| if i % 2 == 0 { 0.8 } else { 0.2 });
        let (recs, _) = recs_of(&o, &[&cur, &win, &noisy]);
        let labels = ["win".to_string(), "noisy".to_string()];
        let n = nested_select(&o, &recs, 3, 7, "k", 300);
        assert_eq!(n.final_choice, 1, "{:?}", n.chosen);
        let c = |l: &str, p: f64| cand(l, interval(p, 0.004, 0.06), true, true);
        let before = decide(
            "p",
            &[c("win", 0.05), c("noisy", 0.0)],
            Rung::Three,
            MIN_GAIN,
        );
        assert_eq!(before.accepted, Some(0), "{}", before.line);
        let after =
            gate_on_preconditions(before, "p", &o, &recs, &n, &labels, 7, 300, PowerMode::All);
        assert!(after.accepted.is_none(), "{}", after.line);
        assert!(
            after.line.contains("REJECT") && after.line.contains("underpowered"),
            "{}",
            after.line
        );
        // With only the stable winner the group is powered and the acceptance stands.
        let (recs1, _) = recs_of(&o, &[&cur, &win]);
        let n1 = nested_select(&o, &recs1, 2, 7, "k", 300);
        let ok = decide("p", &[c("win", 0.05)], Rung::Three, MIN_GAIN);
        let kept = gate_on_preconditions(
            ok,
            "p",
            &o,
            &recs1,
            &n1,
            &labels[..1],
            7,
            300,
            PowerMode::All,
        );
        assert_eq!(kept.accepted, Some(0), "{}", kept.line);
    }

    #[test]
    fn a_failed_bootstrap_is_minus_infinity_never_skipped() {
        let b = incumbent_lower_bounds(&[None, Some(boot_with(-0.01)), None]);
        assert_eq!(b, vec![f64::NEG_INFINITY, 0.01, f64::NEG_INFINITY]);
        // A run of ECE bins that are all empty has no ECE: its bootstrap fails, so it is neither
        // powered nor equivalent, and the incumbent is not confirmed over it.
        let o = objective_named("meter_ece").unwrap();
        let mk = |n: f64, hit: f64| -> Vec<Value> {
            (0..50)
                .map(|i| {
                    let mut b = vec![vec![0.0, 0.0, 0.0]; ECE_BINS];
                    b[9] = vec![n, 0.9 * n, hit];
                    let mut r = row(&format!("/d/t{i}.wav"), "gtzan/x", &[]);
                    r["dataset"] = json!("gtzan");
                    r["meter_ece_bins"] = json!(b);
                    r
                })
                .collect()
        };
        let (cur, empty) = (mk(10.0, 9.0), mk(0.0, 0.0));
        let (recs, _) = recs_of(&o, &[&cur, &empty]);
        let n = nested_select(&o, &recs, 2, 7, "k", 100);
        let f = nested_facts(&o, &recs, &n, &["empty".to_string()], 7, 100, None);
        assert!(f.boots[0].is_none());
        assert!(!f.powered && !f.tost[0]);
    }

    #[test]
    fn the_youden_screening_reads_held_out_predictions_at_the_training_threshold() {
        let o = objective_named("youden_usable_grid").unwrap();
        // The run's pulse is noise unrelated to the label; CUR's is constant (J = 0). Fitted and
        // scored on the same tracks, the best threshold of the noise has a J well above 0.
        let noise = |i: usize| ((i * 7919 + 13) % 101) as f64 / 101.0;
        let mk = |score: &dyn Fn(usize) -> f64| -> Vec<Value> {
            (0..50)
                .map(|i| {
                    let mut r = row(
                        &format!("/d/t{i}.wav"),
                        "gtzan/x",
                        &[
                            ("beat_f", 0.9),
                            ("usable_grid", f64::from((i * 31 + 7) % 11 < 5)),
                            ("pulse", score(i)),
                        ],
                    );
                    r["dataset"] = json!("gtzan");
                    r
                })
                .collect()
        };
        let cur = mk(&|_| 0.5);
        let run = mk(&noise);
        let (recs, _) = recs_of(&o, &[&cur, &run]);
        let pairs: Vec<(bool, f64)> = recs
            .iter()
            .map(|r| match r.sides[1] {
                Side::Y { label, score } => (label, score),
                _ => unreachable!(),
            })
            .collect();
        let in_sample = youden_max(&pairs).unwrap().0;
        assert!(in_sample > 0.2, "{in_sample}");
        let n = nested_select(&o, &recs, 2, 7, "k", 200);
        let f = nested_facts(&o, &recs, &n, &["noise".to_string()], 7, 200, None);
        let b = f.boots[0].as_ref().unwrap();
        // The screened gain is the held-out one (the TOST and the incumbent's bound read it): it is
        // the pooled out-of-fold J, far below the in-sample one.
        let direct = oof_boot(
            &o,
            &recs,
            1,
            7,
            "select/youden_usable_grid/screen/noise",
            200,
        )
        .unwrap();
        assert_eq!((b.point, b.lo, b.hi), (direct.point, direct.lo, direct.hi));
        assert!(b.point < in_sample - 0.15, "{} vs {in_sample}", b.point);
    }

    // ---- the command: the guard and the plan_eval calls --------------------------------------

    struct Fixture {
        dir: PathBuf,
        args: Vec<String>,
        log: PathBuf,
    }

    fn rows_of(shift: f64) -> Vec<Value> {
        (0..6)
            .map(|i| {
                let mut r = row(
                    &format!("/d/t{i}.wav"),
                    "gtzan/x",
                    &[("beat_f", 0.5 + 0.01 * i as f64 + shift)],
                );
                r["dataset"] = json!("gtzan");
                r["drums"] = json!("no");
                r
            })
            .collect()
    }

    /// A run folder: rows, the pinned identity, and one chart per track (`moved` shifts the beats).
    fn run_folder(dir: &Path, rows: &[Value], moved: bool) {
        write_rows(dir, rows);
        fs::write(
            dir.join("run_meta.json"),
            json!({"split": "dev", "split_sha256": guard::SPLIT_SHA256, "manifest_sha256": guard::MANIFEST_SHA256})
                .to_string(),
        )
        .unwrap();
        fs::create_dir_all(dir.join("charts")).unwrap();
        for r in rows {
            let audio = str_field(r, "audio");
            let t = if moved { 1.5 } else { 1.0 };
            fs::write(
                dir.join("charts").join(format!("{}.json", hash_of(audio))),
                json!({"beats": [{"t": t}]}).to_string(),
            )
            .unwrap();
        }
    }

    /// A `plan_eval` that checks the arguments it is given, as the real one's guard needs them, and
    /// logs each call: `plan_eval --tracks .. --out DIR` makes `DIR/plan.jsonl`.
    fn fake_plan_eval(dir: &Path, split_file: &Path, manifest: &Path) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let log = dir.join("plan-eval.log");
        let script = dir.join("fake_plan_eval.sh");
        let text = format!(
            r#"#!/bin/sh
echo "$@" >> '{log}'
has() {{ # has FLAG VALUE: the flag is followed by the value
  prev=''
  for a in "$@"; do
    if [ "$prev" = "$FLAG" ] && [ "$a" = "$VALUE" ]; then return 0; fi
    prev="$a"
  done
  return 1
}}
if [ "$1" = compare ]; then
  FLAG=--split VALUE=dev has "$@" || {{ echo "compare without --split dev" >&2; exit 2; }}
  exit 0
fi
FLAG=--split VALUE=dev has "$@" || {{ echo "no --split dev" >&2; exit 2; }}
FLAG=--split-file VALUE='{split}' has "$@" || {{ echo "no --split-file" >&2; exit 2; }}
FLAG=--manifest VALUE='{manifest}' has "$@" || {{ echo "no --manifest" >&2; exit 2; }}
out=''
prev=''
for a in "$@"; do
  if [ "$prev" = --out ]; then out="$a"; fi
  prev="$a"
done
[ -n "$out" ] || {{ echo "no --out" >&2; exit 2; }}
mkdir -p "$out"
echo '{{}}' > "$out/plan.jsonl"
"#,
            log = log.display(),
            split = split_file.display(),
            manifest = manifest.display(),
        );
        fs::write(&script, text).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        (script, log)
    }

    fn fixture(name: &str) -> Fixture {
        let dir = std::env::temp_dir().join(format!("select-cli-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (base, cur, run) = (rows_of(0.0), rows_of(0.0), rows_of(0.01));
        run_folder(&dir.join("base"), &base, false);
        run_folder(&dir.join("cur"), &cur, false);
        run_folder(&dir.join("run"), &run, true);
        let audios: Vec<String> = base
            .iter()
            .map(|r| str_field(r, "audio").to_string())
            .collect();
        let refs: Vec<&str> = audios.iter().map(String::as_str).collect();
        // The outer folds of the six tracks: one fold each, the last two in the fifth. The pin of
        // the folds file is its own hash, as `FOLDS_SHA256` is the real file's.
        let folds: Vec<Vec<String>> = (0..OUTER_FOLDS)
            .map(|k| {
                audios
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| (*i).min(OUTER_FOLDS - 1) == k)
                    .map(|(_, a)| a.clone())
                    .collect()
            })
            .collect();
        let folds_doc = json!({
            "seed": DEFAULT_FOLDS_SEED,
            "split_sha256": guard::SPLIT_SHA256,
            "manifest_sha256": guard::MANIFEST_SHA256,
            "folds": folds,
            "excluded_corpus": [],
            "hash": folds_hash(&folds),
        })
        .to_string();
        let folds_file = dir.join("P5-FOLDS.json");
        fs::write(&folds_file, &folds_doc).unwrap();
        let folds_pin = {
            use sha2::{Digest, Sha256};
            format!("{:x}", Sha256::digest(folds_doc.as_bytes()))
        };
        STAND_IN.with(|s| {
            *s.borrow_mut() = Some((guard::Pinned::of_dev_tracks(&refs), folds_pin));
        });
        let (split_file, manifest) = (dir.join("split.json"), dir.join("manifest.json"));
        let (script, log) = fake_plan_eval(&dir, &split_file, &manifest);
        let a = |x: &str| x.to_string();
        let args = vec![
            dir.join("base").display().to_string(),
            dir.join("cur").display().to_string(),
            dir.join("run").display().to_string(),
            a("--objective"),
            a("beat_f"),
            a("--rung"),
            a("1"),
            a("--split"),
            a("dev"),
            a("--split-file"),
            split_file.display().to_string(),
            a("--manifest"),
            manifest.display().to_string(),
            a("--table-dir"),
            dir.join("tables").display().to_string(),
            a("--plan-eval"),
            script.display().to_string(),
            a("--folds"),
            folds_file.display().to_string(),
        ];
        Fixture { dir, args, log }
    }

    fn calls(f: &Fixture) -> Vec<String> {
        fs::read_to_string(&f.log)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn select_calls_plan_eval_with_the_split_and_files_with_and_without_the_cache() {
        let f = fixture("plan");
        // No plan folders yet: plan_eval makes one for BASE, CUR and RUN (with the split, the split
        // file and the manifest), then compares CUR -> RUN and BASE -> RUN (with the split).
        assert!(run(&f.args).unwrap(), "the candidate is accepted");
        let first = calls(&f);
        assert_eq!(first.len(), 5, "{first:#?}");
        let made: Vec<&String> = first.iter().filter(|c| !c.starts_with("compare")).collect();
        assert_eq!(made.len(), 3, "{first:#?}");
        assert!(made.iter().all(|c| c.contains("--split dev")
            && c.contains("--split-file ")
            && c.contains("--manifest ")));
        let compares: Vec<&String> = first.iter().filter(|c| c.starts_with("compare")).collect();
        assert_eq!(compares.len(), 2);
        assert!(compares.iter().all(|c| c.contains("--split dev")));
        // With the cache (the plan folders are there now): only the two compares are made.
        let _ = fs::remove_file(&f.log);
        assert!(run(&f.args).unwrap());
        let second = calls(&f);
        assert_eq!(second.len(), 2, "{second:#?}");
        assert!(
            second
                .iter()
                .all(|c| c.starts_with("compare") && c.contains("--split dev"))
        );
        // A plan_eval that is not given the arguments fails the gate: the candidate is refused.
        // (The fake exits 2 on a compare without --split dev; here it is the generation that lacks
        // its flags, checked by dropping the cache and the manifest from the fake's expectation.)
        let _ = fs::remove_dir_all(f.dir.join("cur").join("plan"));
        let broken = fs::read_to_string(f.dir.join("fake_plan_eval.sh"))
            .unwrap()
            .replace("--split-file VALUE=", "--split-file VALUE=/nowhere/");
        fs::write(f.dir.join("fake_plan_eval.sh"), broken).unwrap();
        assert!(
            !run(&f.args).unwrap(),
            "a plan_eval that fails blocks the candidate"
        );
        let _ = fs::remove_dir_all(&f.dir);
    }

    #[test]
    fn select_needs_the_outer_folds_for_every_objective() {
        let f = fixture("folds");
        let mut args = f.args.clone();
        let i = args.iter().position(|a| a == "--folds").unwrap();
        args.drain(i..i + 2);
        let at = args.iter().position(|a| a == "--objective").unwrap() + 1;
        for o in OBJECTIVES {
            args[at] = o.name.to_string();
            let e = run(&args).unwrap_err().to_string();
            assert!(e.contains("needs --folds"), "{}: {e}", o.name);
        }
        let _ = fs::remove_dir_all(&f.dir);
    }

    #[test]
    fn select_needs_split_dev_the_split_file_and_the_manifest_always() {
        let f = fixture("flags");
        let without = |flag: &str| -> Vec<String> {
            let i = f.args.iter().position(|a| a == flag).unwrap();
            let mut v = f.args.clone();
            v.drain(i..i + 2);
            v
        };
        for (flag, what) in [
            ("--split", "--split dev"),
            ("--split-file", "--split-file"),
            ("--manifest", "--manifest"),
        ] {
            let e = run(&without(flag)).unwrap_err().to_string();
            assert!(e.contains(what), "{flag}: {e}");
        }
        let mut v = f.args.clone();
        let i = v.iter().position(|a| a == "--split").unwrap();
        v[i + 1] = "test".into();
        assert!(run(&v).unwrap_err().to_string().contains("refused"));
        let _ = fs::remove_dir_all(&f.dir);
    }

    #[test]
    fn select_checks_the_rows_and_the_identity_of_base_cur_and_every_run() {
        let f = fixture("guard");
        let dup = |name: &str| {
            let dir = f.dir.join(name);
            let mut rows = read_rows(&dir.join("tracks.jsonl")).unwrap();
            rows.push(rows[0].clone());
            write_rows(&dir, &rows);
        };
        for name in ["base", "cur", "run"] {
            dup(name);
            let e = format!("{:#}", run(&f.args).unwrap_err());
            assert!(e.contains("two rows"), "{name}: {e}");
            let rows = read_rows(&f.dir.join(name).join("tracks.jsonl")).unwrap();
            write_rows(&f.dir.join(name), &rows[..rows.len() - 1]);
        }
        // A row that is not a dev track of the split.
        let dir = f.dir.join("run");
        let mut rows = read_rows(&dir.join("tracks.jsonl")).unwrap();
        rows.push(row("/d/stray.wav", "gtzan/x", &[("beat_f", 0.5)]));
        write_rows(&dir, &rows);
        let e = format!("{:#}", run(&f.args).unwrap_err());
        assert!(e.contains("not in the pinned split"), "{e}");
        rows.pop();
        write_rows(&dir, &rows);
        // No identity, and another one.
        for name in ["base", "cur", "run"] {
            let meta = f.dir.join(name).join("run_meta.json");
            let keep = fs::read_to_string(&meta).unwrap();
            fs::remove_file(&meta).unwrap();
            let e = format!("{:#}", run(&f.args).unwrap_err());
            assert!(e.contains("no identity"), "{name}: {e}");
            fs::write(&meta, keep.replace(guard::SPLIT_SHA256, "0")).unwrap();
            let e = format!("{:#}", run(&f.args).unwrap_err());
            assert!(e.contains("another split_sha256"), "{name}: {e}");
            fs::write(&meta, keep).unwrap();
        }
        // Untouched, it runs.
        assert!(run(&f.args).is_ok());
        let _ = fs::remove_dir_all(&f.dir);
    }

    #[test]
    fn the_folds_file_must_be_the_pinned_one() {
        use sha2::{Digest, Sha256};
        let dir = std::env::temp_dir().join(format!("select-folds-pin-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("P5-FOLDS.json");
        let mut doc = p5_doc();
        doc["split_sha256"] = json!(guard::SPLIT_SHA256);
        doc["manifest_sha256"] = json!(guard::MANIFEST_SHA256);
        let bytes = serde_json::to_vec_pretty(&doc).unwrap();
        fs::write(&path, &bytes).unwrap();
        let pin = format!("{:x}", Sha256::digest(&bytes));
        assert!(load_folds(&path, &p5_pinned(), &pin).is_ok());
        let e = load_folds(&path, &p5_pinned(), "0")
            .unwrap_err()
            .to_string();
        assert!(e.contains("not the pinned folds file"), "{e}");
        // One changed byte is another file, even if it still parses.
        fs::write(&path, [bytes.as_slice(), b"\n"].concat()).unwrap();
        assert!(load_folds(&path, &p5_pinned(), &pin).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    // ---- Wave B: `--power fit-oof`, `--reps`, `--export-oof` ---------------------------------------

    /// The inputs of a fit whose estimate is powered, beside a grid that is not.
    fn fit_inputs(power: bool, power_fit: bool) -> DInputs {
        DInputs {
            fit_accepted: true,
            power,
            power_fit,
            incumbent_best_folds: 5,
            tost_all: true,
            ..inputs()
        }
    }

    #[test]
    fn an_accepted_fit_stands_or_falls_on_its_own_power() {
        let d = "acc1, 4 candidates";
        // (a) The grid is not powered (a noisy bad point), the estimate is: a fit.
        assert_eq!(d_outcome(&fit_inputs(false, true), d), Outcome::Fit);
        // (b) The grid is powered and the estimate is not: underpowered, never `SweptUnstable`
        // (and not the incumbent, nor a plateau, which the same facts would otherwise give).
        let o = d_outcome(&fit_inputs(true, false), d);
        assert_eq!(o, Outcome::Underpowered(d.into()));
        // Neither is powered: underpowered.
        assert_eq!(
            d_outcome(&fit_inputs(false, false), d),
            Outcome::Underpowered(d.into())
        );
        // Both: a fit.
        assert_eq!(d_outcome(&fit_inputs(true, true), d), Outcome::Fit);
        // No response comes first, whatever the power.
        let none = DInputs {
            response: false,
            ..fit_inputs(true, true)
        };
        assert_eq!(d_outcome(&none, d), Outcome::NoResponse(d.into()));
    }

    #[test]
    fn plateau_and_the_confirmed_incumbent_still_ask_every_run_to_be_powered() {
        let d = "acc1, 4 candidates";
        let not_fit = |power: bool, power_fit: bool, folds: usize| DInputs {
            fit_accepted: false,
            power,
            power_fit,
            incumbent_best_folds: folds,
            tost_all: true,
            ..inputs()
        };
        // The estimate of a fit being powered does not power a plateau or a confirmation.
        assert_eq!(
            d_outcome(&not_fit(false, true, 5), d),
            Outcome::Underpowered(d.into())
        );
        assert_eq!(
            d_outcome(&not_fit(false, true, 3), d),
            Outcome::Underpowered(d.into())
        );
        // With every run powered they stand.
        assert_eq!(
            d_outcome(&not_fit(true, false, 5), d),
            Outcome::IncumbentConfirmed
        );
        assert_eq!(d_outcome(&not_fit(true, false, 3), d), Outcome::Plateau);
    }

    #[test]
    fn a_bad_noisy_grid_point_does_not_stop_the_stable_winner_from_being_a_fit() {
        // Candidate 1 gains +0.05 on every track; candidate 2 is +0.3 / -0.3 by parity (a wide
        // interval). Judged on every run (P5) the group is underpowered; judged on the estimate of
        // the winner (Wave B) it is a fit.
        let o = objective_named("beat_f").unwrap();
        let cur = p5_rows("beat_f", |_| 0.5);
        let win = p5_rows("beat_f", |_| 0.55);
        let noisy = p5_rows("beat_f", |i| if i % 2 == 0 { 0.8 } else { 0.2 });
        let (recs, _) = recs_of(&o, &[&cur, &win, &noisy]);
        let labels = ["win".to_string(), "noisy".to_string()];
        let n = nested_select(&o, &recs, 3, 7, "k", 300);
        assert_eq!(n.final_choice, 1, "{:?}", n.chosen);
        let all = nested_facts_with(&o, &recs, &n, &labels, 7, 300, Some(0), PowerMode::All);
        let fit = nested_facts_with(&o, &recs, &n, &labels, 7, 300, Some(0), PowerMode::FitOof);
        // The facts are the same; only the reading of them differs.
        assert!(!all.powered && !fit.powered);
        assert!(all.powered_fit && fit.powered_fit);
        assert!(
            matches!(all.outcome, Outcome::Underpowered(_)),
            "{:?}",
            all.outcome
        );
        assert_eq!(fit.outcome, Outcome::Fit);
        // `nested_facts` is `--power all`.
        let plain = nested_facts(&o, &recs, &n, &labels, 7, 300, Some(0));
        assert_eq!(plain.outcome, all.outcome);
        // The decision: rejected by default, kept with `--power fit-oof`.
        let c = |l: &str, p: f64| cand(l, interval(p, 0.004, 0.06), true, true);
        let accepted = || {
            decide(
                "p",
                &[c("win", 0.05), c("noisy", 0.0)],
                Rung::Three,
                MIN_GAIN,
            )
        };
        let before = accepted();
        assert_eq!(before.accepted, Some(0));
        let strict =
            gate_on_preconditions(before, "p", &o, &recs, &n, &labels, 7, 300, PowerMode::All);
        assert!(strict.accepted.is_none(), "{}", strict.line);
        let wave_b = gate_on_preconditions(
            accepted(),
            "p",
            &o,
            &recs,
            &n,
            &labels,
            7,
            300,
            PowerMode::FitOof,
        );
        assert_eq!(wave_b.accepted, Some(0), "{}", wave_b.line);
    }

    #[test]
    fn the_wave_b_switches_parse_and_default_to_the_p5_run() {
        let f = fixture("wave-b-args");
        let a = parse(&f.args).unwrap();
        assert_eq!(a.power, PowerMode::All);
        assert_eq!(a.reps, P5_BOOTSTRAP_REPS);
        assert!(a.export_oof.is_none());
        let mut more = f.args.clone();
        more.extend(
            [
                "--power",
                "fit-oof",
                "--reps",
                "10000",
                "--export-oof",
                "x.json",
            ]
            .map(String::from),
        );
        let a = parse(&more).unwrap();
        assert_eq!(a.power, PowerMode::FitOof);
        assert_eq!(a.reps, 10_000);
        assert_eq!(a.export_oof, Some(PathBuf::from("x.json")));
        for bad in [["--power", "some"], ["--reps", "0"], ["--reps", "x"]] {
            let mut args = f.args.clone();
            args.extend(bad.map(String::from));
            assert!(parse(&args).is_err(), "{bad:?}");
        }
        // The export needs the nested block it exports.
        let mut args: Vec<String> = f.args.clone();
        let at = args.iter().position(|a| a == "--folds").unwrap();
        args.drain(at..at + 2);
        args.extend(["--export-oof", "x.json"].map(String::from));
        assert!(parse(&args).unwrap_err().to_string().contains("--folds"));
        let _ = fs::remove_dir_all(&f.dir);
    }

    #[test]
    fn the_export_has_the_estimate_its_bounds_and_every_draw() {
        let f = fixture("wave-b-export");
        let out = f.dir.join("oof.json");
        let mut args = f.args.clone();
        args.extend(
            [
                "--reps",
                "64",
                "--power",
                "fit-oof",
                "--param",
                "compression",
            ]
            .map(String::from),
        );
        args.extend(["--export-oof".to_string(), out.display().to_string()]);
        run(&args).unwrap();
        let doc: Value = serde_json::from_slice(&fs::read(&out).unwrap()).unwrap();
        for key in [
            "factor",
            "objective",
            "final_choice",
            "folds_choosing",
            "lo95",
            "hi95",
            "lo90",
            "hi90",
            "draws",
            "outcome",
        ] {
            assert!(doc.get(key).is_some(), "{key} is in the export: {doc}");
        }
        assert_eq!(doc["factor"], "compression");
        assert_eq!(doc["objective"], "beat_f");
        let draws = doc["draws"].as_array().unwrap();
        assert_eq!(draws.len(), 64, "one gain per draw (--reps)");
        let ds: Vec<f64> = draws.iter().map(|d| d.as_f64().unwrap()).collect();
        assert!(ds.windows(2).all(|w| w[0] <= w[1]), "sorted");
        // The bounds are points of the draws, at the places the 95 % and 90 % intervals take them.
        let at = |q: f64| ds[((q * (ds.len() - 1) as f64).round() as usize).min(ds.len() - 1)];
        assert_eq!(doc["lo95"].as_f64().unwrap(), at(0.025));
        assert_eq!(doc["hi95"].as_f64().unwrap(), at(0.975));
        assert_eq!(doc["lo90"].as_f64().unwrap(), at(0.05));
        assert_eq!(doc["hi90"].as_f64().unwrap(), at(0.95));
        // The same run twice gives the same bytes (the seed is the folds file's).
        let first = fs::read(&out).unwrap();
        run(&args).unwrap();
        assert_eq!(first, fs::read(&out).unwrap());
        let _ = fs::remove_dir_all(&f.dir);
    }
}
