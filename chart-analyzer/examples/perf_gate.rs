//! The performance gate of Phase 5 (design §6.2): CPU, wall time and peak memory of the analysis,
//! the same driver built over each tree.
//!
//! ```text
//! perf_gate tracks  GUARD --list bench-tracks.txt --longest 3 --out tracks.txt
//! perf_gate time    GUARD --tracks tracks.txt [--first 16] --reps 5 --out matrix.json
//! perf_gate rss     GUARD --tracks tracks.txt --track PATH --cell NAME   (one run, for `/usr/bin/time -l`)
//! perf_gate verdict --base m1.json m2.json m3.json --new n1.json n2.json n3.json [--limit 1.02]
//! perf_gate rss-verdict --tracks tracks.txt --base rss-base.json --new rss-new.json [--reference]
//! ```
//!
//! `GUARD` is `--split dev --split-file F --manifest M` (design §2.1): `tracks`, `time` and `rss` all
//! open the pinned split and refuse a track that is not a dev track of it, or that is listed twice.
//! `tracks` keeps the listed tracks and adds the longest dev tracks by audio duration (for the
//! memory runs), and writes the pinned hashes in a header line. The legacy build (`ae587d38e`: no
//! guard and no `sha2`, built with `RUSTFLAGS="--cfg perf_legacy"`, chart path only, no bundle and
//! no prior) cannot open the split: it takes the list `tracks` of the current tree made and checks
//! its header against the two pinned hashes, which it carries as literals.
//!
//! (`--first N` times only the first N: the list is the bench tracks, then the longest dev tracks, which
//! are for the memory runs.) `time` decodes each track once, outside the timing, and times each cell `reps` times, in
//! turn, taking the best wall time and the best thread CPU time (`CLOCK_THREAD_CPUTIME_ID`).
//! The cells are `{chart, bundle} x {compute, decode} x {none, some}`: compute is the analysis
//! of decoded samples, decode is `analyze_file*` (decode included); `some` is a fixed prior.
//!
//! `verdict` reads exactly 3 matrices of each tree (made interleaved, each the best of 5 per track),
//! refuses a matrix whose rows are not the same (track, cell) set as the others' or that lacks a
//! cell (NEW must have all 8, BASE the 8 or the 2 chart cells of the legacy tree), takes per cell
//! the median of the 3 sums, and fails (exit 1) when a cell of NEW is more than `--limit` times
//! BASE in CPU or in wall time.
//!
//! `rss-verdict` (design §2.3 and §6.2, as revised): the rows are the median of 5 fresh-process runs
//! of each (track, cell); all `tracks x {chart_decode_none, bundle_decode_none}` must be there. It
//! passes when the sum over all of them is at most 1.02x BASE's and every one is at most BASE's
//! + max(1 MB, 2 %) (the rule pre-registered in design §2.3; the 5a R2 loosening to 4 MB / 10 % is withdrawn). With `--reference` (the Phase 0 tree) it only prints, and passes.
#![allow(unexpected_cfgs)]

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use chart_analyzer::decode;
use fsio::FsIo;
use serde_json::{Value, json};

#[cfg(not(perf_legacy))]
#[path = "support/guard.rs"]
#[allow(dead_code)] // the guard serves several runners; this one opens the split only
mod guard;

#[repr(C)]
struct Timespec {
    sec: i64,
    nsec: i64,
}

unsafe extern "C" {
    fn clock_gettime(clock: u32, ts: *mut Timespec) -> i32;
}

/// CPU seconds this thread has used (macOS `CLOCK_THREAD_CPUTIME_ID`).
fn thread_cpu() -> f64 {
    let mut ts = Timespec { sec: 0, nsec: 0 };
    // SAFETY: `ts` is a valid `timespec` for the call to fill.
    unsafe { clock_gettime(16, &mut ts) };
    ts.sec as f64 + ts.nsec as f64 * 1e-9
}

/// The cells a modern tree has.
const MODERN_CELLS: [&str; 8] = [
    "chart_compute_none",
    "chart_decode_none",
    "chart_compute_some",
    "chart_decode_some",
    "bundle_compute_none",
    "bundle_decode_none",
    "bundle_compute_some",
    "bundle_decode_some",
];
/// The cells of the memory runs.
const RSS_CELLS: [&str; 2] = ["chart_decode_none", "bundle_decode_none"];

