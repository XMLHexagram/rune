//! `c2f_sections`: the sections and the phrase starts of the Slakh2100 `aux-dev` tracks under a grid of
//! `Params` (Wave C C2f, S7).
//!
//! ```text
//! c2f_sections dump --aux-root DIR --aux-split FILE --aux-manifest FILE --manifest FILE --split aux-dev
//!                   --out DIR [--dataset slakh2100] [--workers N] [--limit N]
//! c2f_sections grid --dump DIR --grid FILE.json --out FILE.jsonl [--workers N]
//! ```
//!
//! `dump` reads the corpus only through `guard::open_aux` (`aux-dev`; the frozen test split and
//! `aux-holdout` are refused as in `aux_eval`) and writes, per track, what `sections` and
//! `phrase_starts` read (the chroma, the timbre, the loudness curve, the beats, the meter confidence)
//! to `DIR/NNNNN.bin` and one row `{key, group, file, duration}` per track to `DIR/index.jsonl`: the
//! `group` is the manifest's (the hash of the source MIDI), never rebuilt.
//!
//! `grid` reads such a folder (no corpus, no audio) and, for every point of the grid
//! `{"points": [{"label": ..., "sets": ["loud_weight=2.0", ...], "smooth": 2}]}`, writes per track
//! `{key, group, points: {label: {"s": [[start, "A"], ...], "p": [t, ...]}}}`: the section starts and
//! labels, and the phrase starts, as the analysis makes them (`back::back_impl` calls the same
//! `feature_stack`, `sections_smoothed` and `phrase_starts`; `tests::the_dump_gives_the_charts_sections`
//! holds the equality to `analyze_with`). Only fields the sections and phrases read may be set.

#[path = "support/guard.rs"]
#[allow(dead_code)]
mod guard;
#[path = "support/params_set.rs"]
#[allow(dead_code)]
mod params_set;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use anyhow::{Context, Result, bail};
use chart_analyzer::Params;
use chart_analyzer::chart::Beat;
use chart_analyzer::sections::{SectionInput, feature_stack, phrase_starts, sections_smoothed};
use fsio::FsIo;
use serde_json::{Value, json};

const MAGIC: &[u8; 4] = b"C2FS";

/// The fields the sections and the phrase starts read: the only ones a grid may set.
const SECTION_FIELDS: &[&str] = &[
    "loud_weight",
    "compare_seconds",
    "min_kernel",
    "section_seconds",
    "min_section_units",
    "section_threshold",
    "seconds_per_section",
    "snap_confidence",
    "half_second",
    "same_section",
    "phrase_unit",
    "phrase_kernel",
    "phrase_radius",
    "phrase_threshold",
];

/// What the sections and phrases read of one track.
#[derive(Debug, PartialEq)]
struct Dump {
    duration: f64,
    meter_confidence: f64,
    chroma: Vec<[f64; 12]>,
    timbre: Vec<[f64; 12]>,
    loud01: Vec<f64>,
    ctimes: Vec<f64>,
    voiced: Vec<f64>,
    beats_t: Vec<f64>,
    positions: Vec<i64>,
}

fn put(out: &mut Vec<u8>, v: &[f64]) {
    for x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
}

