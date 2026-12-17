//! `eval holm --family 4 --min-gain 0.002 --alpha 0.025 [--excluded FACTOR]... FILE...`: the Holm
//! step-down of Wave B (`P5-PARAMS.md#wave-b`) over the exports of `eval select --export-oof`.
//!
//! Each FILE is the out-of-fold estimate of one factor: `factor`, `draws` (the gain of each draw of
//! the group bootstrap) and, when `eval select` wrote it, `outcome`. For a factor `i`:
//!
//! - the one-sided null is H0: gain_i <= `--min-gain` (0.002);
//! - its empirical p-value is `p_i = (1 + #{draw <= min_gain}) / (B + 1)`, `B` the number of draws;
//! - a factor is **absent** (p = 1) when it has no draws, when its `outcome` is not `D (fit)`
//!   (no response, underpowered, no stable choice, no estimate) or when `--excluded` names it
//!   (an end point of the grid, which the protocol refuses). Its place in the family stays: the
//!   family size is `--family` (4), never the number of files, so that a factor that drops out
//!   makes no other one easier;
//! - the p-values go in ascending order (ties by factor name); the factor of rank `k` (from 1) is
//!   rejected when `p <= alpha / (m - k + 1)` and every factor before it was rejected too: the
//!   first one that is not stops the procedure.
//!
//! The output is one line per factor, then the exit status is 0 whatever the verdicts are.
//! `lo95 > min_gain` and the gates are other conditions of the acceptance; this command reads
//! only the family-wise one.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::Value;

/// The factors that a verdict says `reject` of, in the order of the files.
#[derive(Clone, Debug, PartialEq)]
pub struct Factor {
    pub name: String,
    /// The gain of each bootstrap draw; empty when there is no estimate.
    pub draws: Vec<f64>,
    /// Why the factor takes no part (p = 1), when it does not.
    pub absent: Option<String>,
}

/// The verdict of the step-down for one factor.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub name: String,
    pub p: f64,
    /// 1-based position in the ascending order of p.
    pub rank: usize,
    /// `alpha / (m - rank + 1)`.
    pub threshold: f64,
    pub reject: bool,
    pub absent: Option<String>,
}

/// `p = (1 + #{draw <= min_gain}) / (B + 1)`: the smoothed share of the draws at or below the
/// gain that the null allows. No draws is p = 1.
pub fn p_value(draws: &[f64], min_gain: f64) -> f64 {
    if draws.is_empty() {
        return 1.0;
    }
    let at_or_below = draws.iter().filter(|&&d| d <= min_gain).count();
    (1 + at_or_below) as f64 / (draws.len() + 1) as f64
}

/// The Holm step-down over `factors` in a family of fixed size `family`.
///
/// A factor that is absent has p = 1. Ranks are 1-based in ascending p (ties by name, so that the
/// order does not depend on the order of the files); the threshold of rank `k` is
/// `alpha / (family - k + 1)`; the first factor whose p is above its threshold stops the
/// procedure, and no later one is rejected even when its own p is below its threshold.
pub fn holm(factors: &[Factor], family: usize, min_gain: f64, alpha: f64) -> Result<Vec<Verdict>> {
    if family == 0 {
        bail!("--family is at least 1");
    }
    if factors.len() > family {
        bail!(
            "{} factors are given for a family of {family}: the family size is fixed, never grown",
            factors.len()
        );
    }
    let mut names: Vec<&str> = factors.iter().map(|f| f.name.as_str()).collect();
    names.sort_unstable();
    if names.windows(2).any(|w| w[0] == w[1]) {
        bail!("a factor is given twice");
    }
    let mut rows: Vec<(usize, f64)> = factors
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let p = if f.absent.is_some() {
                1.0
            } else {
                p_value(&f.draws, min_gain)
            };
            (i, p)
        })
        .collect();
    rows.sort_by(|a, b| {
        a.1.total_cmp(&b.1)
            .then_with(|| factors[a.0].name.cmp(&factors[b.0].name))
    });
    let mut stopped = false;
    let mut out: Vec<(usize, Verdict)> = vec![];
    for (k, (i, p)) in rows.into_iter().enumerate() {
        let rank = k + 1;
        let threshold = alpha / (family - rank + 1) as f64;
        let f = &factors[i];
        let reject = !stopped && f.absent.is_none() && p <= threshold;
        if !reject {
            stopped = true;
        }
        out.push((
            i,
            Verdict {
                name: f.name.clone(),
                p,
                rank,
                threshold,
                reject,
                absent: f.absent.clone(),
            },
        ));
    }
    // Back in the order of the files.
    out.sort_by_key(|(i, _)| *i);
    Ok(out.into_iter().map(|(_, v)| v).collect())
}

