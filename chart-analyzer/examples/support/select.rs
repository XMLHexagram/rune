//! `eval select BASE CUR RUN...`: the decision rule of the stage P design (R2-2) for the runs of one
//! parameter (or one joint grid, which counts as one decision).
//!
//! ```text
//! eval select BASE CUR RUN... --objective NAME [--rung 1|3] [--min-gain 0.002]
//!             [--constraint same_beat_presence]... [--param NAME] [--table-dir DIR]
//!             [--waive TEXT]... [--plan-eval BIN [--manifest FILE] [--plan-when beats|always]]
//!             [--subset dev] [--out FILE]
//! ```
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

use anyhow::{Context, Result, bail};
use serde_json::Value;

use super::compare::{self, Options, gating_cell};
use super::metrics::{self, Bin, ECE_BINS};
use super::{BOOTSTRAP_REPS, data, field, hash_of, read_rows, row_bins, str_field};

/// Where the per-parameter tables go unless `--table-dir` says otherwise.
pub const DEFAULT_TABLE_DIR: &str = "/Volumes/SSD2T2/tmp/stageP/tables";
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
}

#[derive(Clone, Copy, Debug)]
pub struct Objective {
    pub name: &'static str,
    pub kind: Kind,
    pub dir: Dir,
    pub what: &'static str,
}

pub const OBJECTIVES: [Objective; 7] = [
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
}

/// The statistic of one cell over its tracks: the mean of the numbers, or the ECE of the summed bins.
fn cell_stat(sides: &[Side]) -> Option<f64> {
    match sides.first()? {
        Side::V(_) => {
            let v: Vec<f64> = sides
                .iter()
                .filter_map(|s| match s {
                    Side::V(x) => Some(*x),
                    Side::B(_) => None,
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
    }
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
            if r.get("error").is_some() || (subset != "all" && str_field(r, "split") != subset) {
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
    manifest: PathBuf,
    plan_always: bool,
    subset: String,
    out: Option<PathBuf>,
}

fn parse(args: &[String]) -> Result<Args> {
    let mut a = Args {
        dirs: vec![],
        objective: String::new(),
        rung: Rung::Three,
        min_gain: MIN_GAIN,
        constraints: vec![],
        param: None,
        table_dir: DEFAULT_TABLE_DIR.into(),
        waive: vec![],
        plan_eval: None,
        manifest: "/Volumes/SSD2T2/rune-eval-data/manifest.json".into(),
        plan_always: false,
        subset: "dev".into(),
        out: None,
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
            "--manifest" => a.manifest = val("a file")?.into(),
            "--plan-when" => {
                a.plan_always = match val("beats or always")?.as_str() {
                    "beats" => false,
                    "always" => true,
                    other => bail!("--plan-when is beats or always, not {other}"),
                }
            }
            "--subset" => a.subset = val("dev, test or all")?,
            "--out" => a.out = Some(val("a file")?.into()),
            other => bail!("unknown argument {other}"),
        }
    }
    if a.dirs.len() < 3 {
        bail!(
            "usage: eval select BASE CUR RUN... --objective NAME [--rung 1|3] [--min-gain X] \
             [--constraint same_beat_presence]... [--param NAME] [--table-dir DIR] [--waive TEXT]... \
             [--plan-eval BIN [--manifest FILE] [--plan-when beats|always]] [--subset dev] [--out FILE]"
        );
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
    let (base, cur, runs) = (&a.dirs[0], &a.dirs[1], &a.dirs[2..]);
    let rows = |d: &Path| read_rows(&d.join("tracks.jsonl"));
    let cur_rows = rows(cur)?;
    let run_rows: Vec<Vec<Value>> = runs.iter().map(|d| rows(d)).collect::<Result<_>>()?;
    let plan_cfg = a.plan_eval.as_ref().map(|bin| PlanCfg {
        bin: bin.clone(),
        manifest: a.manifest.clone(),
    });
    let oof = (objective.kind == Kind::EceOof5).then(|| {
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
    let decision = decide(&param, &cands, a.rung, a.min_gain);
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
    fn the_objective_names_are_the_seven_of_the_brief() {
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
                "meter_acc"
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
        let owner = "/Volumes/SSD2T2/rune-eval-data/gtzan/genres/pop/pop.00007.wav";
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
}