impl Dump {
    fn encode(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&(self.ctimes.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.beats_t.len() as u32).to_le_bytes());
        put(&mut out, &[self.duration, self.meter_confidence]);
        for row in &self.chroma {
            put(&mut out, row);
        }
        for row in &self.timbre {
            put(&mut out, row);
        }
        put(&mut out, &self.loud01);
        put(&mut out, &self.ctimes);
        put(&mut out, &self.voiced);
        put(&mut out, &self.beats_t);
        for p in &self.positions {
            out.extend_from_slice(&p.to_le_bytes());
        }
        out
    }

    fn decode(bytes: &[u8]) -> Result<Dump> {
        if bytes.len() < 12 || &bytes[..4] != MAGIC {
            bail!("not a c2f dump");
        }
        let nc = u32::from_le_bytes(bytes[4..8].try_into()?) as usize;
        let nb = u32::from_le_bytes(bytes[8..12].try_into()?) as usize;
        let want = 12 + 8 * (2 + 12 * nc + 12 * nc + 3 * nc + nb + nb);
        if bytes.len() != want {
            bail!("a c2f dump of {} bytes, {want} wanted", bytes.len());
        }
        let mut at = 12;
        let mut f64s = |n: usize| -> Vec<f64> {
            let v = (0..n)
                .map(|i| f64::from_le_bytes(bytes[at + 8 * i..at + 8 * i + 8].try_into().unwrap()))
                .collect();
            at += 8 * n;
            v
        };
        let head = f64s(2);
        let chroma: Vec<f64> = f64s(12 * nc);
        let timbre: Vec<f64> = f64s(12 * nc);
        let rows =
            |v: &[f64]| -> Vec<[f64; 12]> { v.chunks(12).map(|c| c.try_into().unwrap()).collect() };
        let loud01 = f64s(nc);
        let ctimes = f64s(nc);
        let voiced = f64s(nc);
        let beats_t = f64s(nb);
        let positions = (0..nb)
            .map(|i| i64::from_le_bytes(bytes[at + 8 * i..at + 8 * i + 8].try_into().unwrap()))
            .collect();
        Ok(Dump {
            duration: head[0],
            meter_confidence: head[1],
            chroma: rows(&chroma),
            timbre: rows(&timbre),
            loud01,
            ctimes,
            voiced,
            beats_t,
            positions,
        })
    }

    /// The sections (start, label) and the phrase starts under `params` and `smooth` units.
    fn run(&self, params: &Params, smooth: usize) -> (Vec<(f64, String)>, Vec<f64>) {
        let stack = feature_stack(&self.chroma, &self.timbre, &self.loud01, params);
        let beats: Vec<Beat> = self
            .beats_t
            .iter()
            .zip(&self.positions)
            .map(|(&t, &pos)| Beat {
                t,
                bar: 0,
                pos,
                strength: 0.0,
                confidence: 0.0,
            })
            .collect();
        let secs = sections_smoothed(
            &SectionInput {
                stack: &stack,
                ctimes: &self.ctimes,
                loud01: &self.loud01,
                beats_t: &self.beats_t,
                beats: &beats,
                meter_confidence: self.meter_confidence,
                duration: self.duration,
            },
            params,
            smooth,
        );
        let phrases = phrase_starts(&stack, &self.ctimes, &self.voiced, params);
        (
            secs.into_iter().map(|s| (s.start, s.label)).collect(),
            phrases.into_iter().map(|p| p[0]).collect(),
        )
    }
}

/// The dump of a front end's result (the rhythm is found under the default `Params`: no field it
/// reads is in `SECTION_FIELDS`).
fn dump_of(f: &chart_analyzer::front::Front) -> Dump {
    let params = Params::default();
    let (samples, nf, nc) = chart_analyzer::back::cut(f, None);
    let r = chart_analyzer::back::rhythm(f, nf, nc, &params);
    Dump {
        duration: chart_analyzer::np::round_to(
            samples as f64 / chart_analyzer::front::SR as f64,
            3,
        ),
        meter_confidence: r.meter.confidence,
        chroma: f.chroma[..nc].to_vec(),
        timbre: f.timbre[..nc]
            .iter()
            .map(|t| t[..12].try_into().unwrap())
            .collect(),
        loud01: r.loud01.clone(),
        ctimes: r.ctimes.clone(),
        voiced: r
            .loudness
            .voiced
            .iter()
            .map(|&v| f64::from(u8::from(v)))
            .collect(),
        beats_t: r.beats_t.clone(),
        positions: r.beats.iter().map(|b| b.pos).collect(),
    }
}

fn flag<'a>(args: &'a [String], name: &str) -> Vec<&'a str> {
    args.windows(2)
        .filter(|w| w[0] == name)
        .map(|w| w[1].as_str())
        .collect()
}