/// The factor of an export of `eval select --export-oof`.
fn read_factor(path: &Path, excluded: &[String]) -> Result<Factor> {
    let text = fs::read_to_string(path).with_context(|| format!("{}", path.display()))?;
    let v: Value =
        serde_json::from_str(&text).with_context(|| format!("{} is not JSON", path.display()))?;
    let name = v["factor"]
        .as_str()
        .with_context(|| format!("{}: no `factor`", path.display()))?
        .to_string();
    let draws: Vec<f64> = v["draws"]
        .as_array()
        .with_context(|| format!("{}: no `draws`", path.display()))?
        .iter()
        .map(|d| {
            d.as_f64()
                .with_context(|| format!("{}: a draw is not a number", path.display()))
        })
        .collect::<Result<_>>()?;
    let outcome = v["outcome"].as_str();
    let absent = if excluded.contains(&name) {
        Some("excluded (an end point of the grid)".to_string())
    } else if draws.is_empty() {
        Some("no out-of-fold estimate".to_string())
    } else {
        outcome
            .filter(|o| *o != "D (fit)")
            .map(|o| format!("outcome {o}"))
    };
    Ok(Factor {
        name,
        draws,
        absent,
    })
}

/// One line of the output.
pub fn line(v: &Verdict, family: usize) -> String {
    let verdict = if v.reject { "reject" } else { "not rejected" };
    let note = v
        .absent
        .as_ref()
        .map_or(String::new(), |why| format!(" (p = 1: {why})"));
    format!(
        "holm {}: p = {:.6}, rank {} of {family}, threshold {:.6}: {verdict}{note}",
        v.name, v.p, v.rank, v.threshold
    )
}

