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

use super::guard;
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

/// The one argument that is no flag and no flag's value.
fn positional(args: &[String]) -> Option<&String> {
    let mut skip = false;
    args.iter().find(|a| {
        if skip {
            skip = false;
            false
        } else if a.starts_with("--") {
            skip = true;
            false
        } else {
            true
        }
    })
}

/// The flags that open the pinned split, as `eval one` and `eval ab` take them.
const GUARD_FLAGS: [&str; 3] = ["--split", "--split-file", "--manifest"];

/// The guard of the runtime tools (design §2.1): the pinned split opened from `--split dev
/// --split-file FILE --manifest FILE` (all three), and every `file` a dev track of it, by the
/// path the split file spells. Nothing is read before this passes.
fn dev_only(args: &[String], files: &[&str]) -> Result<()> {
    let first = |name: &str| values(args, name).into_iter().next();
    let pinned = guard::open(
        first("--split").as_deref(),
        first("--split-file").as_deref().map(Path::new),
        first("--manifest").as_deref().map(Path::new),
    )?;
    check_files(&pinned, files)
}

/// Every file is a dev track of the split.
fn check_files(pinned: &guard::Pinned, files: &[&str]) -> Result<()> {
    pinned.check_rows(files.iter().copied(), false)
}

/// `eval one FILE [--set name=value]... --split dev --split-file FILE --manifest FILE`: one JSON
/// line on stdout.
pub fn one(args: &[String]) -> Result<()> {
    let file = positional(args).context(
        "usage: eval one FILE [--set name=value]... --split dev --split-file FILE --manifest FILE",
    )?;
    dev_only(args, &[file])?;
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

fn run_arm(bin: &Path, file: &str, guard_args: &[String]) -> Result<Value> {
    let out = Command::new(bin)
        .args(["one", file])
        .args(guard_args)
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

/// `eval ab BIN_A BIN_B (--audio FILE)... [--rounds N] [--out FILE] --split dev --split-file FILE
/// --manifest FILE`. The files must be dev tracks; the arms get the same flags.
pub fn ab(args: &[String]) -> Result<()> {
    let bins: Vec<PathBuf> = args
        .iter()
        .take_while(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .collect();
    let [a, b] = bins.as_slice() else {
        bail!(
            "usage: eval ab BIN_A BIN_B (--audio FILE)... [--rounds N] [--out FILE] --split dev --split-file FILE --manifest FILE"
        );
    };
    let audio = values(args, "--audio");
    if audio.is_empty() {
        bail!("give at least one --audio FILE");
    }
    dev_only(args, &audio.iter().map(String::as_str).collect::<Vec<_>>())?;
    let guard_args: Vec<String> = GUARD_FLAGS
        .iter()
        .flat_map(|f| {
            values(args, f)
                .into_iter()
                .next()
                .map(|v| [f.to_string(), v])
        })
        .flatten()
        .collect();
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
                let v = run_arm(if arm == 0 { a } else { b }, file, &guard_args)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn the_file_of_one_is_the_one_argument_that_is_no_flag_or_value() {
        let a = args(&[
            "--split",
            "dev",
            "x.wav",
            "--set",
            "a=1",
            "--manifest",
            "m.json",
        ]);
        assert_eq!(positional(&a).map(String::as_str), Some("x.wav"));
        assert!(positional(&args(&["--split", "dev"])).is_none());
    }

    #[test]
    fn a_file_that_is_not_a_dev_track_is_refused() {
        let p = guard::Pinned::of_dev_tracks(&["/a.wav"]);
        assert!(check_files(&p, &["/a.wav"]).is_ok());
        assert!(check_files(&p, &["/b.wav"]).is_err());
        assert!(check_files(&p, &["/a.wav", "/b.wav"]).is_err());
    }

    #[test]
    fn one_and_ab_refuse_without_the_pinned_dev_split() {
        // No flag at all, another split, a missing split file or manifest: each is refused before
        // any audio is read (the file does not exist, and the error is not about it).
        for list in [
            vec!["/nonexistent/x.wav"],
            vec![
                "/nonexistent/x.wav",
                "--split",
                if guard::test_allowed() {
                    "excluded"
                } else {
                    "test"
                },
                "--split-file",
                "/s",
                "--manifest",
                "/m",
            ],
            vec![
                "/nonexistent/x.wav",
                "--split",
                "all",
                "--split-file",
                "/s",
                "--manifest",
                "/m",
            ],
            vec!["/nonexistent/x.wav", "--split", "dev", "--manifest", "/m"],
            vec!["/nonexistent/x.wav", "--split", "dev", "--split-file", "/s"],
        ] {
            let a = args(&list);
            let e = one(&a).unwrap_err().to_string();
            assert!(
                e.contains("--split") || e.contains("--manifest") || e.contains("refused"),
                "{list:?}: {e}"
            );
            let mut ab_args = args(&["/bin/true", "/bin/true", "--audio"]);
            ab_args.extend(a);
            let e = ab(&ab_args).unwrap_err().to_string();
            assert!(!e.contains("failed on"), "{list:?}: {e}");
        }
        // Hash-checked files: neither is the frozen one.
        let dir = std::env::temp_dir().join(format!("runtime-guard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (m, s) = (dir.join("manifest.json"), dir.join("split.json"));
        std::fs::write(&m, "[]").unwrap();
        std::fs::write(&s, r#"{"assignments": {"/a.wav": "dev"}}"#).unwrap();
        let a = args(&[
            "/a.wav",
            "--split",
            "dev",
            "--split-file",
            s.to_str().unwrap(),
            "--manifest",
            m.to_str().unwrap(),
        ]);
        let e = one(&a).unwrap_err().to_string();
        assert!(e.contains("not the frozen manifest"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
