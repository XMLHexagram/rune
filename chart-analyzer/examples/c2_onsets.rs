//! `c2_onsets`: the onset-stream experiments of Wave C C2a, offline on the raw curves `--c2-dump` wrote
//! (`support/c2_dump.rs`): no decoding, no corpus guard needed beyond what made the dump (the folder
//! holds `aux-dev` tracks only).
//!
//! ```text
//! c2_onsets run --dump DIR --configs FILE.json --out FILE.jsonl [--workers N] [--table FILE.tsv --table-config NAME]
//! ```
//!
//! A config is `{name, mode, sigma, gaps: [4], delta, average, floor: [4]?, taus: [..]?}`. `mode` is
//! `old` (today's stream: `back::stream_odf` and `streams::pick`, `floor` in its units) or `new` (the
//! stream in units of its voiced median, `back::stream_odf_scaled`, and the peaks of `peak_pick` with
//! `delta` and `floor` 0, each kept at its `taus`: the strength thresholds, in those units).
//!
//! A row is one track under one config: the number of truth onsets of each stream (kick, snare, hat,
//! notes against the harmonic stream; a stream without truth has `null`) and, per stream and per tau,
//! `[estimated, matched]` at 50 ms, one to one. The table is every candidate peak of one `new` config
//! at tau 0: `key  dataset  group  stream  ln(strength)  matched` (matched: a truth onset of the
//! stream's class within 50 ms).

#[path = "support/metrics.rs"]
mod metrics;

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result, bail};
use chart_analyzer::Params;
use chart_analyzer::back::stream_odf_scaled;
use chart_analyzer::front::FPS;
use chart_analyzer::ndimage::gaussian_filter1d;
use chart_analyzer::np::percentile;
use chart_analyzer::np::round_to;
use chart_analyzer::operators::peak_pick;
use serde_json::{Value, json};

const WINDOW: f64 = metrics::ONSET_WINDOW;

/// The stream as the analyzer made it up to CP3 (the comparison base of the C2a calibration): smoothed,
/// divided by its 98th percentile and capped at 1.5, picked with a floor of 0.2.
const OLD_FLOOR: f32 = 0.2;
fn old_odf(raw: &[f64], sigma: f64) -> Vec<f64> {
    let smooth: Vec<f64> = gaussian_filter1d(raw, sigma)
        .iter()
        .map(|&v| f64::from(v as f32))
        .collect();
    let reference = if smooth.iter().any(|&v| v > 0.0) {
        percentile(&smooth, 98.0)
    } else {
        1.0
    };
    let divisor = (reference + chart_analyzer::front::EPS) as f32;
    smooth
        .iter()
        .map(|&v| f64::from(v as f32 / divisor).min(1.5))
        .collect()
}

struct Track {
    key: String,
    dataset: String,
    group: String,
    /// kick, snare, hat, notes.
    truth: [Option<Vec<f64>>; 4],
    raw: [Vec<f64>; 4],
    voiced: Vec<bool>,
}

fn times(v: &Value) -> Vec<f64> {
    v.as_array()
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default()
}

fn load(json_path: &Path) -> Result<Option<Track>> {
    let doc: Value = serde_json::from_slice(&fs::read(json_path)?)?;
    let raw_path = json_path.with_extension("raw");
    if !raw_path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(&raw_path)?;
    let nf = u32::from_le_bytes(bytes[0..4].try_into()?) as usize;
    let curve = |k: usize| -> Vec<f64> {
        (0..nf)
            .map(|i| {
                let at = 4 + 4 * (k * nf + i);
                f64::from(f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()))
            })
            .collect()
    };
    let raw = [curve(0), curve(1), curve(2), curve(3)];
    let voiced = bytes[4 + 16 * nf..4 + 17 * nf]
        .iter()
        .map(|&b| b != 0)
        .collect();
    let on = &doc["onsets"];
    let mut truth: [Option<Vec<f64>>; 4] = [None, None, None, None];
    if let Some(d) = on["drums"].as_array() {
        for k in 0..3 {
            let t = times(&d[k]);
            if !t.is_empty() {
                truth[k] = Some(t);
            }
        }
    }
    let notes = times(&on["notes"]);
    if !notes.is_empty() {
        truth[3] = Some(metrics::merge_close(&notes, 0.03));
    }
    Ok(Some(Track {
        key: doc["key"].as_str().unwrap_or_default().into(),
        dataset: doc["dataset"].as_str().unwrap_or_default().into(),
        group: doc["group"].as_str().unwrap_or_default().into(),
        truth,
        raw,
        voiced,
    }))
}

fn floats(v: &Value, n: usize) -> Option<Vec<f64>> {
    let a: Vec<f64> = v.as_array()?.iter().filter_map(Value::as_f64).collect();
    (a.len() == n).then_some(a)
}

fn matched(truth: &[f64], est: &[f64]) -> usize {
    let mut t = truth.to_vec();
    t.sort_by(f64::total_cmp);
    metrics::match_events(&t, est, WINDOW).len()
}

