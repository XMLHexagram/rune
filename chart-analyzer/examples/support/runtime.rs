//! Runtime and memory: the clocks of `eval`, `eval one FILE` (analyse one file in this process and
//! print its CPU time and peak memory as JSON) and `eval ab BIN_A BIN_B` (the runtime gate).
//!
//! `ab` runs the two binaries (two builds of `eval`) one track at a time, on one worker,
//! alternating which goes first (A B, then B A, ...), each track in a fresh process, so that the
//! peak memory (`ru_maxrss` of that process) belongs to the track and a drift of the machine's
//! load hits both arms alike. It prints the per-track CPU of each arm (the median over rounds),
//! their ratio, and the peak memory; the ceiling is 1.5 times the baseline (plan-v4:197).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use chart_analyzer::analyze_file_with;
use fsio::FsIo;
use serde_json::{Value, json};

use super::metrics;
use super::params_set;

/// The CPU time (user and system) this thread has used, in seconds.
pub fn thread_cpu_seconds() -> f64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `ts` is a valid timespec for the call to fill.
    let ok = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    if ok == 0 {
        ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9
    } else {
        f64::NAN
    }
}

/// The peak resident set size of the whole process, in MiB.
pub fn peak_rss_mib() -> f64 {
    // SAFETY: an all-zero `rusage` is a valid value, and the call fills it.
    let mut ru: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: `ru` is valid for the call to fill.
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut ru) };
    // Bytes on macOS, KiB elsewhere.
    let unit = if cfg!(target_os = "macos") {
        1.0
    } else {
        1024.0
    };
    ru.ru_maxrss as f64 * unit / (1024.0 * 1024.0)
}

fn values(args: &[String], name: &str) -> Vec<String> {
    args.windows(2)
        .filter(|w| w[0] == name)
        .map(|w| w[1].clone())
        .collect()
}

/// `eval one FILE [--set name=value]...`: one JSON line on stdout.
pub fn one(args: &[String]) -> Result<()> {
    let file = args
        .iter()
        .find(|a| !a.starts_with("--") && !a.contains('='))
        .context("usage: eval one FILE [--set name=value]...")?;
    let params = params_set::with_sets(&values(args, "--set"))?;
    let (cpu0, wall0) = (thread_cpu_seconds(), Instant::now());
    let chart = analyze_file_with(
        &FsIo::new(),
        Path::new(file),
        &AtomicBool::new(false),
        &params,
    )?;
    let (cpu, wall) = (thread_cpu_seconds() - cpu0, wall0.elapsed().as_secs_f64());
    let mut stable = chart.clone();
    stable.analysis_seconds = 0.0;
    let fnv = metrics::fnv1a(&serde_json::to_vec(&stable)?);
    println!(
        "{}",
        json!({
            "audio": file,
            "duration": chart.duration,
            "cpu_seconds": cpu,
            "wall_seconds": wall,
            "max_rss_mib": peak_rss_mib(),
            "chart_fnv": format!("{fnv:016x}"),
        })
    );
    Ok(())
}

fn run_arm(bin: &Path, file: &str) -> Result<Value> {
    let out = Command::new(bin)
        .args(["one", file])
        .output()
        .with_context(|| bin.display().to_string())?;
    if !out.status.success() {
        bail!(
            "{} failed on {file}: {}",
            bin.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}

/// `eval ab BIN_A BIN_B (--audio FILE)... [--rounds N] [--out FILE]`.
pub fn ab(args: &[String]) -> Result<()> {
    let bins: Vec<PathBuf> = args
        .iter()
        .take_while(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .collect();
    let [a, b] = bins.as_slice() else {
        bail!("usage: eval ab BIN_A BIN_B (--audio FILE)... [--rounds N] [--out FILE]");
    };
    let audio = values(args, "--audio");
    if audio.is_empty() {
        bail!("give at least one --audio FILE");
    }
    let rounds: usize = values(args, "--rounds")
        .first()
        .map_or(Ok(2), |r| r.parse())?;
    let mut out = String::from(
        "| track | audio s | A cpu s | B cpu s | B/A | A rss MiB | B rss MiB | same chart |\n|---|---|---|---|---|---|---|---|\n",
    );
    let (mut sum_a, mut sum_b) = (0.0, 0.0);
    for file in &audio {
        let (mut cpu, mut rss) = ([vec![], vec![]], [vec![], vec![]]);
        let (mut duration, mut fnv) = (0.0, [String::new(), String::new()]);
        for r in 0..rounds {
            // A B, then B A, ...: which goes first alternates.
            let order = if r % 2 == 0 { [0, 1] } else { [1, 0] };
            for arm in order {
                let v = run_arm(if arm == 0 { a } else { b }, file)?;
                cpu[arm].push(v["cpu_seconds"].as_f64().unwrap_or(f64::NAN));
                rss[arm].push(v["max_rss_mib"].as_f64().unwrap_or(f64::NAN));
                duration = v["duration"].as_f64().unwrap_or(0.0);
                fnv[arm] = v["chart_fnv"].as_str().unwrap_or("").to_string();
            }
        }
        let med = |v: &[f64]| metrics::median(v).unwrap_or(f64::NAN);
        let max = |v: &[f64]| v.iter().copied().fold(f64::NAN, f64::max);
        let (ca, cb) = (med(&cpu[0]), med(&cpu[1]));
        sum_a += ca;
        sum_b += cb;
        let name = Path::new(file)
            .file_name()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned());
        out.push_str(&format!(
            "| {name} | {duration:.0} | {ca:.2} | {cb:.2} | {:.3} | {:.0} | {:.0} | {} |\n",
            cb / ca,
            max(&rss[0]),
            max(&rss[1]),
            if fnv[0] == fnv[1] { "yes" } else { "NO" }
        ));
        eprintln!("{name}: A {ca:.2} s, B {cb:.2} s");
    }
    out.push_str(&format!(
        "\n{rounds} rounds per track, one worker, order alternating per round; CPU is the thread CPU of decode + analysis (median of the rounds), RSS the peak of the process that analysed the one track (maximum of the rounds). Total B/A = {:.3} (ceiling 1.5, plan-v4:197).\n",
        sum_b / sum_a
    ));
    if let Some(path) = values(args, "--out").first() {
        std::fs::write(path, &out)?;
    }
    print!("{out}");
    Ok(())
}