fn one<'a>(args: &'a [String], name: &str) -> Result<&'a str> {
    flag(args, name)
        .first()
        .copied()
        .with_context(|| format!("{name} is needed"))
}

fn workers(args: &[String]) -> Result<usize> {
    Ok(flag(args, "--workers")
        .first()
        .map_or(Ok(4), |s| s.parse::<usize>())
        .context("--workers N")?
        .max(1))
}

fn dump_cmd(args: &[String]) -> Result<()> {
    let pinned = guard::open_aux(
        flag(args, "--split").first().copied(),
        Some(Path::new(one(args, "--aux-split")?)),
        Some(Path::new(one(args, "--aux-manifest")?)),
        Some(Path::new(one(args, "--manifest")?)),
    )?;
    let root = PathBuf::from(one(args, "--aux-root")?);
    let out = PathBuf::from(one(args, "--out")?);
    let datasets = flag(args, "--dataset");
    let mut todo: Vec<&guard::AuxRow> = pinned
        .rows()
        .iter()
        .filter(|r| datasets.is_empty() || datasets.contains(&r.dataset.as_str()))
        .collect();
    if let Some(n) = flag(args, "--limit").first() {
        let n: usize = n.parse().context("--limit N")?;
        let stride = (todo.len() / n.max(1)).max(1);
        todo = todo.into_iter().step_by(stride).take(n).collect();
    }
    fs::create_dir_all(&out)?;
    let index = out.join("index.jsonl");
    if index.exists() {
        bail!("{} exists: another --out", index.display());
    }
    let next = AtomicUsize::new(0);
    let rows = Mutex::new(vec![]);
    let failures = Mutex::new(vec![]);
    std::thread::scope(|scope| {
        for _ in 0..workers(args).unwrap_or(4) {
            scope.spawn(|| {
                let fsio = FsIo::new();
                let cancel = AtomicBool::new(false);
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(row) = todo.get(i) else { return };
                    let one = || -> Result<Value> {
                        let mut b = chart_analyzer::front::FrontBuilder::with_params(
                            chart_analyzer::front::BLOCK,
                            &Params::default(),
                        );
                        chart_analyzer::decode::decode_with(
                            &fsio,
                            &root.join(&row.audio),
                            &cancel,
                            &mut |s| b.push(s),
                        )?;
                        let d = dump_of(&b.finish());
                        let file = format!("{i:05}.bin");
                        fs::write(out.join(&file), d.encode())?;
                        Ok(json!({"key": row.key, "group": row.group, "file": file, "duration": d.duration}))
                    };
                    match one() {
                        Ok(v) => rows.lock().unwrap().push((i, v)),
                        Err(e) => failures.lock().unwrap().push(format!("{}: {e:#}", row.key)),
                    }
                }
            });
        }
    });
    let mut rows = rows.into_inner().unwrap();
    rows.sort_by_key(|(i, _)| *i);
    let mut f = fs::File::create(&index)?;
    for (_, v) in &rows {
        writeln!(f, "{v}")?;
    }
    for e in failures.into_inner().unwrap() {
        eprintln!("failed: {e}");
    }
    eprintln!("{} tracks", rows.len());
    Ok(())
}

struct Point {
    label: String,
    params: Params,
    smooth: usize,
}

fn read_grid(path: &Path) -> Result<Vec<Point>> {
    let doc: Value = serde_json::from_slice(&fs::read(path)?)?;
    let mut out = vec![];
    for p in doc["points"].as_array().context("a grid has points")? {
        let mut params = Params::default();
        for s in p["sets"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
            let s = s.as_str().context("a set is name=value")?;
            let (n, v) = params_set::split_assignment(s)?;
            if !SECTION_FIELDS.contains(&n) {
                bail!("{n} is not a field the sections or the phrases read");
            }
            params_set::set(&mut params, n, v)?;
        }
        params.validate().map_err(|e| anyhow::anyhow!("{e:?}"))?;
        out.push(Point {
            label: p["label"]
                .as_str()
                .context("a point has a label")?
                .to_string(),
            params,
            smooth: p["smooth"].as_u64().unwrap_or(2) as usize,
        });
    }
    Ok(out)
}