#[cfg(perf_legacy)]
const PINNED_SPLIT: &str = "14651092d208e872b95aed48911eadfebdaa00ae2f88fd32c520e8f0e4f1f97e";
#[cfg(perf_legacy)]
const PINNED_MANIFEST: &str = "03b1cb1a72722dfc91d59dbbf707ddbce3a31d48e680353720eb50469016dc7c";

#[cfg(perf_legacy)]
const CELLS: [&str; 2] = ["chart_compute_none", "chart_decode_none"];
#[cfg(not(perf_legacy))]
const CELLS: [&str; 8] = [
    "chart_compute_none",
    "chart_decode_none",
    "chart_compute_some",
    "chart_decode_some",
    "bundle_compute_none",
    "bundle_decode_none",
    "bundle_compute_some",
    "bundle_decode_some",
];

/// A fixed prior: the same in every tree and every run.
#[cfg(not(perf_legacy))]
fn fixed_prior() -> chart_analyzer::SemanticPrior {
    use chart_analyzer::{PriorValue, SemanticPrior};
    let v = |value| {
        Some(PriorValue {
            value,
            confidence: 0.8,
        })
    };
    SemanticPrior {
        drum_presence: v(0.9),
        instrumental: v(0.6),
        tempo_hint_bpm: v(120.0),
        ..SemanticPrior::default()
    }
}

/// Runs one cell and returns a number that depends on the result (so nothing is optimised away).
fn run_cell(cell: &str, pcm: &[f32], path: &Path, fsio: &FsIo) -> Result<f64> {
    let cancel = AtomicBool::new(false);
    #[cfg(perf_legacy)]
    {
        let chart = match cell {
            "chart_compute_none" => chart_analyzer::analyze(pcm),
            "chart_decode_none" => chart_analyzer::analyze_file(fsio, path, &cancel)?,
            other => bail!("unknown cell {other}"),
        };
        Ok(chart.tempo.bpm + chart.beats.len() as f64)
    }
    #[cfg(not(perf_legacy))]
    {
        use chart_analyzer::{Params, analyze_bundle_with_prior, analyze_file_bundle_with_prior};
        use chart_analyzer::{analyze_file_with_prior, analyze_with_prior};
        let params = Params::default();
        let prior = fixed_prior();
        let p = if cell.ends_with("_some") {
            Some(&prior)
        } else {
            None
        };
        Ok(
            match cell.trim_end_matches("_none").trim_end_matches("_some") {
                "chart_compute" => {
                    let c = analyze_with_prior(pcm, p, &params)?;
                    c.tempo.bpm + c.beats.len() as f64
                }
                "chart_decode" => {
                    let c = analyze_file_with_prior(fsio, path, &cancel, p, &params)?;
                    c.tempo.bpm + c.beats.len() as f64
                }
                "bundle_compute" => {
                    let b = analyze_bundle_with_prior(pcm, p, &params)?;
                    b.tempo.bpm + b.motion.beats.len() as f64
                }
                "bundle_decode" => {
                    let b = analyze_file_bundle_with_prior(fsio, path, &cancel, p, &params)?;
                    b.tempo.bpm + b.motion.beats.len() as f64
                }
                other => bail!("unknown cell {other}"),
            },
        )
    }
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

/// The values after `name` up to the next flag.
fn values<'a>(args: &'a [String], name: &str) -> Vec<&'a str> {
    args.iter()
        .skip_while(|a| *a != name)
        .skip(1)
        .take_while(|a| !a.starts_with("--"))
        .map(String::as_str)
        .collect()
}

fn read_list(path: &str) -> Result<Vec<String>> {
    Ok(fs::read_to_string(path)
        .with_context(|| path.to_string())?
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect())
}