fn near(sorted: &[f64], t: f64) -> bool {
    let i = sorted.partition_point(|&x| x < t - WINDOW);
    sorted.get(i).is_some_and(|&x| x <= t + WINDOW)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some("run") {
        bail!("c2_onsets run --dump DIR --configs FILE --out FILE");
    }
    let arg = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
    let dump: PathBuf = arg("--dump").context("--dump")?.into();
    let configs: Vec<Value> =
        serde_json::from_slice(&fs::read(arg("--configs").context("--configs")?)?)?;
    let out: PathBuf = arg("--out").context("--out")?.into();
    let workers: usize = arg("--workers").map_or(Ok(6), |s| s.parse())?;
    let table_config: Vec<String> =
        arg("--table-config").map_or(vec![], |s| s.split(',').map(String::from).collect());
    let table_path = arg("--table");
    let mut files: Vec<PathBuf> = fs::read_dir(&dump)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    let sink = Mutex::new(std::io::BufWriter::new(fs::File::create(&out)?));
    let table = Mutex::new(table_path.as_ref().map(fs::File::create).transpose()?);
    let next = AtomicUsize::new(0);
    let base = Params::default();
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = files.get(i) else { return };
                    let Ok(Some(t)) = load(path) else { continue };
                    for cfg in &configs {
                        let name = cfg["name"].as_str().unwrap_or_default();
                        let sigma = cfg["sigma"].as_f64().unwrap_or(base.odf_sigma);
                        let gaps = floats(&cfg["gaps"], 4).unwrap_or(base.pick_gaps.to_vec());
                        let delta = cfg["delta"].as_f64().unwrap_or(f64::from(base.pick_delta));
                        let average = cfg["average"].as_f64().unwrap_or(base.pick_average);
                        let mut per_stream = vec![];
                        for k in 0..4 {
                            let Some(truth) = &t.truth[k] else {
                                per_stream.push(Value::Null);
                                continue;
                            };
                            let mut rows: Vec<Value> = vec![];
                            if cfg["mode"] == "old" {
                                let floor =
                                    floats(&cfg["floor"], 4).map_or(OLD_FLOOR, |f| f[k] as f32);
                                let odf = old_odf(&t.raw[k], sigma);
                                let w = 1.max((gaps[k] * FPS) as usize);
                                let avg = 3.max((average * 2.0 * FPS) as usize);
                                let est: Vec<f64> = peak_pick(&odf, w, avg, delta as f32, floor)
                                    .iter()
                                    .map(|&i| round_to(i as f64 / FPS, 3))
                                    .collect();
                                rows.push(json!([est.len(), matched(truth, &est)]));
                            } else {
                                let odf = stream_odf_scaled(&t.raw[k], &t.voiced, sigma);
                                let w = 1.max((gaps[k] * FPS) as usize);
                                let avg = 3.max((average * 2.0 * FPS) as usize);
                                let peaks = peak_pick(&odf, w, avg, delta as f32, 0.0);
                                let taus = if cfg["taus"][0].is_array() {
                                    floats_any(&cfg["taus"][k])
                                } else {
                                    floats_any(&cfg["taus"])
                                };
                                let est_at = |tau: f64| -> Vec<f64> {
                                    peaks
                                        .iter()
                                        .filter(|&&i| odf[i] >= tau)
                                        .map(|&i| round_to(i as f64 / FPS, 3))
                                        .collect()
                                };
                                for &tau in &taus {
                                    let est = est_at(tau);
                                    rows.push(json!([est.len(), matched(truth, &est)]));
                                }
                                if table_config.iter().any(|c| c == name)
                                    && let Some(f) = table.lock().unwrap().as_mut()
                                {
                                    let mut sorted = truth.clone();
                                    sorted.sort_by(f64::total_cmp);
                                    for &i in &peaks {
                                        if odf[i] > 0.0 {
                                            let y = near(&sorted, round_to(i as f64 / FPS, 3));
                                            let _ = writeln!(
                                                f,
                                                "{name}\t{}\t{}\t{}\t{k}\t{:.5}\t{}",
                                                t.key,
                                                t.dataset,
                                                t.group,
                                                odf[i].ln(),
                                                u8::from(y)
                                            );
                                        }
                                    }
                                }
                            }
                            per_stream.push(Value::Array(rows));
                        }
                        let n_truth: Vec<Value> = t
                            .truth
                            .iter()
                            .map(|x| x.as_ref().map_or(Value::Null, |v| json!(v.len())))
                            .collect();
                        let row = json!({"config": name, "key": t.key, "dataset": t.dataset,
                            "group": t.group, "n_truth": n_truth, "streams": per_stream});
                        let _ = writeln!(sink.lock().unwrap(), "{row}");
                    }
                }
            });
        }
    });
    sink.lock().unwrap().flush()?;
    let _: BTreeMap<(), ()> = BTreeMap::new();
    Ok(())
}

fn floats_any(v: &Value) -> Vec<f64> {
    v.as_array()
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default()
}