fn grid_cmd(args: &[String]) -> Result<()> {
    let dir = PathBuf::from(one(args, "--dump")?);
    let points = read_grid(Path::new(one(args, "--grid")?))?;
    let rows: Vec<Value> = fs::read_to_string(dir.join("index.jsonl"))?
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    let out = Mutex::new(fs::File::create(one(args, "--out")?)?);
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers(args).unwrap_or(4) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(row) = rows.get(i) else { return };
                    let file = row["file"].as_str().unwrap_or_default();
                    let Ok(bytes) = fs::read(dir.join(file)) else { continue };
                    let Ok(d) = Dump::decode(&bytes) else { continue };
                    let mut by = serde_json::Map::new();
                    for p in &points {
                        let (s, ph) = d.run(&p.params, p.smooth);
                        let s: Vec<Value> = s.iter().map(|(t, l)| json!([t, l])).collect();
                        by.insert(p.label.clone(), json!({"s": s, "p": ph}));
                    }
                    let line = json!({"key": row["key"], "group": row["group"], "duration": d.duration, "points": by});
                    let mut f = out.lock().unwrap();
                    let _ = writeln!(f, "{line}");
                }
            });
        }
    });
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("dump") => dump_cmd(&args[1..]),
        Some("grid") => grid_cmd(&args[1..]),
        _ => bail!("usage: c2f_sections dump|grid ... (see the head of examples/c2f_sections.rs)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A song of three timbres, a few seconds of each, at 22.05 kHz mono as the front end reads it.
    fn song() -> Vec<f32> {
        let sr = chart_analyzer::front::SR as usize;
        let mut x = vec![];
        for (k, f0) in [220.0f32, 330.0, 220.0].iter().enumerate() {
            for i in 0..sr * 14 {
                let t = i as f32 / sr as f32;
                let beat = (t * 2.0).fract();
                let env = (-6.0 * beat).exp();
                let tone = (0..3).fold(0.0, |s, h| {
                    let h = h as f32;
                    s + (std::f32::consts::TAU * f0 * (1.0 + h) * t).sin()
                        / (1.0 + h * (k as f32 + 1.0))
                });
                x.push(0.3 * env * tone);
            }
        }
        x
    }

    #[test]
    fn the_dump_round_trips() {
        let d = dump_of(&chart_analyzer::front::front(&song()));
        assert!(!d.ctimes.is_empty());
        assert_eq!(Dump::decode(&d.encode()).unwrap(), d);
        assert!(Dump::decode(&d.encode()[..40]).is_err());
    }

    #[test]
    fn the_dump_gives_the_charts_sections() {
        let x = song();
        let d = dump_of(&chart_analyzer::front::front(&x));
        let chart = chart_analyzer::analyze_with(&x, &Params::default()).unwrap();
        let (s, p) = d.run(&Params::default(), chart_analyzer::sections::SMOOTH_UNITS);
        let want: Vec<(f64, String)> = chart
            .sections
            .iter()
            .map(|s| (s.start, s.label.clone()))
            .collect();
        assert_eq!(s, want);
        let want: Vec<f64> = chart.streams.phrase.events.iter().map(|e| e[0]).collect();
        assert_eq!(p, want);
        assert!(!want.is_empty());
    }

    #[test]
    fn a_grid_refuses_a_field_the_sections_do_not_read() {
        let dir = std::env::temp_dir().join(format!("c2f-grid-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("g.json");
        fs::write(
            &path,
            r#"{"points":[{"label":"a","sets":["compression=0.5"]}]}"#,
        )
        .unwrap();
        assert!(read_grid(&path).is_err());
        fs::write(
            &path,
            r#"{"points":[{"label":"a","sets":["loud_weight=1.5"],"smooth":1}]}"#,
        )
        .unwrap();
        let g = read_grid(&path).unwrap();
        assert_eq!((g[0].params.loud_weight, g[0].smooth), (1.5, 1));
        fs::remove_dir_all(&dir).ok();
    }
}