/// FNV-1a (64 bit) of the track lines, each followed by a newline: the legacy build has no `sha2`.
/// It detects an edit of the list, it is not a defence against a forger.
fn list_digest(list: &[String]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in list.iter().flat_map(|t| t.bytes().chain(Some(b'\n'))) {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// The header `tracks` writes: the pinned hashes the list was made under, and the count and the
/// digest of its tracks, so the legacy build (which cannot open the split) refuses a list in which
/// any audio path was replaced, added or dropped after `tracks` wrote it.
fn header(split: &str, manifest: &str, list: &[String]) -> String {
    format!(
        "# perf_gate tracks: split dev, split_sha256={split} manifest_sha256={manifest} tracks={} list_fnv1a64={}",
        list.len(),
        list_digest(list)
    )
}

/// Refuses a list that is not of dev tracks of the pinned split, or has a track twice. The legacy
/// build cannot open the split and checks the header of the list the current tree made.
#[cfg(not(perf_legacy))]
fn vet(args: &[String], list: &[String]) -> Result<()> {
    let pinned = guard::open(
        flag(args, "--split"),
        flag(args, "--split-file").map(Path::new),
        flag(args, "--manifest").map(Path::new),
    )?;
    pinned.check_rows(list.iter().map(String::as_str), false)
}

#[cfg(perf_legacy)]
fn vet(args: &[String], list: &[String]) -> Result<()> {
    let text = fs::read_to_string(flag(args, "--tracks").context("--tracks FILE")?)?;
    let first = text.lines().next().unwrap_or("");
    if first != header(PINNED_SPLIT, PINNED_MANIFEST, list) {
        bail!(
            "the track list has no header of the pinned split and manifest, or its tracks are not the ones that header counts and digests: make it with `perf_gate tracks` of the current tree and do not edit it"
        );
    }
    let mut seen = std::collections::BTreeSet::new();
    if let Some(t) = list.iter().find(|t| !seen.insert(t.as_str())) {
        bail!("{t} is listed twice");
    }
    Ok(())
}

/// The seconds of audio of `path`, by decoding it (the sink only counts).
#[cfg(not(perf_legacy))]
fn duration(path: &str) -> f64 {
    let mut n = 0usize;
    let ok = decode::decode_with(
        &FsIo::new(),
        Path::new(path),
        &AtomicBool::new(false),
        &mut |s| n += s.len(),
    );
    if ok.is_err() {
        0.0
    } else {
        n as f64 / 22_050.0
    }
}

#[cfg(not(perf_legacy))]
fn tracks(args: &[String]) -> Result<()> {
    let pinned = guard::open(
        flag(args, "--split"),
        flag(args, "--split-file").map(Path::new),
        flag(args, "--manifest").map(Path::new),
    )?;
    let mut list = read_list(flag(args, "--list").context("--list FILE")?)?;
    pinned.check_rows(list.iter().map(String::as_str), false)?;
    let longest: usize = flag(args, "--longest").map_or(Ok(0), str::parse)?;
    let candidates: Vec<&str> = pinned
        .dev()
        .filter(|a| !list.iter().any(|l| l == a))
        .collect();
    // The duration of every other dev track, on a few threads.
    let mut timed: Vec<(f64, String)> = vec![];
    if longest > 0 {
        let chunk = candidates.len().div_ceil(8).max(1);
        std::thread::scope(|scope| {
            let parts: Vec<_> = candidates
                .chunks(chunk)
                .map(|c| {
                    scope.spawn(move || {
                        c.iter()
                            .map(|a| (duration(a), a.to_string()))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            for p in parts {
                timed.extend(p.join().unwrap_or_default());
            }
        });
    }
    timed.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    list.extend(timed.into_iter().take(longest).map(|(_, a)| a));
    let out = flag(args, "--out").context("--out FILE")?;
    let head = header(guard::SPLIT_SHA256, guard::MANIFEST_SHA256, &list);
    fs::write(out, format!("{head}\n{}\n", list.join("\n")))?;
    eprintln!("{} tracks in {out}", list.len());
    Ok(())
}

#[cfg(perf_legacy)]
fn tracks(_: &[String]) -> Result<()> {
    bail!("`tracks` is not in the legacy build: make the list with the current tree")
}

fn time(args: &[String]) -> Result<()> {
    let mut tracks = read_list(flag(args, "--tracks").context("--tracks FILE")?)?;
    vet(args, &tracks)?;
    if let Some(n) = flag(args, "--first") {
        tracks.truncate(n.parse()?);
    }
    let reps: usize = flag(args, "--reps").map_or(Ok(5), str::parse)?;
    let out = flag(args, "--out").context("--out FILE")?;
    let only = flag(args, "--cells");
    let fsio = FsIo::new();
    let cancel = AtomicBool::new(false);
    let mut rows = vec![];
    for t in &tracks {
        let path = PathBuf::from(t);
        let mut pcm = Vec::new();
        decode::decode_with(&fsio, &path, &cancel, &mut |s| pcm.extend_from_slice(s))
            .with_context(|| t.clone())?;
        for cell in CELLS {
            if only.is_some_and(|o| !o.split(',').any(|c| c == cell)) {
                continue;
            }
            let (mut wall, mut cpu, mut sink) = (f64::MAX, f64::MAX, 0.0);
            for _ in 0..reps {
                let (s, c) = (Instant::now(), thread_cpu());
                sink += run_cell(cell, &pcm, &path, &fsio)?;
                wall = wall.min(s.elapsed().as_secs_f64());
                cpu = cpu.min(thread_cpu() - c);
            }
            eprintln!("{wall:7.3}s wall {cpu:7.3}s cpu  {cell:20} {t} (sink {sink:.1})");
            rows.push(json!({"audio": t, "cell": cell, "wall": wall, "cpu": cpu}));
        }
    }
    fs::write(
        out,
        serde_json::to_string(&json!({"reps": reps, "rows": rows}))? + "\n",
    )?;
    Ok(())
}

fn rss(args: &[String]) -> Result<()> {
    let track = flag(args, "--track").context("--track PATH")?;
    let cell = flag(args, "--cell").context("--cell NAME")?;
    let list = read_list(flag(args, "--tracks").context("--tracks FILE")?)?;
    vet(args, &list)?;
    if !list.iter().any(|t| t == track) {
        bail!("{track} is not in the vetted track list");
    }
    let path = PathBuf::from(track);
    let fsio = FsIo::new();
    let mut pcm = Vec::new();
    if cell.contains("compute") {
        decode::decode_with(&fsio, &path, &AtomicBool::new(false), &mut |s| {
            pcm.extend_from_slice(s)
        })?;
    }
    let sink = run_cell(cell, &pcm, &path, &fsio)?;
    println!("{sink}");
    Ok(())
}

/// One matrix: its rows as `(audio, cell) -> (wall, cpu)`.
type Matrix = BTreeMap<(String, String), (f64, f64)>;

fn matrix(path: &str) -> Result<Matrix> {
    let doc: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    let mut m = Matrix::new();
    for r in doc["rows"].as_array().context("no rows")? {
        let key = (
            r["audio"]
                .as_str()
                .context("row without audio")?
                .to_string(),
            r["cell"].as_str().context("row without cell")?.to_string(),
        );
        let t = (
            r["wall"].as_f64().context("row without wall")?,
            r["cpu"].as_f64().context("row without cpu")?,
        );
        if m.insert(key.clone(), t).is_some() {
            bail!("{path}: {} {} is there twice", key.1, key.0);
        }
    }
    Ok(m)
}

/// Exactly 3 matrices of one tree, all the same (track, cell) set, none empty.
fn three(files: &[&str], what: &str) -> Result<Vec<Matrix>> {
    if files.len() != 3 {
        bail!("{what}: 3 matrices are needed, {} given", files.len());
    }
    let all: Vec<Matrix> = files.iter().map(|f| matrix(f)).collect::<Result<_>>()?;
    if all[0].is_empty() {
        bail!("{what}: an empty matrix");
    }
    for (i, m) in all.iter().enumerate().skip(1) {
        if !m.keys().eq(all[0].keys()) {
            bail!(
                "{what}: matrix {} does not have the rows of matrix 1",
                i + 1
            );
        }
    }
    Ok(all)
}

/// Per cell, the sum over the tracks of the best times of one matrix.
fn sums(m: &Matrix) -> BTreeMap<String, (f64, f64)> {
    let mut sums: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    for ((_, cell), t) in m {
        let s = sums.entry(cell.clone()).or_default();
        s.0 += t.0;
        s.1 += t.1;
    }
    sums
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// The median over matrices of a cell's sums: `(wall, cpu)`.
fn medians(all: &[Matrix]) -> BTreeMap<String, (f64, f64)> {
    let sums: Vec<_> = all.iter().map(sums).collect();
    let mut out = BTreeMap::new();
    for cell in sums[0].keys() {
        let w: Vec<f64> = sums
            .iter()
            .filter_map(|m| m.get(cell))
            .map(|s| s.0)
            .collect();
        let c: Vec<f64> = sums
            .iter()
            .filter_map(|m| m.get(cell))
            .map(|s| s.1)
            .collect();
        out.insert(cell.clone(), (median(w), median(c)));
    }
    out
}

/// NEW has all 8 cells; BASE has the 8, or the 2 chart cells of the legacy tree; each cell of BASE
/// is over the same tracks as NEW's.
fn check_cells(base: &Matrix, new: &Matrix) -> Result<()> {
    let cells = |m: &Matrix| -> std::collections::BTreeSet<String> {
        m.keys().map(|k| k.1.clone()).collect()
    };
    let (cn, cb) = (cells(new), cells(base));
    if !MODERN_CELLS.iter().all(|c| cn.contains(*c)) || cn.len() != MODERN_CELLS.len() {
        bail!("NEW does not have exactly the 8 cells: {cn:?}");
    }
    let legacy: std::collections::BTreeSet<String> = ["chart_compute_none", "chart_decode_none"]
        .map(String::from)
        .into();
    if cb != cn && cb != legacy {
        bail!("BASE has the cells {cb:?}: the 8 cells or the 2 chart cells of the legacy tree");
    }
    for (audio, cell) in base.keys() {
        if !new.contains_key(&(audio.clone(), cell.clone())) {
            bail!("BASE has {cell} on {audio}, NEW has not");
        }
    }
    if cb == cn && base.len() != new.len() {
        bail!("BASE and NEW are over different tracks");
    }
    Ok(())
}

fn verdict(args: &[String]) -> Result<bool> {
    let limit: f64 = flag(args, "--limit").map_or(Ok(1.02), str::parse)?;
    let (base_m, new_m) = (
        three(&values(args, "--base"), "BASE")?,
        three(&values(args, "--new"), "NEW")?,
    );
    check_cells(&base_m[0], &new_m[0])?;
    let (base, new) = (medians(&base_m), medians(&new_m));
    println!("| cell | base wall s | new wall s | wall x | base cpu s | new cpu s | cpu x |");
    println!("|---|---|---|---|---|---|---|");
    let mut ok = true;
    for (cell, &(nw, nc)) in &new {
        let Some(&(bw, bc)) = base.get(cell) else {
            continue;
        };
        let (rw, rc) = (nw / bw, nc / bc);
        let bad = rw > limit || rc > limit;
        ok &= !bad;
        println!(
            "| {cell} | {bw:.2} | {nw:.2} | {rw:.3} | {bc:.2} | {nc:.2} | {rc:.3} |{}",
            if bad { " FAIL" } else { "" }
        );
    }
    println!(
        "\nRESULT: {} (limit {limit}x, CPU and wall)",
        if ok { "PASS" } else { "FAIL" }
    );
    Ok(ok)
}

type Rss = BTreeMap<(String, String), f64>;

/// The single-row memory bound, `max(1 MB, 2 %)` over BASE (design §2.3), in kB.
const ROW_FLOOR_KB: f64 = 1024.0;
const ROW_SHARE: f64 = 0.02;

/// The memory verdict (design §2.3 and §6.2 as revised in Phase 5a R2). One process's peak RSS of the
/// same binary on the same track varies by 2 to 4 MB from run to run (measured), so each row is the
/// median of 5 fresh-process runs and the rule is: the sum over all rows of NEW is at most 1.02x
/// BASE's, and every row is at most BASE's + max(1 MB, 2 %), the original single-row bound (the 5a
/// medians were within +560 kB on their worst row). `expected` is the full set of rows both
/// must have: a missing row is an error, never skipped. With `reference` the numbers are printed
/// and the verdict is a pass whatever they are.
fn judge_rss(
    base: &Rss,
    new: &Rss,
    expected: &[(String, String)],
    reference: bool,
) -> Result<(bool, String)> {
    for (name, rows) in [("BASE", base), ("NEW", new)] {
        let missing: Vec<_> = expected.iter().filter(|k| !rows.contains_key(*k)).collect();
        if !missing.is_empty() {
            bail!(
                "{name} has no memory row for {} of {} (track, cell): first {:?}",
                missing.len(),
                expected.len(),
                missing[0]
            );
        }
    }
    let (mut sb, mut sn, mut over) = (0.0, 0.0, vec![]);
    let mut worst = (f64::MIN, String::new());
    for key in expected {
        let (b, x) = (base[key], new[key]);
        sb += b;
        sn += x;
        if x > b + ROW_FLOOR_KB.max(b * ROW_SHARE) {
            over.push(format!("{} {}: {x:.0} kB over {b:.0} kB", key.1, key.0));
        }
        if x - b > worst.0 {
            worst = (x - b, format!("{} {}", key.1, key.0));
        }
    }
    let ratio = sn / sb;
    let ok = reference || (ratio <= 1.02 && over.is_empty());
    let mut text = format!(
        "{} rows: summed median peak RSS {sn:.0} kB against {sb:.0} kB = {ratio:.4}x; worst +{:.0} kB ({})\n",
        expected.len(),
        worst.0,
        worst.1
    );
    for o in &over {
        text += &format!("FAIL {o} (more than +max(1 MB, 2 %))\n");
    }
    if reference {
        text += "RESULT: reference only (not gating)";
    } else {
        text += &format!(
            "RESULT: {} (sum limit 1.02x, each row at most +max(1 MB, 2 %))",
            if ok { "PASS" } else { "FAIL" }
        );
    }
    Ok((ok, text))
}

/// `{"rows": [{"audio","cell","kb"}]}` of both and the track list (see [`judge_rss`]).
fn rss_verdict(args: &[String]) -> Result<bool> {
    let load = |name: &str| -> Result<Rss> {
        let doc: Value = serde_json::from_str(&fs::read_to_string(
            flag(args, name).with_context(|| name.to_string())?,
        )?)?;
        Ok(doc["rows"]
            .as_array()
            .context("no rows")?
            .iter()
            .map(|r| {
                (
                    (
                        r["audio"].as_str().unwrap_or("").to_string(),
                        r["cell"].as_str().unwrap_or("").to_string(),
                    ),
                    r["kb"].as_f64().unwrap_or(f64::NAN),
                )
            })
            .collect())
    };
    let list = read_list(flag(args, "--tracks").context("--tracks FILE")?)?;
    let reference = args.iter().any(|a| a == "--reference");
    // The Phase 0 tree has the chart cell only.
    let cells: Vec<&str> = if reference {
        vec![RSS_CELLS[0]]
    } else {
        RSS_CELLS.to_vec()
    };
    let expected: Vec<(String, String)> = list
        .iter()
        .flat_map(|t| cells.iter().map(move |c| (t.clone(), (*c).to_string())))
        .collect();
    let (ok, text) = judge_rss(&load("--base")?, &load("--new")?, &expected, reference)?;
    println!("{text}");
    Ok(ok)
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("tracks") => tracks(&args[1..]),
        Some("time") => time(&args[1..]),
        Some("rss") => rss(&args[1..]),
        Some("verdict") => {
            if !verdict(&args[1..])? {
                std::process::exit(1);
            }
            Ok(())
        }
        Some("rss-verdict") => {
            if !rss_verdict(&args[1..])? {
                std::process::exit(1);
            }
            Ok(())
        }
        _ => bail!("perf_gate tracks|time|rss|verdict|rss-verdict (see the head of the file)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A matrix file with the 8 cells (or only the legacy 2) on the tracks `a` and `b`, each cell
    /// taking `wall` seconds.
    fn matrix_file(name: &str, wall: f64, cells: &[&str]) -> String {
        let path = env::temp_dir().join(format!("perf_gate_{name}_{}.json", std::process::id()));
        let rows: Vec<Value> = ["a", "b"]
            .iter()
            .flat_map(|t| {
                cells
                    .iter()
                    .map(move |c| json!({"audio": t, "cell": c, "wall": wall, "cpu": wall}))
            })
            .collect();
        fs::write(&path, json!({"rows": rows}).to_string()).unwrap();
        path.display().to_string()
    }

    fn args(base: &[String], new: &[String], limit: &str) -> Vec<String> {
        let mut a: Vec<String> = vec!["--base".into()];
        a.extend(base.iter().cloned());
        a.push("--new".into());
        a.extend(new.iter().cloned());
        a.extend(["--limit".into(), limit.into()]);
        a
    }

    fn three_of(name: &str, walls: [f64; 3], cells: &[&str]) -> Vec<String> {
        (0..3)
            .map(|i| matrix_file(&format!("{name}{i}"), walls[i], cells))
            .collect()
    }

    #[test]
    fn the_verdict_takes_the_median_of_three_sums_and_the_limit_is_two_percent() {
        let base = three_of("b", [1.0; 3], &MODERN_CELLS);
        // One slow matrix of three does not decide: the median does.
        let noisy = three_of("n", [1.0, 1.5, 1.01], &MODERN_CELLS);
        assert!(verdict(&args(&base, &noisy, "1.02")).unwrap());
        let slow = three_of("s", [1.03, 1.04, 1.5], &MODERN_CELLS);
        assert!(!verdict(&args(&base, &slow, "1.02")).unwrap());
        let edge = three_of("e", [1.02; 3], &MODERN_CELLS);
        assert!(verdict(&args(&base, &edge, "1.0200001")).unwrap());
    }

    #[test]
    fn a_legacy_base_is_compared_on_its_two_chart_cells() {
        let legacy = three_of("l", [1.0; 3], &["chart_compute_none", "chart_decode_none"]);
        let new = three_of("ln", [0.9; 3], &MODERN_CELLS);
        assert!(verdict(&args(&legacy, &new, "1.02")).unwrap());
    }

    #[test]
    fn the_verdict_refuses_missing_matrices_cells_and_rows() {
        let base = three_of("m", [1.0; 3], &MODERN_CELLS);
        let new = three_of("mn", [1.0; 3], &MODERN_CELLS);
        // Two matrices, not three.
        assert!(verdict(&args(&base, &new[..2], "1.02")).is_err());
        // NEW lacks a cell.
        let fewer = three_of("mf", [1.0; 3], &MODERN_CELLS[..7]);
        assert!(verdict(&args(&base, &fewer, "1.02")).is_err());
        // A BASE with a cell set that is neither the 8 nor the legacy 2.
        let odd = three_of("mo", [1.0; 3], &MODERN_CELLS[..3]);
        assert!(verdict(&args(&odd, &new, "1.02")).is_err());
        // Matrices of one tree that do not have the same rows.
        let mut uneven = three_of("mu", [1.0; 3], &MODERN_CELLS);
        uneven[1] = matrix_file("mu-short", 1.0, &MODERN_CELLS[..7]);
        assert!(verdict(&args(&base, &uneven, "1.02")).is_err());
    }

    fn rss(rows: &[(&str, f64)]) -> Rss {
        rows.iter()
            .map(|(t, kb)| ((t.to_string(), "chart_decode_none".to_string()), *kb))
            .collect()
    }

    fn keys(tracks: &[&str]) -> Vec<(String, String)> {
        tracks
            .iter()
            .map(|t| (t.to_string(), "chart_decode_none".to_string()))
            .collect()
    }

    #[test]
    fn the_memory_gate_needs_the_sum_and_every_row() {
        let want = keys(&["a", "b", "c", "d"]);
        let base = rss(&[
            ("a", 20_000.0),
            ("b", 20_000.0),
            ("c", 20_000.0),
            ("d", 20_000.0),
        ]);
        let judge = |new: &Rss| judge_rss(&base, new, &want, false).unwrap().0;
        // One row 0.9 MB up and one 0.9 MB down: the sum holds and every row is inside 1 MB.
        assert!(judge(&rss(&[
            ("a", 20_900.0),
            ("b", 19_100.0),
            ("c", 20_000.0),
            ("d", 20_000.0)
        ])));
        // One row 1.2 MB up: over max(1 MB, 2 % = 0.4 MB) = 1 MB, though the sum is 1.0015x.
        assert!(!judge(&rss(&[
            ("a", 21_200.0),
            ("b", 20_000.0),
            ("c", 20_000.0),
            ("d", 20_000.0)
        ])));
        // Every row 3 % up: each over its bound, and the sum over 1.02x.
        assert!(!judge(&rss(&[
            ("a", 20_600.0),
            ("b", 20_600.0),
            ("c", 20_600.0),
            ("d", 20_600.0)
        ])));
        // A single big track: 40 MB may grow to 40.8 MB (the sum and the 2 % row bound), not to 41 MB.
        let big = rss(&[("a", 40_000.0)]);
        let one = |kb: f64| {
            judge_rss(&big, &rss(&[("a", kb)]), &keys(&["a"]), false)
                .unwrap()
                .0
        };
        assert!(one(40_800.0));
        assert!(!one(41_000.0));
    }

    #[test]
    fn the_memory_gate_refuses_a_missing_row_and_a_reference_never_fails() {
        let want = keys(&["a", "b"]);
        let base = rss(&[("a", 20_000.0), ("b", 20_000.0)]);
        // NEW lacks a row: an error, not a skipped track.
        assert!(judge_rss(&base, &rss(&[("a", 20_000.0)]), &want, false).is_err());
        // So does BASE.
        assert!(judge_rss(&rss(&[("a", 20_000.0)]), &base, &want, false).is_err());
        // A reference run prints the growth and passes.
        let grown = rss(&[("a", 40_000.0), ("b", 40_000.0)]);
        assert!(judge_rss(&base, &grown, &want, true).unwrap().0);
        assert!(!judge_rss(&base, &grown, &want, false).unwrap().0);
    }

    #[test]
    fn values_stop_at_the_next_flag() {
        let a: Vec<String> = ["--base", "x", "y", "--new", "z"].map(String::from).into();
        assert_eq!(values(&a, "--base"), ["x", "y"]);
        assert_eq!(values(&a, "--new"), ["z"]);
        assert_eq!(median(vec![3.0, 1.0, 2.0]), 2.0);
    }

    #[test]
    fn a_runner_without_the_guard_flags_or_with_a_track_twice_is_refused() {
        let list = vec!["a".to_string(), "a".to_string()];
        assert!(vet(&[], &list).is_err());
        let one = vec!["a".to_string()];
        assert!(vet(&["--split".into(), "test".into()], &one).is_err());
    }

    #[test]
    fn the_header_digests_the_list_so_a_replaced_track_changes_it() {
        let a = vec!["/d/a.wav".to_string(), "/d/b.wav".to_string()];
        let swapped = vec!["/d/a.wav".to_string(), "/d/other.wav".to_string()];
        let (h, h2) = (header("s", "m", &a), header("s", "m", &swapped));
        assert_ne!(h, h2);
        assert!(h.contains("tracks=2"), "{h}");
        // Order, an added track and a dropped track change it too.
        let reordered = vec![a[1].clone(), a[0].clone()];
        assert_ne!(header("s", "m", &reordered), h);
        assert_ne!(header("s", "m", &a[..1]), h);
        assert_ne!(
            list_digest(&[a[0].clone(), a[1].clone(), a[0].clone()]),
            list_digest(&a)
        );
    }

    #[cfg(perf_legacy)]
    #[test]
    fn the_legacy_build_refuses_a_list_whose_audio_path_was_replaced() {
        let dir = std::env::temp_dir().join(format!("perf-legacy-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let list = vec!["/d/a.wav".to_string(), "/d/b.wav".to_string()];
        let write = |name: &str, head: &str, lines: &[String]| {
            let p = dir.join(name);
            fs::write(&p, format!("{head}\n{}\n", lines.join("\n"))).unwrap();
            p.display().to_string()
        };
        let head = header(PINNED_SPLIT, PINNED_MANIFEST, &list);
        let good = write("good.txt", &head, &list);
        assert!(vet(&["--tracks".into(), good], &list).is_ok());
        let edited = vec!["/d/a.wav".to_string(), "/tmp/elsewhere.wav".to_string()];
        let bad = write("bad.txt", &head, &edited);
        assert!(vet(&["--tracks".into(), bad], &edited).is_err());
    }
}