/// `eval holm`. Prints one line per factor.
pub fn run(args: &[String]) -> Result<()> {
    let (mut family, mut min_gain, mut alpha) = (None::<usize>, None::<f64>, None::<f64>);
    let (mut files, mut excluded) = (vec![], vec![]);
    let mut it = args.iter();
    while let Some(k) = it.next() {
        let mut val = |what: &str| {
            it.next()
                .cloned()
                .with_context(|| format!("{k} needs {what}"))
        };
        match k.as_str() {
            "--family" => family = Some(val("a number")?.parse()?),
            "--min-gain" => min_gain = Some(val("a number")?.parse()?),
            "--alpha" => alpha = Some(val("a number")?.parse()?),
            "--excluded" => excluded.push(val("a factor")?),
            other if other.starts_with("--") => bail!("unknown option {other}"),
            file => files.push(file.to_string()),
        }
    }
    let usage = "usage: eval holm --family M --min-gain G --alpha A [--excluded FACTOR]... FILE...";
    let (Some(family), Some(min_gain), Some(alpha)) = (family, min_gain, alpha) else {
        bail!("--family, --min-gain and --alpha are all needed (none has a default); {usage}");
    };
    if files.is_empty() {
        bail!("{usage}");
    }
    let factors: Vec<Factor> = files
        .iter()
        .map(|f| read_factor(Path::new(f), &excluded))
        .collect::<Result<_>>()?;
    for name in &excluded {
        if !factors.iter().any(|f| &f.name == name) {
            bail!("--excluded {name}: no file of that factor");
        }
    }
    let verdicts = holm(&factors, family, min_gain, alpha)?;
    for v in &verdicts {
        println!("{}", line(v, family));
    }
    println!(
        "holm family {family}, {} present, min-gain {min_gain}, alpha {alpha}: {} rejected",
        verdicts.len(),
        verdicts.iter().filter(|v| v.reject).count()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN_GAIN: f64 = 0.002;
    const ALPHA: f64 = 0.025;

    /// `b` draws of which exactly `at_or_below` are at or below the null gain.
    fn draws(b: usize, at_or_below: usize) -> Vec<f64> {
        (0..b)
            .map(|i| if i < at_or_below { 0.0 } else { 0.01 })
            .collect()
    }

    fn factor(name: &str, b: usize, at_or_below: usize) -> Factor {
        Factor {
            name: name.into(),
            draws: draws(b, at_or_below),
            absent: None,
        }
    }

    #[test]
    fn the_p_value_is_the_smoothed_share_at_or_below_the_null() {
        let d = [0.0, 0.002, 0.0021, 0.01];
        // 0.0 and 0.002 are at or below: (1 + 2) / (4 + 1).
        assert_eq!(p_value(&d, MIN_GAIN), 3.0 / 5.0);
        // None at or below: 1 / (B + 1), never 0.
        assert_eq!(p_value(&[0.01, 0.02, 0.03], MIN_GAIN), 1.0 / 4.0);
        // All at or below: 1.
        assert_eq!(p_value(&[0.0, -0.1], MIN_GAIN), 1.0);
        // No draws: no evidence.
        assert_eq!(p_value(&[], MIN_GAIN), 1.0);
        // B = 10000 resolves 1e-4, under the strictest threshold, 0.025 / 4.
        assert_eq!(p_value(&draws(10_000, 0), MIN_GAIN), 1.0 / 10_001.0);
        const { assert!(1.0 / 10_001.0 < ALPHA / 4.0) };
    }

    #[test]
    fn four_factors_by_hand_to_the_last_bit() {
        // B = 1000, so p = (1 + k) / 1001: counts 0, 3, 9 and 40 at or below.
        let fs = [
            factor("compression", 1000, 40),
            factor("raw_mid.lag", 1000, 3),
            factor("raw_harmonic.lag", 1000, 0),
            factor("chroma_compression", 1000, 9),
        ];
        let v = holm(&fs, 4, MIN_GAIN, ALPHA).unwrap();
        // The order of the files is kept.
        let names: Vec<&str> = v.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "compression",
                "raw_mid.lag",
                "raw_harmonic.lag",
                "chroma_compression"
            ]
        );
        let by = |n: &str| v.iter().find(|v| v.name == n).unwrap();
        // p, written out: 41/1001, 4/1001, 1/1001, 10/1001.
        assert_eq!(by("compression").p, 41.0 / 1001.0);
        assert_eq!(by("raw_mid.lag").p, 4.0 / 1001.0);
        assert_eq!(by("raw_harmonic.lag").p, 1.0 / 1001.0);
        assert_eq!(by("chroma_compression").p, 10.0 / 1001.0);
        // Ranks 1..4 with 0.025 / 4, / 3, / 2 and / 1.
        assert_eq!(by("raw_harmonic.lag").rank, 1);
        assert_eq!(by("raw_harmonic.lag").threshold, 0.025 / 4.0);
        assert_eq!(by("raw_mid.lag").rank, 2);
        assert_eq!(by("raw_mid.lag").threshold, 0.025 / 3.0);
        assert_eq!(by("chroma_compression").rank, 3);
        assert_eq!(by("chroma_compression").threshold, 0.025 / 2.0);
        assert_eq!(by("compression").rank, 4);
        assert_eq!(by("compression").threshold, 0.025);
        // 1/1001 <= 0.00625, 4/1001 <= 0.00833, 10/1001 <= 0.0125 (0.00999), 41/1001 = 0.04096 > 0.025.
        assert!(by("raw_harmonic.lag").reject);
        assert!(by("raw_mid.lag").reject);
        assert!(by("chroma_compression").reject);
        assert!(!by("compression").reject);
    }

    #[test]
    fn the_step_down_stops_at_the_first_factor_it_does_not_reject() {
        // Counts 0, 9, 10, 40 of 1000: p = 1/1001, 10/1001, 11/1001, 41/1001. Rank 2 has
        // 0.00999 > 0.025 / 3 = 0.00833, so it fails; rank 3 has 0.01099 < 0.025 / 2 = 0.0125 but
        // the procedure has stopped.
        let fs = [
            factor("a", 1000, 0),
            factor("b", 1000, 9),
            factor("c", 1000, 10),
            factor("d", 1000, 40),
        ];
        let v = holm(&fs, 4, MIN_GAIN, ALPHA).unwrap();
        assert_eq!(
            v.iter().map(|v| v.reject).collect::<Vec<_>>(),
            [true, false, false, false]
        );
        assert!(v[2].p <= v[2].threshold, "rank 3 would pass by itself");
    }

    #[test]
    fn a_missing_factor_keeps_its_place_in_the_family() {
        // Three files of a family of four: the thresholds are 0.025 / 4, / 3, / 2 as with four
        // (not / 3, / 2, / 1 as a family of three would give).
        let fs = [
            factor("a", 10_000, 0),
            factor("b", 10_000, 0),
            factor("c", 10_000, 0),
        ];
        let v = holm(&fs, 4, MIN_GAIN, ALPHA).unwrap();
        // Ties by name: a, b, c.
        assert_eq!(
            v.iter().map(|v| (v.rank, v.threshold)).collect::<Vec<_>>(),
            [(1, 0.025 / 4.0), (2, 0.025 / 3.0), (3, 0.025 / 2.0)]
        );
        // A p-value that a family of three would reject at its first rank (0.025 / 3) but a
        // family of four does not.
        let between = [Factor {
            name: "x".into(),
            draws: draws(1000, 7),
            absent: None,
        }];
        // p = 8 / 1001 = 0.00799: above 0.025 / 4 = 0.00625, under 0.025 / 3 = 0.00833.
        let four = holm(&between, 4, MIN_GAIN, ALPHA).unwrap();
        let three = holm(&between, 3, MIN_GAIN, ALPHA).unwrap();
        assert!(!four[0].reject && three[0].reject);
        // More files than the family is an error, never a larger family.
        let five: Vec<Factor> = (0..5).map(|i| factor(&format!("f{i}"), 100, 0)).collect();
        assert!(holm(&five, 4, MIN_GAIN, ALPHA).is_err());
        assert!(
            holm(
                &[factor("a", 10, 0), factor("a", 10, 0)],
                4,
                MIN_GAIN,
                ALPHA
            )
            .is_err()
        );
    }

    #[test]
    fn an_absent_factor_has_p_one_and_is_never_rejected_nor_makes_the_next_easier() {
        let mut gone = factor("gone", 10_000, 0);
        gone.absent = Some("outcome none (underpowered)".into());
        let fs = [gone, factor("a", 10_000, 0)];
        let v = holm(&fs, 4, MIN_GAIN, ALPHA).unwrap();
        assert_eq!(v[0].p, 1.0);
        assert!(!v[0].reject);
        // The factor that has an estimate takes rank 1.
        assert_eq!((v[1].rank, v[1].threshold), (1, 0.025 / 4.0));
        assert!(v[1].reject);
        // Without draws, a factor is as absent.
        let empty = Factor {
            name: "e".into(),
            draws: vec![],
            absent: None,
        };
        let v = holm(&[empty], 4, MIN_GAIN, ALPHA).unwrap();
        assert_eq!((v[0].p, v[0].reject), (1.0, false));
    }

    #[test]
    fn the_files_are_read_and_the_exclusions_and_non_fits_are_absent() {
        let dir = std::env::temp_dir().join(format!("holm-files-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, outcome: Option<&str>, d: &[f64]| {
            let mut doc = serde_json::json!({"factor": name, "draws": d});
            if let Some(o) = outcome {
                doc["outcome"] = serde_json::json!(o);
            }
            let path = dir.join(format!("{name}.json"));
            fs::write(&path, doc.to_string()).unwrap();
            path
        };
        let big = vec![0.01; 100];
        let fit = write("fit", Some("D (fit)"), &big);
        let plain = write("plain", None, &big);
        let weak = write(
            "weak",
            Some("none (underpowered: beat_f, 2 candidates)"),
            &big,
        );
        let empty = write("empty", Some("D (fit)"), &[]);
        let edge = write("edge", Some("D (fit)"), &big);
        let ex = vec!["edge".to_string()];
        assert_eq!(read_factor(&fit, &ex).unwrap().absent, None);
        assert_eq!(read_factor(&plain, &ex).unwrap().absent, None);
        assert!(read_factor(&weak, &ex).unwrap().absent.is_some());
        assert!(read_factor(&empty, &ex).unwrap().absent.is_some());
        assert!(read_factor(&edge, &ex).unwrap().absent.is_some());
        assert_eq!(read_factor(&fit, &ex).unwrap().draws.len(), 100);
        // The command: the options are all needed, a name that is not a file is refused.
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let p = |f: &Path| f.display().to_string();
        let mut ok = s(&["--family", "4", "--min-gain", "0.002", "--alpha", "0.025"]);
        ok.push(p(&fit));
        assert!(run(&ok).is_ok());
        assert!(run(&s(&["--family", "4"])).is_err());
        let mut bad = ok.clone();
        bad.extend(s(&["--excluded", "nobody"]));
        assert!(run(&bad).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_line_says_the_p_the_rank_and_the_verdict() {
        let v = holm(&[factor("a", 10_000, 0)], 4, MIN_GAIN, ALPHA).unwrap();
        assert_eq!(
            line(&v[0], 4),
            "holm a: p = 0.000100, rank 1 of 4, threshold 0.006250: reject"
        );
        let mut gone = factor("g", 100, 0);
        gone.absent = Some("excluded".into());
        let v = holm(&[gone], 4, MIN_GAIN, ALPHA).unwrap();
        assert_eq!(
            line(&v[0], 4),
            "holm g: p = 1.000000, rank 1 of 4, threshold 0.006250: not rejected (p = 1: excluded)"
        );
    }
}
