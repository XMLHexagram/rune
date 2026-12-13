// The `report` command of `diag_onset`: the rows of `run` and `synth` as Markdown. Included into
// `diag_onset.rs` (it uses its helpers), not an example of its own.

fn at(row: &Value, pointer: &str) -> Option<f64> {
    row.pointer(pointer).and_then(Value::as_f64)
}

/// `mean [lo, hi]` of `values` (bootstrap 95 % interval over tracks), or `–`.
fn mean_ci(values: &[f64], seed_text: &str, digits: usize) -> String {
    let Some(mean) = metrics::mean(values) else {
        return "–".into();
    };
    let seed = metrics::fnv1a(seed_text.as_bytes());
    match metrics::mean_ci(values, BOOTSTRAP_REPS, seed) {
        Some((lo, hi)) if values.len() > 1 => {
            format!("{mean:.digits$} [{lo:.digits$}, {hi:.digits$}]")
        }
        _ => format!("{mean:.digits$}"),
    }
}

fn mean_of(values: &[f64], digits: usize) -> String {
    metrics::mean(values).map_or("–".into(), |m| format!("{m:.digits$}"))
}

fn rows_where(rows: &[Value], f: impl Fn(&Value) -> bool) -> Vec<&Value> {
    rows.iter().filter(|r| f(r)).collect()
}

fn base_name(row: &Value) -> String {
    Path::new(str_field(row, "audio"))
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().into_owned())
}

/// The dev rows without an error.
fn good_rows(rows: &[Value]) -> Vec<Value> {
    rows.iter()
        .filter(|r| r.get("error").is_none() && str_field(r, "split") == "dev")
        .cloned()
        .collect()
}

fn onset_table(out: &mut String, smd: &[&Value]) {
    let names: Vec<String> = ["harmonic", "union", "mid"]
        .iter()
        .map(|s| (*s).to_string())
        .chain(CANDIDATES.iter().map(|s| (*s).to_string()))
        .collect();
    let _ = writeln!(
        out,
        "| member | onset F | P | R | events/s | F with the mid stream | ΔF of that vs today's union [CI] | ΔF vs `harmonic` | tracks better than `harmonic` |\n|---|---|---|---|---|---|---|---|---|"
    );
    for name in &names {
        let col = |what: &str| -> Vec<f64> {
            smd.iter()
                .filter_map(|r| at(r, &format!("/onset/{name}/{what}")))
                .collect()
        };
        let f = col("f");
        let with_mid: Vec<f64> = smd
            .iter()
            .filter_map(|r| at(r, &format!("/onset/{name}+mid/f")))
            .collect();
        let rate: Vec<f64> = match CANDIDATES.iter().position(|c| c == name) {
            Some(i) => smd
                .iter()
                .filter_map(|r| r.pointer("/ev_per_s")?.get(i)?.as_f64())
                .collect(),
            None => vec![],
        };
        let paired: Vec<f64> = smd
            .iter()
            .filter_map(|r| Some(at(r, &format!("/onset/{name}/f"))? - at(r, "/onset/harmonic/f")?))
            .collect();
        let better = paired.iter().filter(|&&d| d > 1e-12).count();
        let with_mid_delta: Vec<f64> = smd
            .iter()
            .filter_map(|r| {
                Some(at(r, &format!("/onset/{name}+mid/f"))? - at(r, "/onset/union/f")?)
            })
            .collect();
        let label = match name.as_str() {
            "harmonic" => "`harmonic` stream (today)".to_string(),
            "union" => "union = harmonic + mid, merged 30 ms (today's chart)".to_string(),
            "mid" => "`mid` stream".to_string(),
            c => format!("candidate `{c}`"),
        };
        let _ = writeln!(
            out,
            "| {label} | {} | {} | {} | {} | {} | {} | {} | {} |",
            mean_ci(&f, &format!("onset/{name}"), 3),
            mean_of(&col("p"), 3),
            mean_of(&col("r"), 3),
            mean_of(&rate, 2),
            if CANDIDATES.contains(&name.as_str()) {
                mean_ci(&with_mid, &format!("onset/{name}+mid"), 3)
            } else {
                "–".into()
            },
            if CANDIDATES.contains(&name.as_str()) {
                mean_ci(&with_mid_delta, &format!("onset/{name}+mid/d"), 3)
            } else {
                "–".into()
            },
            if name == "harmonic" {
                "–".into()
            } else {
                mean_ci(&paired, &format!("onset/d/{name}"), 3)
            },
            if name == "harmonic" {
                "–".into()
            } else {
                format!("{better} / {}", paired.len())
            },
        );
    }
    // The best member per track.
    let mut best_f = vec![];
    let mut wins = [0usize; K];
    for r in smd {
        let fs: Vec<f64> = CANDIDATES
            .iter()
            .filter_map(|c| at(r, &format!("/onset/{c}/f")))
            .collect();
        if fs.len() == K {
            let b = argmax_first(&fs);
            wins[b] += 1;
            best_f.push(fs[b]);
        }
    }
    let _ = writeln!(
        out,
        "\nBest of the five per track (an oracle, not a rule): mean onset F {}; the best one is {}.",
        mean_of(&best_f, 3),
        CANDIDATES
            .iter()
            .zip(wins)
            .map(|(c, n)| format!("`{c}` {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    // The committee's choice on the same tracks (those that have a committee).
    let chosen: Vec<(f64, f64)> = smd
        .iter()
        .filter_map(|r| {
            let sel = at(r, "/committee/selected")? as usize;
            Some((
                at(r, &format!("/onset/{}/f", CANDIDATES[sel.min(K - 1)]))?,
                at(r, "/onset/today/f")?,
            ))
        })
        .collect();
    let _ = writeln!(
        out,
        "\nOn the {} SMD tracks that have a committee, the events of the member the committee selects (with the tie resolution) give onset F {}, against {} for `today` on the same tracks.",
        chosen.len(),
        mean_of(&chosen.iter().map(|c| c.0).collect::<Vec<_>>(), 3),
        mean_of(&chosen.iter().map(|c| c.1).collect::<Vec<_>>(), 3),
    );
}

fn synth_table(out: &mut String, synth: &[Value]) {
    let _ = writeln!(
        out,
        "| song | drums | truth onsets | `harmonic` F | union F | {} |\n|---|---|---|---|---|{}",
        CANDIDATES
            .iter()
            .map(|c| format!("`{c}` F"))
            .collect::<Vec<_>>()
            .join(" | "),
        "---|".repeat(K)
    );
    for r in synth {
        let Some(n) = at(r, "/onset/n_truth") else {
            continue;
        };
        let cells: Vec<String> = CANDIDATES
            .iter()
            .map(|c| at(r, &format!("/onset/{c}/f")).map_or("–".into(), |v| format!("{v:.3}")))
            .collect();
        let _ = writeln!(
            out,
            "| {} | {} | {n} | {} | {} | {} |",
            str_field(r, "audio"),
            str_field(r, "drums"),
            at(r, "/onset/harmonic/f").map_or("–".into(), |v| format!("{v:.3}")),
            at(r, "/onset/union/f").map_or("–".into(), |v| format!("{v:.3}")),
            cells.join(" | ")
        );
    }
}

/// `(label, rows)` groups: each cell with a committee, then each drum tag, then all.
fn groups(rows: &[Value]) -> Vec<(String, Vec<&Value>)> {
    let with: Vec<&Value> = rows.iter().filter(|r| r.get("committee").is_some()).collect();
    let mut cells: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
    for r in &with {
        cells.entry(str_field(r, "cell").to_string()).or_default().push(r);
    }
    let mut out: Vec<(String, Vec<&Value>)> = cells.into_iter().collect();
    for tag in ["yes", "no", "unknown"] {
        let g: Vec<&Value> = with.iter().copied().filter(|r| str_field(r, "drums") == tag).collect();
        if !g.is_empty() {
            out.push((format!("**drums = {tag}**"), g));
        }
    }
    out.push(("**all**".into(), with));
    out
}

/// How many dev tracks of each cell have a committee, and why the others do not.
fn coverage_table(out: &mut String, rows: &[Value]) {
    let _ = writeln!(
        out,
        "| cell | drum tag | dev tracks | with a committee | without: pulse below the gate (no beats today) | without: too short or empty |\n|---|---|---|---|---|---|"
    );
    let mut cells: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
    for r in rows {
        cells.entry(str_field(r, "cell").to_string()).or_default().push(r);
    }
    for (cell, g) in cells {
        let with = g.iter().filter(|r| r.get("committee").is_some()).count();
        let gate = g
            .iter()
            .filter(|r| str_field(r, "skipped").starts_with("pulse"))
            .count();
        let _ = writeln!(
            out,
            "| {cell} | {} | {} | {with} | {gate} | {} |",
            str_field(g[0], "drums"),
            g.len(),
            g.len() - with - gate
        );
    }
}

fn selection_table(out: &mut String, rows: &[Value]) {
    let head = CANDIDATES.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(" | ");
    let _ = writeln!(
        out,
        "| group | tracks | selected with the tie resolution: {head} | today's share | selected with no tie resolution (strict): {head} | today's share (strict) |\n|---|---|{}---|{}---|",
        "---|".repeat(K),
        "---|".repeat(K)
    );
    for (label, g) in groups(rows) {
        let count = |key: &str| -> [usize; K] {
            let mut c = [0usize; K];
            for r in &g {
                if let Some(i) = at(r, &format!("/committee/{key}")) {
                    c[(i as usize).min(K - 1)] += 1;
                }
            }
            c
        };
        let (a, b) = (count("selected"), count("selected_strict"));
        let list = |c: &[usize; K]| c.iter().map(usize::to_string).collect::<Vec<_>>().join(" | ");
        let _ = writeln!(
            out,
            "| {label} | {} | {} | {:.1} % | {} | {:.1} % |",
            g.len(),
            list(&a),
            100.0 * a[0] as f64 / g.len() as f64,
            list(&b),
            100.0 * b[0] as f64 / g.len() as f64,
        );
    }
    // Mean MMA per member and tag.
    let _ = writeln!(
        out,
        "\nMean MMA (a member's mean Information Gain with the other four) per drum tag:\n\n| group | {head} | mean tie resolution |\n|---|{}---|",
        "---|".repeat(K)
    );
    for (label, g) in groups(rows).into_iter().filter(|(l, _)| l.starts_with("**")) {
        let col = |i: usize| -> Vec<f64> {
            g.iter().filter_map(|r| r.pointer("/committee/mma")?.get(i)?.as_f64()).collect()
        };
        let eps: Vec<f64> = g.iter().filter_map(|r| at(r, "/committee/epsilon")).collect();
        let _ = writeln!(
            out,
            "| {label} | {} | {} |",
            (0..K).map(|i| mean_of(&col(i), 3)).collect::<Vec<_>>().join(" | "),
            mean_of(&eps, 4)
        );
    }
}

/// Paired differences of `new` against `old` over the rows that have both.
fn paired(g: &[&Value], new: &str, old: &str) -> Vec<f64> {
    g.iter().filter_map(|r| Some(at(r, new)? - at(r, old)?)).collect()
}

fn beats_table(out: &mut String, rows: &[Value]) {
    let _ = writeln!(
        out,
        "| group | tracks with beat truth | beat F today | beat F selected | Δ [95 % CI] | AMLt today | AMLt selected | Δ [95 % CI] | down F today | down F selected | Δ (tracks with downbeats) | Acc1 today | Acc1 selected | tracks whose beats differ |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
    );
    for (label, g) in groups(rows) {
        let g: Vec<&Value> = g.into_iter().filter(|r| r.pointer("/beat/sim").is_some()).collect();
        if g.is_empty() {
            continue;
        }
        let col = |p: &str| -> Vec<f64> { g.iter().filter_map(|r| at(r, p)).collect() };
        let changed = g.iter().filter(|r| r.pointer("/committee/beats_differ") == Some(&json!(true))).count();
        let both_down: Vec<&Value> = g
            .iter()
            .copied()
            .filter(|r| at(r, "/beat/down_today").is_some() && at(r, "/beat/down_sim").is_some())
            .collect();
        let _ = writeln!(
            out,
            "| {label} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {changed} |",
            g.len(),
            mean_of(&col("/beat/today/f"), 3),
            mean_of(&col("/beat/sim/f"), 3),
            mean_ci(&paired(&g, "/beat/sim/f", "/beat/today/f"), &format!("{label}/bf"), 3),
            mean_of(&col("/beat/today/amlt"), 3),
            mean_of(&col("/beat/sim/amlt"), 3),
            mean_ci(&paired(&g, "/beat/sim/amlt", "/beat/today/amlt"), &format!("{label}/am"), 3),
            mean_of(&both_down.iter().filter_map(|r| at(r, "/beat/down_today")).collect::<Vec<_>>(), 3),
            mean_of(&both_down.iter().filter_map(|r| at(r, "/beat/down_sim")).collect::<Vec<_>>(), 3),
            mean_ci(&paired(&both_down, "/beat/down_sim", "/beat/down_today"), &format!("{label}/dn"), 3),
            mean_of(&col("/beat/acc1_today"), 3),
            mean_of(&col("/beat/acc1_sim"), 3),
        );
    }
    // Each member's own plain-DP beats, and the best of them per track.
    let _ = writeln!(
        out,
        "\nBeat F of each member's **plain DP** sequence (the committee's own input: no kick/snare steering, no skipped-beat or half-beat step) against the truth, with today's chart for comparison. \"Best member\" picks the best of the five per track with the truth (an oracle, not a rule):\n\n| group | tracks | chart today | {} | best member (oracle) |\n|---|---|---|{}---|",
        CANDIDATES.iter().map(|c| format!("`{c}` plain")).collect::<Vec<_>>().join(" | "),
        "---|".repeat(K)
    );
    for (label, g) in groups(rows) {
        let g: Vec<&Value> = g.into_iter().filter(|r| r.pointer("/beat/plain").is_some()).collect();
        if g.is_empty() {
            continue;
        }
        let col = |i: usize| -> Vec<f64> {
            g.iter().filter_map(|r| at(r, &format!("/beat/plain/{i}/f"))).collect()
        };
        let best: Vec<f64> = g
            .iter()
            .map(|r| {
                (0..K)
                    .filter_map(|i| at(r, &format!("/beat/plain/{i}/f")))
                    .fold(0.0, f64::max)
            })
            .collect();
        let chart: Vec<f64> = g.iter().filter_map(|r| at(r, "/beat/today/f")).collect();
        let _ = writeln!(
            out,
            "| {label} | {} | {} | {} | {} |",
            g.len(),
            mean_of(&chart, 3),
            (0..K).map(|i| mean_of(&col(i), 3)).collect::<Vec<_>>().join(" | "),
            mean_of(&best, 3),
        );
    }
    // The selected member's plain DP against today's: the committee's choice without the steering.
    let _ = writeln!(
        out,
        "\nThe same without the steering: the plain-DP beat F of the selected member against that of `today`'s plain DP (a choice that acts on the DP alone):\n\n| group | tracks | `today` plain | selected plain | Δ [95 % CI] | AMLt `today` plain | AMLt selected plain | Δ [95 % CI] |\n|---|---|---|---|---|---|---|---|"
    );
    for (label, g) in groups(rows) {
        let g: Vec<&Value> = g.into_iter().filter(|r| r.pointer("/beat/plain").is_some()).collect();
        if g.is_empty() {
            continue;
        }
        let pick = |r: &Value, what: &str| -> Option<f64> {
            let sel = at(r, "/committee/selected")? as usize;
            at(r, &format!("/beat/plain/{}/{what}", sel.min(K - 1)))
        };
        let (mut t_f, mut s_f, mut t_a, mut s_a) = (vec![], vec![], vec![], vec![]);
        for r in &g {
            if let (Some(a), Some(b), Some(c), Some(d)) = (
                at(r, "/beat/plain/0/f"),
                pick(r, "f"),
                at(r, "/beat/plain/0/amlt"),
                pick(r, "amlt"),
            ) {
                t_f.push(a);
                s_f.push(b);
                t_a.push(c);
                s_a.push(d);
            }
        }
        let diff = |a: &[f64], b: &[f64]| -> Vec<f64> { a.iter().zip(b).map(|(x, y)| y - x).collect() };
        let _ = writeln!(
            out,
            "| {label} | {} | {} | {} | {} | {} | {} | {} |",
            t_f.len(),
            mean_of(&t_f, 3),
            mean_of(&s_f, 3),
            mean_ci(&diff(&t_f, &s_f), &format!("{label}/pf"), 3),
            mean_of(&t_a, 3),
            mean_of(&s_a, 3),
            mean_ci(&diff(&t_a, &s_a), &format!("{label}/pa"), 3),
        );
    }
}

fn drum_table(out: &mut String, rows: &[Value]) {
    let _ = writeln!(
        out,
        "| group (drums = yes) | tracks with a committee | selected member is not today's | beats differ from today's | share | beat F between today's beats and the new ones (tracks whose beats differ): mean / median / min | Information Gain between them: mean | Δ beat F against the truth (those with truth): mean | worse by more than 0.05 |\n|---|---|---|---|---|---|---|---|---|"
    );
    let yes: Vec<Value> = rows
        .iter()
        .filter(|r| str_field(r, "drums") == "yes")
        .cloned()
        .collect();
    let mut all_changed: Vec<&Value> = vec![];
    for (label, g) in groups(&yes) {
        let selected_other = g
            .iter()
            .filter(|r| r.pointer("/committee/changed") == Some(&json!(true)))
            .count();
        let changed: Vec<&Value> = g
            .iter()
            .copied()
            .filter(|r| r.pointer("/committee/beats_differ") == Some(&json!(true)))
            .collect();
        let agree: Vec<f64> = changed.iter().filter_map(|r| at(r, "/committee/agree_f")).collect();
        let agree_ig: Vec<f64> = changed.iter().filter_map(|r| at(r, "/committee/agree_ig")).collect();
        let d = paired(&changed, "/beat/sim/f", "/beat/today/f");
        let worse = d.iter().filter(|&&x| x < -0.05).count();
        let min_agree = format!("{:.3}", agree.iter().copied().fold(f64::NAN, f64::min));
        if label == "**all**" {
            all_changed = changed.clone();
        }
        let _ = writeln!(
            out,
            "| {label} | {} | {selected_other} | {} | {:.1} % | {} / {} / {} | {} | {} | {worse} / {} |",
            g.len(),
            changed.len(),
            100.0 * changed.len() as f64 / g.len().max(1) as f64,
            mean_of(&agree, 3),
            metrics::median(&agree).map_or("–".into(), |m| format!("{m:.3}")),
            min_agree,
            mean_of(&agree_ig, 3),
            mean_of(&d, 3),
            d.len(),
        );
    }
    // The changed drum tracks with the biggest loss against the truth.
    let mut worst: Vec<(f64, &Value)> = all_changed
        .iter()
        .filter_map(|r| Some((at(r, "/beat/sim/f")? - at(r, "/beat/today/f")?, *r)))
        .collect();
    worst.sort_by(|a, b| a.0.total_cmp(&b.0));
    let _ = writeln!(
        out,
        "\nThe drum tracks whose beats differ, with the largest loss of beat F against the truth (up to 12):\n\n| track | cell | selected | today F | selected F | Δ | agreement F |\n|---|---|---|---|---|---|---|"
    );
    for (d, r) in worst.iter().take(12) {
        let sel = at(r, "/committee/selected").map_or(0, |v| v as usize).min(K - 1);
        let _ = writeln!(
            out,
            "| {} | {} | `{}` | {:.3} | {:.3} | {d:+.3} | {:.3} |",
            base_name(r),
            str_field(r, "cell"),
            CANDIDATES[sel],
            at(r, "/beat/today/f").unwrap_or(f64::NAN),
            at(r, "/beat/sim/f").unwrap_or(f64::NAN),
            at(r, "/committee/agree_f").unwrap_or(f64::NAN),
        );
    }
}

/// Parses `/usr/bin/time -l` output: the user and system CPU (s) and the peak memory (MiB).
fn parse_time(text: &str) -> Option<(f64, f64, f64)> {
    let mut cpu = None;
    let mut rss = None;
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.len() >= 6 && words[1] == "real" && words[3] == "user" {
            cpu = Some((words[2].parse::<f64>().ok()?, words[4].parse::<f64>().ok()?));
        }
        if line.contains("maximum resident set size") {
            rss = words.first()?.parse::<f64>().ok().map(|b| b / (1024.0 * 1024.0));
        }
    }
    let (user, sys) = cpu?;
    Some((user, sys, rss?))
}

fn runtime_table(out: &mut String, dir: &Path) -> Result<()> {
    // Files `MODE__TRACK__REP.txt`.
    type Samples = Vec<(f64, f64, f64, f64)>;
    let mut runs: BTreeMap<(String, String), Samples> = BTreeMap::new();
    for e in fs::read_dir(dir)? {
        let path = e?.path();
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()).map(String::from) else {
            continue;
        };
        let parts: Vec<&str> = stem.split("__").collect();
        let [mode, track, _rep] = parts.as_slice() else {
            continue;
        };
        let text = fs::read_to_string(&path)?;
        let Some((user, sys, rss)) = parse_time(&text) else {
            continue;
        };
        let duration = text
            .lines()
            .find_map(|l| serde_json::from_str::<Value>(l).ok())
            .and_then(|v| v["duration"].as_f64())
            .unwrap_or(f64::NAN);
        runs.entry(((*track).into(), (*mode).into())).or_default().push((user, sys, rss, duration));
    }
    let _ = writeln!(
        out,
        "`/usr/bin/time -l`, one process per run, the median of the repeats (user CPU and system CPU in seconds, peak resident memory in MiB). Modes: `base` = `analyze_file_with` (front end + back end, as the app runs it); `front` = decode + the normal front end only; `front-cands` = the same with the candidate curves; `full` = front-cands + all of this tool's per-song work (events and DP of five members, 10 Information Gains, the simulation of the selected member). The machine was loaded, so CPU is user time and the ratios are read from runs back to back.\n\n| track | audio s | mode | runs | user s | sys s | peak MiB | user vs `base` | user vs `front` |\n|---|---|---|---|---|---|---|---|---|"
    );
    let tracks: BTreeSet<&String> = runs.keys().map(|(t, _)| t).collect();
    for t in tracks {
        let med = |mode: &str, f: fn(&(f64, f64, f64, f64)) -> f64| -> Option<f64> {
            let v: Vec<f64> = runs.get(&(t.clone(), mode.into()))?.iter().map(f).collect();
            metrics::median(&v)
        };
        let (base, front) = (med("base", |r| r.0), med("front", |r| r.0));
        for mode in ["base", "front", "front-cands", "full"] {
            let (Some(user), Some(sys), Some(rss)) = (med(mode, |r| r.0), med(mode, |r| r.1), med(mode, |r| r.2)) else {
                continue;
            };
            let n = runs[&(t.clone(), mode.to_string())].len();
            let dur = med(mode, |r| r.3).unwrap_or(f64::NAN);
            let _ = writeln!(
                out,
                "| {t} | {dur:.0} | `{mode}` | {n} | {user:.2} | {sys:.2} | {rss:.0} | {} | {} |",
                base.map_or("–".into(), |b| format!("{:.3}", user / b)),
                front.map_or("–".into(), |b| format!("{:.3}", user / b)),
            );
        }
    }
    Ok(())
}

fn cmd_report(a: &Args) -> Result<()> {
    let dir = a.input.clone().context("--in is needed")?;
    let out_path = a.out.clone().context("--out is needed")?;
    let all = read_rows(&dir.join("rows.jsonl"))?;
    let failed = all.iter().filter(|r| r.get("error").is_some()).count();
    let rows = good_rows(&all);
    let mut out = String::new();
    let _ = writeln!(out, "# Stage 2.0-O: onset committee diagnostics (dev split, measure only)\n");
    let _ = writeln!(
        out,
        "Made by `examples/diag_onset.rs` (`run` over the dev split, `synth`, `report`), analyzer `rune-2` at the head of `viz-analysis-params`; charts are unchanged (see the compare in the hand-back). {} dev rows, {} failed.\n",
        rows.len(),
        failed
    );
    let skipped: BTreeMap<String, usize> = rows.iter().filter_map(|r| r.get("skipped").and_then(Value::as_str)).fold(BTreeMap::new(), |mut m, s| {
        *m.entry(s.to_string()).or_default() += 1;
        m
    });
    let with = rows.iter().filter(|r| r.get("committee").is_some()).count();
    let _ = writeln!(
        out,
        "Tracks with a committee: **{with}** of {}. Without one: {}.\n",
        rows.len(),
        if skipped.is_empty() {
            "none".to_string()
        } else {
            skipped.iter().map(|(k, v)| format!("{v} × {k}")).collect::<Vec<_>>().join("; ")
        }
    );
    let _ = writeln!(
        out,
        "How the numbers are made (full rules in the doc comment of `diag_onset.rs`): every member's curve goes through the analyzer's stream pipeline and `pick` with the `harmonic` gap (events), and through one Ellis DP over the curve in units of its standard deviation with today's period (beats, no re-estimated tempo). The committee is the 10 pairwise Information Gains of the five beat sequences; a member's MMA is its mean over the four others; the member with the largest MMA is selected, and today's wins a tie within the IG resolution `log2(n) / (n log2 41)` of today's beat count `n` (strict = no tie resolution). Beat scores \"selected\" are a simulation: the chart's beat finding rerun with the selected curve (steering and all), tempo path unchanged. Intervals are 95 % bootstrap over tracks ({BOOTSTRAP_REPS} resamples); Δ are paired.\n"
    );

    let smd: Vec<&Value> = rows_where(&rows, |r| str_field(r, "dataset") == "smd" && r.pointer("/onset/harmonic").is_some());
    let _ = writeln!(out, "## 1. Onset F (50 ms) on SMD, dev: {} tracks\n", smd.len());
    onset_table(&mut out, &smd);

    if let Some(s) = &a.synth {
        let synth = read_rows(&s.join("rows.jsonl"))?;
        let _ = writeln!(out, "\n### Synthetic songs of `tests/synthetic_genres.rs` (truth: the generator's notes)\n");
        synth_table(&mut out, &synth);
    }

    let _ = writeln!(out, "\n## 2. Which member the committee selects\n");
    coverage_table(&mut out, &rows);
    let _ = writeln!(out);
    selection_table(&mut out, &rows);

    let _ = writeln!(out, "\n## 3. Beat scores if each song used its selected member (simulation)\n");
    beats_table(&mut out, &rows);

    let _ = writeln!(out, "\n## 4. Drum = yes tracks whose beats would change\n");
    drum_table(&mut out, &rows);

    if let Some(base) = &a.base {
        let _ = writeln!(out, "\n## 5. Check of the `harmonic` and union onset F against the stage-1 run\n");
        let theirs: BTreeMap<String, Value> = read_rows(base)?
            .into_iter()
            .map(|r| (str_field(&r, "audio").to_string(), r))
            .collect();
        let (mut n, mut bad, mut worst) = (0, 0, 0.0f64);
        for r in &smd {
            let Some(t) = theirs.get(str_field(r, "audio")) else {
                continue;
            };
            for (mine, key) in [("/onset/harmonic/f", "onset_f_harmonic"), ("/onset/union/f", "onset_f_union")] {
                if let (Some(x), Some(y)) = (at(r, mine), t.get(key).and_then(Value::as_f64)) {
                    n += 1;
                    let d = (x - y).abs();
                    worst = worst.max(d);
                    if d > 1e-12 {
                        bad += 1;
                    }
                }
            }
        }
        let _ = writeln!(
            out,
            "`{}`: {n} values compared (`harmonic` and union F of each SMD dev track), {bad} differ, largest difference {worst:.2e}.",
            base.display()
        );
    }

    if let Some(rt) = &a.runtime {
        let _ = writeln!(out, "\n## 6. Runtime and memory\n");
        runtime_table(&mut out, rt)?;
    }

    // The CPU of the run itself.
    let cpu: Vec<f64> = rows.iter().filter_map(|r| at(r, "/cpu_seconds")).collect();
    let _ = writeln!(
        out,
        "\nThe dev run's own total: {:.0} s of thread CPU over {} tracks (decode + front end with candidates + back end + the committee), for scale.",
        cpu.iter().sum::<f64>(),
        cpu.len()
    );

    if let Some(n) = &a.notes {
        out.push('\n');
        out.push_str(&fs::read_to_string(n)?);
    }
    fs::write(&out_path, out)?;
    eprintln!("wrote {}", out_path.display());
    Ok(())
}
