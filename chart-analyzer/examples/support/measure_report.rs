// The report of `diag_measure` (included by path): reads the rows of `run` and `synth` and writes
// `REPORT.md` and the raw tables (CSV) of M1 to M5. Nothing here picks a winner: every table gives
// the numbers one decision rule of the stage-2 design needs.

use std::collections::BTreeMap;

const REPS: usize = 1000;
/// The signals of the M2 rule, in order of fewer parts first, and the references beside them.
const RULE_SIGS: [&str; 5] = ["f_a", "ig_a", "f_b", "pb", "prod"];
const REF_SIGS: [&str; 3] = ["conf", "ig_b", "f_a_lit"];
const SIG_TEXT: [(&str, &str); 8] = [
    ("f_a", "1. windowed F agreement, members on today's period"),
    ("ig_a", "2. windowed IG agreement, members on today's period"),
    ("f_b", "3. windowed F agreement, each member on its own tempo path"),
    ("pb", "4. `pulse_band` at the beat"),
    ("prod", "5. product of 1 and 4"),
    ("conf", "ref. today's `Beat.confidence` (not a candidate)"),
    ("ig_b", "ref. windowed IG, own tempo paths"),
    ("f_a_lit", "ref. signal 1 with the span read exactly (no margin)"),
];
const FOLDS: u64 = 5;
const REGION_ON: [f64; 5] = [0.3, 0.4, 0.5, 0.6, 0.7];
const REGION_OFF_DROP: [f64; 3] = [0.0, 0.1, 0.2];
const REGION_MIN: [usize; 3] = [4, 8, 16];
/// The longest gap bridged, in bars (plan-v4 7.6, as `diag_pulse_report.rs`).
const MAX_GAP_BARS: f64 = 4.0;
/// The song gate of today's chart (`Params::min_pulse`).
const TODAY_GATE: f64 = 0.3;
/// The drum constraint of M3: the share of today's chart beats a region set keeps on drum = yes tracks.
const KEEP_DRUM: f64 = 0.98;
/// The breakpoint count above which M3 also fits the logistic map, and the ECE margin for using it.
const MAX_BREAKPOINTS: usize = 10;
const PLATT_MARGIN: f64 = 0.01;
const M2_MARGIN: f64 = 0.01;

// ---- loading ------------------------------------------------------------------------------

struct Tb {
    t: Vec<f64>,
    /// Correct beats (within 70 ms of a truth beat); empty without truth.
    ok: Vec<bool>,
    sig: BTreeMap<&'static str, Vec<f64>>,
}

struct M1c {
    n: f64,
    ev_per_s: f64,
    coincident: [f64; 3],
    harmonic_f: Option<f64>,
    union_f: Option<f64>,
}

struct Tr {
    cell: String,
    drums: String,
    group: String,
    audio: String,
    synthetic: bool,
    nobeat: bool,
    duration: f64,
    song_pulse: f64,
    meter: u32,
    beats: Option<Tb>,
    truth: Vec<f64>,
    /// Whether the beats have a right and a wrong (truth beats, or a no-beat song).
    scored: bool,
    m1: Vec<M1c>,
    m_i: f64,
    m_iii: f64,
    ev: [Vec<[f64; 2]>; 3],
    sh_low: Vec<f64>,
    sh_mid: Vec<f64>,
    tempo: Option<Value>,
    has_onsets: bool,
}

fn f64s(v: &Value) -> Vec<f64> {
    v.as_array()
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default()
}

fn pairs(v: &Value) -> Vec<[f64; 2]> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?]))
                .collect()
        })
        .unwrap_or_default()
}

fn load_tr(r: &Value) -> Option<Tr> {
    if r.get("error").is_some() {
        return None;
    }
    let synthetic = str_field(r, "dataset") == "synthetic";
    let cell = str_field(r, "cell").to_string();
    let nobeat = r.get("nobeat").and_then(Value::as_bool).unwrap_or(false) || cell == "corpus/rubato";
    let truth = f64s(&r["truth"]);
    let beats = r.get("beats").map(|b| {
        let ok: Vec<bool> = b["ok"]
            .as_array()
            .map(|a| a.iter().map(|v| v.as_u64() == Some(1)).collect())
            .unwrap_or_default();
        let mut sig = BTreeMap::new();
        for (k, name) in [
            ("f_a", "f_a"),
            ("ig_a", "ig_a"),
            ("f_b", "f_b"),
            ("pb", "pb"),
            ("conf", "conf"),
            ("ig_b", "ig_b"),
            ("f_a_lit", "f_a_lit"),
        ] {
            sig.insert(name, f64s(&b[k]));
        }
        let prod: Vec<f64> = sig["f_a"].iter().zip(&sig["pb"]).map(|(a, b)| a * b).collect();
        sig.insert("prod", prod);
        Tb {
            t: f64s(&b["t"]),
            ok,
            sig,
        }
    });
    let scored = beats.as_ref().is_some_and(|b| !b.ok.is_empty());
    let m1 = M1.iter()
        .map(|name| {
            let c = &r["m1"][*name];
            M1c {
                n: c["n"].as_f64().unwrap_or(0.0),
                ev_per_s: c["ev_per_s"].as_f64().unwrap_or(0.0),
                coincident: [
                    c["coincident"]["raw"].as_f64().unwrap_or(0.0),
                    c["coincident"]["b"].as_f64().unwrap_or(0.0),
                    c["coincident"]["a"].as_f64().unwrap_or(0.0),
                ],
                harmonic_f: c["harmonic"]["f"].as_f64(),
                union_f: c["union"]["f"].as_f64(),
            }
        })
        .collect();
    Some(Tr {
        cell,
        // The owner's ruling by listening (2026-12-08) over the tag the run recorded.
        drums: data::recorded_drums(str_field(r, "audio"), str_field(r, "drums")).to_string(),
        group: str_field(r, "group").to_string(),
        audio: str_field(r, "audio").to_string(),
        synthetic,
        nobeat,
        duration: r["duration"].as_f64().unwrap_or(0.0),
        song_pulse: r["song_pulse"].as_f64().unwrap_or(0.0),
        meter: r["meter"].as_u64().unwrap_or(4) as u32,
        beats,
        truth,
        scored,
        m1,
        m_i: r["m_i"].as_f64().unwrap_or(0.0),
        m_iii: r["m_iii"].as_f64().unwrap_or(0.0),
        ev: [pairs(&r["ev_low"]), pairs(&r["ev_mid"]), pairs(&r["ev_high"])],
        sh_low: f64s(&r["sh_low"]),
        sh_mid: f64s(&r["sh_mid"]),
        tempo: r.get("tempo").cloned(),
        has_onsets: r["m1"]["today"].get("harmonic").is_some(),
    })
}

// ---- small statistics ---------------------------------------------------------------------

fn mean_of(v: &[f64]) -> Option<f64> {
    (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
}

fn q_ci(mut v: Vec<f64>) -> Option<(f64, f64)> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let pick = |q: f64| v[((q * (v.len() - 1) as f64).round() as usize).min(v.len() - 1)];
    Some((pick(0.025), pick(0.975)))
}

fn resample(n: usize, rng: &mut metrics::SplitMix) -> Vec<usize> {
    (0..n).map(|_| rng.below(n)).collect()
}

/// A value with its bootstrap interval, as text.
fn show(v: Option<f64>, ci: Option<(f64, f64)>, d: usize) -> String {
    match (v, ci) {
        (Some(v), Some((lo, hi))) => format!("{v:.d$} [{lo:.d$}, {hi:.d$}]"),
        (Some(v), None) => format!("{v:.d$}"),
        _ => "–".into(),
    }
}

fn f3(v: Option<f64>) -> String {
    v.map_or("–".into(), |v| format!("{v:.3}"))
}

/// The mean of per-track `values` and its bootstrap CI over the tracks.
fn mean_boot(values: &[f64], seed: u64) -> (Option<f64>, Option<(f64, f64)>) {
    if values.is_empty() {
        return (None, None);
    }
    let mut rng = metrics::SplitMix(seed);
    let stats: Vec<f64> = (0..REPS)
        .map(|_| {
            resample(values.len(), &mut rng)
                .iter()
                .map(|&i| values[i])
                .sum::<f64>()
                / values.len() as f64
        })
        .collect();
    (mean_of(values), q_ci(stats))
}

/// The paired difference `new - old` of per-track values: mean and bootstrap CI over the tracks.
fn paired_boot(old: &[f64], new: &[f64], seed: u64) -> (Option<f64>, Option<(f64, f64)>) {
    let d: Vec<f64> = old.iter().zip(new).map(|(o, n)| n - o).collect();
    mean_boot(&d, seed)
}

fn by_cell<'a>(trs: &[&'a Tr]) -> BTreeMap<String, Vec<&'a Tr>> {
    let mut m: BTreeMap<String, Vec<&Tr>> = BTreeMap::new();
    for t in trs {
        m.entry(t.cell.clone()).or_default().push(t);
    }
    m
}

// ---- M1 -----------------------------------------------------------------------------------

type Sel = Box<dyn Fn(&M1c, &Tr) -> (f64, f64)>;

const M1_TEXT: [&str; 3] = ["today's harmonic stream", "SuperFlux, full mix", "SuperFlux, HPSS harmonic"];

fn sec_m1(trs: &[Tr], md: &mut String, csv: &mut String) {
    let _ = writeln!(
        md,
        "\n## M1. Harmonic onset source\n\nAll three candidates go through `stream_odf` and `pick` with the harmonic gap (0.1 s), so only the curve differs. \
         The SuperFlux on the HPSS harmonic part is made in `front::Hpss`'s blocks (`onset_diag::SuperfluxStage`, parity-tested). \
         Differences are `candidate - today`, with the paired bootstrap 95 % CI over tracks ({REPS} resamples). `(today - new)` is the quantity the rule's margins read: its upper end is minus the lower end of the difference.\n"
    );
    // SMD
    let smd: Vec<&Tr> = trs.iter().filter(|t| !t.synthetic && t.cell.starts_with("smd/") && t.has_onsets).collect();
    let _ = writeln!(md, "\n### SMD (onset truth; {} dev tracks)\n", smd.len());
    let _ = writeln!(
        md,
        "| candidate | harmonic F | Δ vs today | union F (with `mid`) | Δ vs today | upper end of (today − new) union F | harmonic ev/s |\n|---|---|---|---|---|---|---|"
    );
    let col = |k: usize, f: fn(&M1c) -> Option<f64>| -> Vec<f64> { smd.iter().map(|t| f(&t.m1[k]).unwrap_or(0.0)).collect() };
    for (k, text) in M1_TEXT.iter().enumerate() {
        let (hf, uf) = (col(k, |c| c.harmonic_f), col(k, |c| c.union_f));
        let (h0, u0) = (col(0, |c| c.harmonic_f), col(0, |c| c.union_f));
        let (dh, dhc) = if k == 0 { (None, None) } else { paired_boot(&h0, &hf, 11 + k as u64) };
        let (du, duc) = if k == 0 { (None, None) } else { paired_boot(&u0, &uf, 21 + k as u64) };
        let evs: Vec<f64> = smd.iter().map(|t| t.m1[k].ev_per_s).collect();
        let _ = writeln!(
            md,
            "| {} | {:.3} | {} | {:.3} | {} | {} | {:.2} |",
            text,
            mean_of(&hf).unwrap_or(0.0),
            if k == 0 { "–".into() } else { show(dh, dhc, 3) },
            mean_of(&uf).unwrap_or(0.0),
            if k == 0 { "–".into() } else { show(du, duc, 3) },
            duc.map_or("–".into(), |(lo, _)| format!("{:.3}", -lo)),
            mean_of(&evs).unwrap_or(0.0),
        );
    }
    // Synthetic
    let syn: Vec<&Tr> = trs.iter().filter(|t| t.synthetic && t.has_onsets).collect();
    let _ = writeln!(
        md,
        "\n### The synthetic songs ({} with onset truth)\n\nHarmonic F / union F / harmonic events per second, per candidate. `drums_only` has no harmonic notes: its events per second are the phantom rate of the stream.\n",
        syn.len()
    );
    let _ = writeln!(
        md,
        "| song | drums | today F / union / ev/s | SF full mix | SF HPSS harmonic |\n|---|---|---|---|---|"
    );
    for t in &syn {
        let c = |k: usize| {
            format!(
                "{:.3} / {:.3} / {:.2}",
                t.m1[k].harmonic_f.unwrap_or(0.0),
                t.m1[k].union_f.unwrap_or(0.0),
                t.m1[k].ev_per_s
            )
        };
        let _ = writeln!(md, "| {} | {} | {} | {} | {} |", t.audio, t.drums, c(0), c(1), c(2));
    }
    let _ = writeln!(
        md,
        "\nMean over the synthetic songs: harmonic F {} / {} / {} (today / full mix / HPSS harmonic).",
        f3(mean_of(&syn.iter().map(|t| t.m1[0].harmonic_f.unwrap_or(0.0)).collect::<Vec<_>>())),
        f3(mean_of(&syn.iter().map(|t| t.m1[1].harmonic_f.unwrap_or(0.0)).collect::<Vec<_>>())),
        f3(mean_of(&syn.iter().map(|t| t.m1[2].harmonic_f.unwrap_or(0.0)).collect::<Vec<_>>())),
    );
    // Drum cells
    let real: Vec<&Tr> = trs
        .iter()
        .filter(|t| !t.synthetic && (t.drums == "yes" || t.drums == "unknown"))
        .collect();
    let _ = writeln!(
        md,
        "\n### Drum = yes and unknown cells (real tracks)\n\n**Events per second** (pooled over the cell's tracks: events over seconds), and the **coincidence share**: events within 30 ms of a `low` or `mid` event of the chart. \
         The drum events are read three ways: `raw` (every picked `low` and `mid` event: today's chart does not apply the weight), `B` (the events the song weight of candidate B, today's `Params`, keeps under the C2 rule `strength × w ≥ pick_floor`) and `A` (candidate A: measure (i), a step at {A_STEP}). \
         Differences are `candidate − today`, with the paired CI over the cell's tracks; the rule's margins are 0.01 (share) and 0.1 ev/s.\n"
    );
    let _ = writeln!(
        csv,
        "m1,cell,drums,tracks,candidate,ev_per_s,ev_per_s_diff,ev_lo,ev_hi,share_raw,share_raw_diff,raw_lo,raw_hi,share_b,share_b_diff,b_lo,b_hi,share_a,share_a_diff,a_lo,a_hi"
    );
    let cells = by_cell(&real);
    let _ = writeln!(
        md,
        "| cell | drums | tracks | candidate | ev/s | Δ ev/s | share raw | Δ raw | share B | Δ B | share A | Δ A |\n|---|---|---|---|---|---|---|---|---|---|---|---|"
    );
    for (cell, ts) in &cells {
        let drums = &ts[0].drums;
        for k in 0..3 {
            let ratio = |k: usize, sel: &dyn Fn(&M1c, &Tr) -> (f64, f64), idx: &[usize]| -> f64 {
                let (n, d) = idx.iter().fold((0.0, 0.0), |a, &i| {
                    let (x, y) = sel(&ts[i].m1[k], ts[i]);
                    (a.0 + x, a.1 + y)
                });
                if d > 0.0 { n / d } else { 0.0 }
            };
            let all: Vec<usize> = (0..ts.len()).collect();
            let sels: [Sel; 4] = [
                Box::new(|c, t| (c.n, t.duration)),
                Box::new(|c, _| (c.coincident[0], c.n)),
                Box::new(|c, _| (c.coincident[1], c.n)),
                Box::new(|c, _| (c.coincident[2], c.n)),
            ];
            let mut cells_txt = vec![];
            let mut csv_txt = vec![];
            for (si, sel) in sels.iter().enumerate() {
                let v = ratio(k, sel.as_ref(), &all);
                let (diff, ci) = if k == 0 {
                    (None, None)
                } else {
                    let mut rng = metrics::SplitMix(100 + si as u64 + 7 * k as u64);
                    let stats: Vec<f64> = (0..REPS)
                        .map(|_| {
                            let idx = resample(ts.len(), &mut rng);
                            ratio(k, sel.as_ref(), &idx) - ratio(0, sel.as_ref(), &idx)
                        })
                        .collect();
                    (Some(v - ratio(0, sel.as_ref(), &all)), q_ci(stats))
                };
                let d = if si == 0 { 2 } else { 3 };
                cells_txt.push((format!("{v:.d$}"), if k == 0 { "–".into() } else { show(diff, ci, d) }));
                csv_txt.push(format!(
                    "{v:.4},{},{},{}",
                    diff.map_or(String::new(), |x| format!("{x:.4}")),
                    ci.map_or(String::new(), |c| format!("{:.4}", c.0)),
                    ci.map_or(String::new(), |c| format!("{:.4}", c.1)),
                ));
            }
            let _ = writeln!(
                md,
                "| {cell} | {drums} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                ts.len(),
                M1_TEXT[k],
                cells_txt[0].0, cells_txt[0].1, cells_txt[1].0, cells_txt[1].1,
                cells_txt[2].0, cells_txt[2].1, cells_txt[3].0, cells_txt[3].1,
            );
            let _ = writeln!(csv, "m1,{cell},{drums},{},{},{}", ts.len(), M1[k], csv_txt.join(","));
        }
    }
}

// ---- weighted AUC with track-level bootstrap ----------------------------------------------

/// One track's beats for an AUC: the scores of its right and its wrong beats, sorted, and the weight
/// each beat has.
struct AucTrack {
    pos: Vec<f64>,
    neg: Vec<f64>,
    w: f64,
}

fn auc_track(scores: &[f64], ok: &[bool], weight: f64) -> AucTrack {
    let (mut pos, mut neg) = (vec![], vec![]);
    for (&s, &o) in scores.iter().zip(ok) {
        if o { pos.push(s) } else { neg.push(s) }
    }
    pos.sort_by(f64::total_cmp);
    neg.sort_by(f64::total_cmp);
    AucTrack { pos, neg, w: weight }
}

/// The weighted pair sums between tracks: `s[i][j]` the weight of the (right beat of `i`, wrong
/// beat of `j`) pairs where the right beat scores higher (a tie counts a half).
struct AucPairs {
    s: Vec<Vec<f64>>,
    wpos: Vec<f64>,
    wneg: Vec<f64>,
}

fn auc_pairs(tracks: &[AucTrack]) -> AucPairs {
    let n = tracks.len();
    let mut s = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..n {
            let (p, q) = (&tracks[i].pos, &tracks[j].neg);
            let mut tot = 0.0;
            for &x in p {
                let lo = q.partition_point(|&y| y < x);
                let hi = q.partition_point(|&y| y <= x);
                tot += lo as f64 + 0.5 * (hi - lo) as f64;
            }
            s[i][j] = tot * tracks[i].w * tracks[j].w;
        }
    }
    AucPairs {
        s,
        wpos: tracks.iter().map(|t| t.pos.len() as f64 * t.w).collect(),
        wneg: tracks.iter().map(|t| t.neg.len() as f64 * t.w).collect(),
    }
}

impl AucPairs {
    /// The AUC of the tracks `idx` (with repeats).
    fn auc(&self, idx: &[usize]) -> Option<f64> {
        let (mut num, mut wp, mut wn) = (0.0, 0.0, 0.0);
        for &i in idx {
            wp += self.wpos[i];
            wn += self.wneg[i];
            for &j in idx {
                num += self.s[i][j];
            }
        }
        (wp > 0.0 && wn > 0.0).then(|| num / (wp * wn))
    }
}

/// Per-track AUC of one track (its own beats); `None` when its beats are all right or all wrong.
fn track_auc(t: &AucTrack) -> Option<f64> {
    let p = auc_pairs(std::slice::from_ref(t));
    p.auc(&[0])
}

// ---- M2 -----------------------------------------------------------------------------------

/// The groups of cells the rule reads: drum = no (without ASAP), ASAP, unknown, yes.
fn group_name(t: &Tr) -> &'static str {
    if t.cell.starts_with("asap/") {
        "asap"
    } else {
        match t.drums.as_str() {
            "yes" => "yes",
            "no" => "no",
            _ => "unknown",
        }
    }
}

/// Real tracks with beats scored against truth beats (SMD has no beat truth).
fn beat_tracks(trs: &[Tr]) -> Vec<&Tr> {
    trs.iter()
        .filter(|t| !t.synthetic && !t.nobeat && t.scored && t.truth.len() >= 2)
        .collect()
}

struct CellAuc {
    cell: String,
    group: &'static str,
    tracks: usize,
    /// Per-cell weighted AUC, its CI, pooled AUC, mean of per-track AUCs and how many tracks have none.
    weighted: Option<f64>,
    weighted_ci: Option<(f64, f64)>,
    pooled: Option<f64>,
    per_track: Option<f64>,
    none: usize,
}

fn sec_m2(trs: &[Tr], md: &mut String, csv: &mut String) -> BTreeMap<&'static str, [Option<f64>; 4]> {
    let _ = writeln!(
        md,
        "\n## M2. Per-beat confidence\n\n**Setting.** `min_pulse = 0` (a diagnostic path; the charts are not changed), so every dev track with a tempo window has chart beats. \
         For each beat `i` of today's chart the chart's beats `i-4 ..= i+4` are scored against each member's beats over the time span they cover (widened by half the median beat interval of the window either side, so a member's beat a few ms outside the span's first or last chart beat is not lost; signal `ref. 1 exact` reads the span exactly), \
         then the mean over the four members (today's `onset_strength`, SuperFlux, complex domain, flux; HFC is out), each through the Ellis DP with `tightness` {} on the curve in units of its standard deviation. \
         A chart with fewer than 5 beats has no window (all its beats score 0). A member with no beat in a span scores 0 (F), and the IG of fewer than two beats is 0. \
         `pulse_band` is read at the nearest tempogram frame (1 s apart, 8 s windows) of today's onset strength. \
         **Correct beat** = within 70 ms of a truth beat (nearest, not one to one), on the {} dev tracks that have truth beats (SMD has none; the no-beat songs are in M3/M4).\n",
        Params::default().beat_tightness,
        beat_tracks(trs).len()
    );
    let bt = beat_tracks(trs);
    let mut cells: BTreeMap<String, Vec<&Tr>> = BTreeMap::new();
    for t in &bt {
        cells.entry(t.cell.clone()).or_default().push(t);
    }
    let sigs: Vec<&'static str> = RULE_SIGS.iter().chain(REF_SIGS.iter()).copied().collect();
    // Per signal, per cell: the stats.
    let mut table: BTreeMap<&'static str, Vec<CellAuc>> = BTreeMap::new();
    let mut group_vals: BTreeMap<&'static str, [Option<f64>; 4]> = BTreeMap::new();
    let _ = writeln!(csv, "m2,signal,cell,group,tracks,auc_weighted,lo,hi,auc_pooled,auc_per_track_mean,tracks_without_auc");
    for &sig in &sigs {
        let mut rows = vec![];
        for (cell, ts) in &cells {
            let w: Vec<AucTrack> = ts
                .iter()
                .map(|t| {
                    let b = t.beats.as_ref().expect("beats");
                    auc_track(&b.sig[sig], &b.ok, 1.0 / b.t.len().max(1) as f64)
                })
                .collect();
            let u: Vec<AucTrack> = ts
                .iter()
                .map(|t| {
                    let b = t.beats.as_ref().expect("beats");
                    auc_track(&b.sig[sig], &b.ok, 1.0)
                })
                .collect();
            let pw = auc_pairs(&w);
            let pu = auc_pairs(&u);
            let all: Vec<usize> = (0..ts.len()).collect();
            let weighted = pw.auc(&all);
            let mut rng = metrics::SplitMix(7000 + rows.len() as u64);
            let ci = q_ci(
                (0..REPS)
                    .filter_map(|_| pw.auc(&resample(ts.len(), &mut rng)))
                    .collect(),
            );
            let per: Vec<Option<f64>> = w.iter().map(track_auc).collect();
            let some: Vec<f64> = per.iter().flatten().copied().collect();
            rows.push(CellAuc {
                cell: cell.clone(),
                group: group_name(ts[0]),
                tracks: ts.len(),
                weighted,
                weighted_ci: ci,
                pooled: pu.auc(&all),
                per_track: mean_of(&some),
                none: per.iter().filter(|p| p.is_none()).count(),
            });
        }
        for r in &rows {
            let _ = writeln!(
                csv,
                "m2,{sig},{},{},{},{},{},{},{},{},{}",
                r.cell,
                r.group,
                r.tracks,
                r.weighted.map_or(String::new(), |v| format!("{v:.4}")),
                r.weighted_ci.map_or(String::new(), |c| format!("{:.4}", c.0)),
                r.weighted_ci.map_or(String::new(), |c| format!("{:.4}", c.1)),
                r.pooled.map_or(String::new(), |v| format!("{v:.4}")),
                r.per_track.map_or(String::new(), |v| format!("{v:.4}")),
                r.none
            );
        }
        table.insert(sig, rows);
    }
    // Group tables: the rule input.
    let groups: [(&str, &str, Vec<&str>); 6] = [
        ("rule input: drum = no (without ASAP) and unknown cells", "nu", vec!["no", "unknown"]),
        ("drum = no (without ASAP)", "no", vec!["no"]),
        ("drum = unknown", "unknown", vec!["unknown"]),
        ("drum = yes", "yes", vec!["yes"]),
        ("ASAP (outside the rule)", "asap", vec!["asap"]),
        ("all cells with beat truth", "all", vec!["no", "unknown", "yes", "asap"]),
    ];
    let _ = writeln!(
        md,
        "\n### Rule input: the cell-balanced per-cell beat AUC\n\nFor each cell one AUC over all its beats, each beat weighted `1 / its track's beat count` (every track weighs the same); then the cells averaged equally; bootstrap CI: tracks resampled within each cell ({REPS} resamples). \
         The pooled AUC (every beat equal, all the group's beats in one ranking, CI over tracks) and the mean of per-track AUCs (within-song ranking only; in brackets, tracks with all beats right or all wrong, which have none) stand beside it and are not rule inputs.\n"
    );
    for (gi, (title, key, members)) in groups.iter().enumerate() {
        let _ = writeln!(md, "\n**{title}**\n");
        let _ = writeln!(md, "| signal | cell-balanced per-cell AUC | pooled AUC | mean per-track AUC (tracks without) |\n|---|---|---|---|");
        for &sig in &sigs {
            let rows: Vec<&CellAuc> = table[sig].iter().filter(|r| members.contains(&r.group)).collect();
            // Cell-balanced bootstrap: resample each cell's tracks together.
            let sel: Vec<&Vec<&Tr>> = cells
                .iter()
                .filter(|(c, _)| rows.iter().any(|r| &r.cell == *c))
                .map(|(_, v)| v)
                .collect();
            let (point, ci) = group_auc_boot(&sel, sig, 9000 + gi as u64);
            group_vals.entry(sig).or_insert([None; 4]);
            if let (Some(slot), Some(g)) = (
                ["nu", "no", "unknown", "yes"].iter().position(|k| k == key),
                group_vals.get_mut(sig),
            ) {
                g[slot] = point;
            }
            let pooled = group_pooled(&sel, sig);
            let pt: Vec<f64> = rows.iter().filter_map(|r| r.per_track).collect();
            let none: usize = rows.iter().map(|r| r.none).sum();
            let n: usize = rows.iter().map(|r| r.tracks).sum();
            let name = SIG_TEXT.iter().find(|(k, _)| *k == sig).map_or(sig, |(_, v)| *v);
            let _ = writeln!(
                md,
                "| {name} | {} | {} | {} ({none}/{n}) |",
                show(point, ci, 3),
                f3(pooled),
                f3(mean_of(&pt))
            );
        }
    }
    // Per cell.
    let _ = writeln!(md, "\n### Per cell\n\nPer-cell weighted AUC with its CI (tracks resampled), pooled AUC in brackets; `n` tracks.\n");
    let head: Vec<String> = sigs.iter().map(|s| format!("`{s}`")).collect();
    let _ = writeln!(md, "| cell | group | n | {} |\n|---|---|---|{}", head.join(" | "), "---|".repeat(sigs.len()));
    for (ci_, (cell, ts)) in cells.iter().enumerate() {
        let _ = ci_;
        let cols: Vec<String> = sigs
            .iter()
            .map(|s| {
                let r = table[*s].iter().find(|r| &r.cell == cell);
                r.map_or("–".into(), |r| format!("{} ({})", show(r.weighted, r.weighted_ci, 3), f3(r.pooled)))
            })
            .collect();
        let _ = writeln!(md, "| {cell} | {} | {} | {} |", group_name(ts[0]), ts.len(), cols.join(" | "));
    }
    // Margin view: not a decision.
    let _ = writeln!(
        md,
        "\n### The rule's margins read off the table (a reading, not a decision)\n\nThe rule asks for the highest rule-input AUC among the signals not lower than the best by more than {M2_MARGIN} on the drum = yes cells; ties within {M2_MARGIN} go to the signal with fewer parts. \
         Gap to the best, per group (positive = below the best):\n"
    );
    let best = |slot: usize| {
        RULE_SIGS
            .iter()
            .filter_map(|s| group_vals[s][slot])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let (bn, by) = (best(0), best(3));
    let _ = writeln!(md, "| signal | rule input | gap to best | drum = yes | gap to best (yes) |\n|---|---|---|---|---|");
    for s in RULE_SIGS {
        let g = group_vals[s];
        let _ = writeln!(
            md,
            "| `{s}` | {} | {} | {} | {} |",
            f3(g[0]),
            g[0].map_or("–".into(), |v| format!("{:.4}", bn - v)),
            f3(g[3]),
            g[3].map_or("–".into(), |v| format!("{:.4}", by - v)),
        );
    }
    group_vals
}

fn group_auc_boot(sel: &[&Vec<&Tr>], sig: &str, seed: u64) -> (Option<f64>, Option<(f64, f64)>) {
    let pairs: Vec<AucPairs> = sel
        .iter()
        .map(|ts| {
            let w: Vec<AucTrack> = ts
                .iter()
                .map(|t| {
                    let b = t.beats.as_ref().expect("beats");
                    auc_track(&b.sig[sig], &b.ok, 1.0 / b.t.len().max(1) as f64)
                })
                .collect();
            auc_pairs(&w)
        })
        .collect();
    let point = mean_of(
        &pairs
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.auc(&(0..sel[i].len()).collect::<Vec<_>>()))
            .collect::<Vec<_>>(),
    );
    let mut rng = metrics::SplitMix(seed);
    let stats: Vec<f64> = (0..REPS)
        .filter_map(|_| {
            let v: Vec<f64> = pairs
                .iter()
                .enumerate()
                .filter_map(|(i, p)| p.auc(&resample(sel[i].len(), &mut rng)))
                .collect();
            mean_of(&v)
        })
        .collect();
    (point, q_ci(stats))
}

/// The AUC of all the beats of the cells `sel` together, each beat equal.
fn group_pooled(sel: &[&Vec<&Tr>], sig: &str) -> Option<f64> {
    let tracks: Vec<AucTrack> = sel
        .iter()
        .flat_map(|ts| ts.iter())
        .map(|t| {
            let b = t.beats.as_ref().expect("beats");
            auc_track(&b.sig[sig], &b.ok, 1.0)
        })
        .collect();
    let p = auc_pairs(&tracks);
    p.auc(&(0..tracks.len()).collect::<Vec<_>>())
}

/// The octave class of each member's own tempo path, per cell.
fn sec_octave(trs: &[Tr], md: &mut String) {
    let _ = writeln!(
        md,
        "\n### Octave class of each member's own tempo path (variant 3)\n\nThe class (ok, double, half, other) of the member's tempo against the truth tempo (4 %, as `eval`); the member's bpm is 60 over the median beat period of its own Viterbi tempo path (`tempo_diag`), and for `chart` the chart's tempo (from today's beats). \
         `today own` is the same path as the chart's (the run checks that its period equals the chart's: {}). Counts `ok/double/half/other` per cell, tracks with beat truth only.\n",
        {
            let same = trs.iter().filter(|t| t.tempo.is_some()).count();
            format!("{same} tracks with a tempo class")
        }
    );
    let names = ["chart", "today own", "SuperFlux", "complex", "flux"];
    let _ = writeln!(md, "| cell | n | {} |\n|---|---|{}", names.join(" | "), "---|".repeat(5));
    let tt: Vec<&Tr> = trs.iter().filter(|t| !t.synthetic && t.tempo.is_some()).collect();
    let cells = by_cell(&tt);
    let count = |ts: &[&Tr], f: &dyn Fn(&Value) -> String| -> String {
        let mut c = [0usize; 4];
        for t in ts {
            let v = t.tempo.as_ref().map(f).unwrap_or_default();
            match v.as_str() {
                "ok" => c[0] += 1,
                "double" => c[1] += 1,
                "half" => c[2] += 1,
                _ => c[3] += 1,
            }
        }
        format!("{}/{}/{}/{}", c[0], c[1], c[2], c[3])
    };
    let mut all: Vec<&Tr> = vec![];
    for (cell, ts) in &cells {
        let cols: Vec<String> = (0..5)
            .map(|k| {
                count(ts, &|v: &Value| {
                    if k == 0 {
                        v["chart"].as_str().unwrap_or("").to_string()
                    } else {
                        v["own"][k - 1].as_str().unwrap_or("").to_string()
                    }
                })
            })
            .collect();
        let _ = writeln!(md, "| {cell} | {} | {} |", ts.len(), cols.join(" | "));
        all.extend(ts.iter());
    }
    let cols: Vec<String> = (0..5)
        .map(|k| {
            count(&all, &|v: &Value| {
                if k == 0 {
                    v["chart"].as_str().unwrap_or("").to_string()
                } else {
                    v["own"][k - 1].as_str().unwrap_or("").to_string()
                }
            })
        })
        .collect();
    let _ = writeln!(md, "| **all** | {} | {} |", all.len(), cols.join(" | "));
    // By drum tag.
    for tag in ["yes", "unknown", "no"] {
        let ts: Vec<&Tr> = all.iter().copied().filter(|t| t.drums == tag).collect();
        let cols: Vec<String> = (0..5)
            .map(|k| {
                count(&ts, &|v: &Value| {
                    if k == 0 {
                        v["chart"].as_str().unwrap_or("").to_string()
                    } else {
                        v["own"][k - 1].as_str().unwrap_or("").to_string()
                    }
                })
            })
            .collect();
        let _ = writeln!(md, "| drum = {tag} | {} | {} |", ts.len(), cols.join(" | "));
    }
}

// ---- calibration --------------------------------------------------------------------------

/// Pool adjacent violators (Zadrozny and Elkan 2002; Barlow et al. 1972): the non-decreasing
/// step function that fits `y` (0/1) against `x` best in squared error. Blocks are
/// `(lowest x, value)`.
struct Isotonic {
    blocks: Vec<(f64, f64)>,
}

impl Isotonic {
    fn fit(x: &[f64], y: &[bool]) -> Isotonic {
        let mut idx: Vec<usize> = (0..x.len()).collect();
        idx.sort_by(|&a, &b| x[a].total_cmp(&x[b]));
        // Equal x values form one point.
        let mut pts: Vec<(f64, f64, f64)> = vec![]; // x, sum y, count
        for &i in &idx {
            match pts.last_mut() {
                Some(p) if p.0 == x[i] => {
                    p.1 += f64::from(y[i]);
                    p.2 += 1.0;
                }
                _ => pts.push((x[i], f64::from(y[i]), 1.0)),
            }
        }
        let mut blocks: Vec<(f64, f64, f64)> = vec![];
        for p in pts {
            blocks.push(p);
            while blocks.len() >= 2 {
                let n = blocks.len();
                let (a, b) = (blocks[n - 2], blocks[n - 1]);
                if a.1 / a.2 > b.1 / b.2 {
                    blocks.truncate(n - 2);
                    blocks.push((a.0, a.1 + b.1, a.2 + b.2));
                } else {
                    break;
                }
            }
        }
        Isotonic {
            blocks: blocks.iter().map(|b| (b.0, b.1 / b.2)).collect(),
        }
    }

    fn predict(&self, x: f64) -> f64 {
        if self.blocks.is_empty() {
            return 0.5;
        }
        let k = self.blocks.partition_point(|b| b.0 <= x);
        self.blocks[k.saturating_sub(1)].1
    }
}

/// Platt 1999: `p = 1 / (1 + exp(-(a x + b)))`, fitted by Newton's method on the log loss.
struct Platt {
    a: f64,
    b: f64,
}

impl Platt {
    fn fit(x: &[f64], y: &[bool]) -> Platt {
        let (mut a, mut b) = (0.0f64, 0.0f64);
        for _ in 0..100 {
            let (mut ga, mut gb, mut haa, mut hab, mut hbb) = (0.0, 0.0, 1e-9, 0.0, 1e-9);
            for (&xi, &yi) in x.iter().zip(y) {
                let p = 1.0 / (1.0 + (-(a * xi + b)).exp());
                let r = p - f64::from(yi);
                let w = p * (1.0 - p);
                ga += r * xi;
                gb += r;
                haa += w * xi * xi;
                hab += w * xi;
                hbb += w;
            }
            let det = haa * hbb - hab * hab;
            if det.abs() < 1e-18 {
                break;
            }
            let (da, db) = ((hbb * ga - hab * gb) / det, (haa * gb - hab * ga) / det);
            let step = 1.0f64.min(8.0 / (da.abs() + db.abs()).max(1e-12));
            a -= step * da;
            b -= step * db;
            if da.abs() + db.abs() < 1e-9 {
                break;
            }
        }
        Platt { a, b }
    }

    fn predict(&self, x: f64) -> f64 {
        1.0 / (1.0 + (-(self.a * x + self.b)).exp())
    }
}

/// Per-track reliability bins and what is needed to score a map.
fn bins_of(conf: &[f64], ok: &[bool]) -> [metrics::Bin; metrics::ECE_BINS] {
    metrics::reliability_bins(conf, ok)
}

fn ece_boot(per_track: &[[metrics::Bin; metrics::ECE_BINS]], seed: u64) -> (Option<f64>, Option<(f64, f64)>) {
    let sum = |idx: &[usize]| {
        let mut tot = [metrics::Bin::default(); metrics::ECE_BINS];
        for &i in idx {
            for (t, b) in tot.iter_mut().zip(&per_track[i]) {
                t.n += b.n;
                t.conf += b.conf;
                t.hit += b.hit;
            }
        }
        metrics::ece(&tot)
    };
    let all: Vec<usize> = (0..per_track.len()).collect();
    let mut rng = metrics::SplitMix(seed);
    let stats: Vec<f64> = (0..REPS)
        .filter_map(|_| sum(&resample(per_track.len(), &mut rng)))
        .collect();
    (sum(&all), q_ci(stats))
}

/// What M3 makes of one signal: the calibrated values of every beat (out of fold for the tracks
/// that were used to fit, the full map for the others) and the table.
struct Calibrated {
    sig: &'static str,
    kind: &'static str,
    breakpoints: usize,
    /// Per track (index into `trs`), the calibrated confidence per beat.
    values: Vec<Option<Vec<f64>>>,
    iso_ece: Option<f64>,
    platt_ece: Option<f64>,
    blocks: Vec<(f64, f64)>,
}

fn fold_of(t: &Tr) -> u64 {
    metrics::fnv1a(t.group.as_bytes()) % FOLDS
}

/// The tracks the map is fitted on and scored on: real dev tracks whose beats are right or wrong.
fn fit_tracks(trs: &[Tr]) -> Vec<usize> {
    (0..trs.len())
        .filter(|&i| {
            let t = &trs[i];
            !t.synthetic && t.scored && (t.nobeat || t.truth.len() >= 2)
        })
        .collect()
}

fn collect_xy(trs: &[Tr], idx: &[usize], sig: &str) -> (Vec<f64>, Vec<bool>) {
    let (mut x, mut y) = (vec![], vec![]);
    for &i in idx {
        let b = trs[i].beats.as_ref().expect("beats");
        x.extend_from_slice(&b.sig[sig]);
        y.extend_from_slice(&b.ok);
    }
    (x, y)
}

fn calibrate(trs: &[Tr], sig: &'static str) -> Calibrated {
    let fit = fit_tracks(trs);
    let (x, y) = collect_xy(trs, &fit, sig);
    let full_iso = Isotonic::fit(&x, &y);
    let full_platt = Platt::fit(&x, &y);
    let mut iso: Vec<Option<Vec<f64>>> = vec![None; trs.len()];
    let mut plt: Vec<Option<Vec<f64>>> = vec![None; trs.len()];
    for fold in 0..FOLDS {
        let train: Vec<usize> = fit.iter().copied().filter(|&i| fold_of(&trs[i]) != fold).collect();
        let (xt, yt) = collect_xy(trs, &train, sig);
        let (mi, mp) = (Isotonic::fit(&xt, &yt), Platt::fit(&xt, &yt));
        for &i in fit.iter().filter(|&&i| fold_of(&trs[i]) == fold) {
            let s = &trs[i].beats.as_ref().expect("beats").sig[sig];
            iso[i] = Some(s.iter().map(|&v| mi.predict(v)).collect());
            plt[i] = Some(s.iter().map(|&v| mp.predict(v)).collect());
        }
    }
    let ece_of = |v: &[Option<Vec<f64>>]| -> Option<f64> {
        let mut tot = [metrics::Bin::default(); metrics::ECE_BINS];
        for &i in &fit {
            let b = trs[i].beats.as_ref().expect("beats");
            let bins = bins_of(v[i].as_ref()?, &b.ok);
            for (t, b) in tot.iter_mut().zip(&bins) {
                t.n += b.n;
                t.conf += b.conf;
                t.hit += b.hit;
            }
        }
        metrics::ece(&tot)
    };
    let (iso_ece, platt_ece) = (ece_of(&iso), ece_of(&plt));
    let breakpoints = full_iso.blocks.len();
    let use_platt = breakpoints > MAX_BREAKPOINTS
        && matches!((iso_ece, platt_ece), (Some(i), Some(p)) if p <= i + PLATT_MARGIN);
    // Out of fold values for the tracks of the fit; the full map for every other track.
    let mut values = if use_platt { plt } else { iso };
    for (i, t) in trs.iter().enumerate() {
        if let (None, Some(b)) = (&values[i], &t.beats) {
            {
                let s = &b.sig[sig];
                values[i] = Some(
                    s.iter()
                        .map(|&v| if use_platt { full_platt.predict(v) } else { full_iso.predict(v) })
                        .collect(),
                );
            }
        }
    }
    Calibrated {
        sig,
        kind: if use_platt { "logistic (Platt)" } else { "isotonic (PAV)" },
        breakpoints,
        values,
        iso_ece,
        platt_ece,
        blocks: full_iso.blocks,
    }
}

// ---- regions ------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Cfg {
    on: f64,
    off: f64,
    min: usize,
}

fn configs() -> Vec<Cfg> {
    let mut v = vec![];
    for on in REGION_ON {
        for drop in REGION_OFF_DROP {
            for min in REGION_MIN {
                v.push(Cfg {
                    on,
                    off: ((on - drop) * 10.0f64).round() / 10.0,
                    min,
                });
            }
        }
    }
    v
}

fn median_of(v: &[f64]) -> f64 {
    metrics::median(v).unwrap_or(0.0)
}

fn edge_period(beats: &[f64], tail: bool) -> Option<f64> {
    if beats.len() < 2 {
        return None;
    }
    let ibi: Vec<f64> = beats.windows(2).map(|w| w[1] - w[0]).collect();
    let part = if tail { &ibi[ibi.len().saturating_sub(4)..] } else { &ibi[..ibi.len().min(4)] };
    metrics::median(part)
}

/// Whether the grids extrapolated from both sides of the gap between two regions (as beat index
/// ranges of `bt`) agree within the evaluation's beat window (as `diag_pulse_report.rs` does).
fn grids_agree(bt: &[f64], a: (usize, usize), b: (usize, usize)) -> bool {
    let (ba, bb) = (&bt[a.0..=a.1], &bt[b.0..=b.1]);
    let (Some(&ta), Some(&tb)) = (ba.last(), bb.first()) else {
        return false;
    };
    let (Some(pa), Some(pb)) = (edge_period(ba, true), edge_period(bb, false)) else {
        return false;
    };
    if pa <= 0.0 || pb <= 0.0 {
        return false;
    }
    let gap = tb - ta;
    let ea = (ta + (gap / pa).round().max(1.0) * pa - tb).abs();
    let eb = (tb - (gap / pb).round().max(1.0) * pb - ta).abs();
    ea <= metrics::BEAT_WINDOW && eb <= metrics::BEAT_WINDOW
}

/// The regions of a track as inclusive beat ranges: hysteresis over the calibrated confidence (on
/// at or above `on`, off below `off`), gaps of up to [`MAX_GAP_BARS`] bars bridged where the grids
/// agree, then those shorter than `min` beats dropped.
fn regions(conf: &[f64], t: &[f64], meter: u32, cfg: Cfg) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = vec![];
    let mut start: Option<usize> = None;
    for (k, &v) in conf.iter().enumerate() {
        match start {
            None if v >= cfg.on => start = Some(k),
            Some(s) if v < cfg.off => {
                runs.push((s, k - 1));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        runs.push((s, conf.len() - 1));
    }
    let ibi: Vec<f64> = t.windows(2).map(|w| w[1] - w[0]).collect();
    let bar = f64::from(meter.max(1)) * median_of(&ibi);
    let mut merged: Vec<(usize, usize)> = vec![];
    for r in runs {
        match merged.last_mut() {
            Some(prev) if t[r.0] - t[prev.1] <= MAX_GAP_BARS * bar && grids_agree(t, *prev, r) => prev.1 = r.1,
            _ => merged.push(r),
        }
    }
    merged.retain(|r| r.1 - r.0 + 1 >= cfg.min);
    merged
}

#[derive(Clone, Default)]
struct RegionRes {
    right_in: f64,
    wrong_in: f64,
    right_out: f64,
    wrong_out: f64,
    n_truth: f64,
    objective: f64,
    kept: f64,
    cml_in: Option<f64>,
    f_in: Option<f64>,
    coverage: f64,
    any: bool,
}

fn eval_regions(t: &Tr, regs: &[(usize, usize)]) -> RegionRes {
    let b = t.beats.as_ref().expect("beats");
    let n = b.t.len();
    let mut inside = vec![false; n];
    for r in regs {
        inside[r.0..=r.1].fill(true);
    }
    let mut res = RegionRes {
        n_truth: t.truth.len() as f64,
        any: !regs.is_empty(),
        ..RegionRes::default()
    };
    for (&inn, &ok) in inside.iter().zip(&b.ok) {
        match (inn, ok) {
            (true, true) => res.right_in += 1.0,
            (true, false) => res.wrong_in += 1.0,
            (false, true) => res.right_out += 1.0,
            (false, false) => res.wrong_out += 1.0,
        }
    }
    res.kept = if n > 0 { inside.iter().filter(|&&x| x).count() as f64 / n as f64 } else { 1.0 };
    if res.n_truth > 0.0 {
        res.objective = (res.right_in - res.wrong_in) / res.n_truth;
    }
    let ibi: Vec<f64> = b.t.windows(2).map(|w| w[1] - w[0]).collect();
    let half = median_of(&ibi) / 2.0;
    let (mut c_num, mut f_num, mut den) = (0.0, 0.0, 0.0);
    for r in regs {
        let est = &b.t[r.0..=r.1];
        let (lo, hi) = (est[0] - half, est[est.len() - 1] + half);
        let tr: Vec<f64> = t.truth.iter().copied().filter(|&x| x >= lo && x <= hi).collect();
        if tr.len() < 2 {
            continue;
        }
        let cml = if est.len() < 2 { 0.0 } else { metrics::continuity(&tr, est).cml_t };
        c_num += cml * tr.len() as f64;
        f_num += metrics::beat_f(&tr, est) * tr.len() as f64;
        den += tr.len() as f64;
    }
    if den > 0.0 {
        res.cml_in = Some(c_num / den);
        res.f_in = Some(f_num / den);
    }
    res.coverage = regs
        .iter()
        .map(|r| b.t[r.1] - b.t[r.0] + 2.0 * half)
        .sum::<f64>()
        / t.duration.max(1e-9);
    res
}

/// "No regions", today's song gate: every beat inside when the song's pulse reaches the gate,
/// nothing otherwise.
fn baseline(t: &Tr) -> RegionRes {
    let n = t.beats.as_ref().map_or(0, |b| b.t.len());
    if t.song_pulse >= TODAY_GATE && n > 0 {
        eval_regions(t, &[(0, n - 1)])
    } else {
        let mut r = eval_regions(t, &[]);
        r.kept = 0.0;
        r
    }
}

/// The cell-balanced mean of `f` over the tracks of `idx` grouped by cell, restricted to the
/// groups `members`.
fn cell_mean<T>(
    trs: &[Tr],
    idx: &[usize],
    res: &[T],
    members: &[&str],
    f: impl Fn(&T) -> Option<f64>,
) -> Option<f64> {
    let mut cells: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for (k, &i) in idx.iter().enumerate() {
        if let (true, Some(v)) = (members.contains(&group_name(&trs[i])), f(&res[k])) {
            cells.entry(trs[i].cell.as_str()).or_default().push(v);
        }
    }
    mean_of(&cells.values().filter_map(|v| mean_of(v)).collect::<Vec<_>>())
}

/// The per-cell selectivity statistic over `items`: wrong-out % minus right-out %.
fn selectivity(items: &[&RegionRes]) -> Option<f64> {
    let s = |f: fn(&RegionRes) -> f64| items.iter().map(|r| f(r)).sum::<f64>();
    let (wo, wt) = (s(|r| r.wrong_out), s(|r| r.wrong_out + r.wrong_in));
    let (ro, rt) = (s(|r| r.right_out), s(|r| r.right_out + r.right_in));
    (wt > 0.0 && rt > 0.0).then(|| 100.0 * (wo / wt - ro / rt))
}

fn sel_ci(items: &[&RegionRes], seed: u64) -> Option<(f64, f64)> {
    let mut rng = metrics::SplitMix(seed);
    q_ci(
        (0..REPS)
            .filter_map(|_| {
                let s: Vec<&RegionRes> = resample(items.len(), &mut rng).iter().map(|&i| items[i]).collect();
                selectivity(&s)
            })
            .collect(),
    )
}

fn sec_m3(trs: &[Tr], within: &[&'static str], md: &mut String, csv: &mut String, extra: &mut String) -> Vec<Calibrated> {
    let _ = writeln!(
        md,
        "\n## M3. Calibration and regions\n\n**Calibration.** The map is isotonic regression by pool-adjacent-violators on the beats of the {} real dev tracks whose beats are right or wrong (tracks with beat truth, and the dev `corpus/rubato` pianos, whose every beat is wrong); \
         the synthetic songs are not used to fit. ECE is out of fold: 5 folds by the split's group (`fnv1a(group) % 5`: piece, album, pack, artist), each fold scored by the map fitted on the other four. \
         Beats are pooled in each cell; the CI resamples the cell's tracks ({REPS} resamples). `before` is the signal as it is (for `conf`: today's `Beat.confidence`). \
         The map has more than {MAX_BREAKPOINTS} breakpoints for most signals, so the logistic map (Platt 1999) is fitted too, and used when its out-of-fold ECE is within {PLATT_MARGIN} of the isotonic one (pooled over the fit tracks).\n",
        fit_tracks(trs).len()
    );
    let fit = fit_tracks(trs);
    let mut cals = vec![];
    let all_sigs: Vec<&'static str> = RULE_SIGS.iter().chain(REF_SIGS.iter()).copied().filter(|s| *s != "f_a_lit").collect();
    for &sig in &all_sigs {
        cals.push(calibrate(trs, sig));
    }
    let _ = writeln!(md, "| signal | breakpoints (isotonic, all dev) | ECE before | OOF ECE isotonic | OOF ECE Platt | map used |\n|---|---|---|---|---|---|");
    for c in &cals {
        let raw: Vec<[metrics::Bin; metrics::ECE_BINS]> = fit
            .iter()
            .map(|&i| {
                let b = trs[i].beats.as_ref().expect("beats");
                bins_of(&b.sig[c.sig], &b.ok)
            })
            .collect();
        let (e0, ci0) = ece_boot(&raw, 31);
        let _ = writeln!(
            md,
            "| `{}` | {} | {} | {} | {} | {} |",
            c.sig,
            c.breakpoints,
            show(e0, ci0, 3),
            f3(c.iso_ece),
            f3(c.platt_ece),
            c.kind
        );
    }
    // ECE per cell, before and after (the signals within 0.01 of the best, and `conf`).
    let _ = writeln!(
        md,
        "\n### ECE per cell, before and after (out of fold, the map in use)\n\n`before` is the raw signal, `after` the calibrated one, each with the CI over the cell's tracks. Signals shown: today's confidence (`conf`) and the rule signals {}.\n",
        within.iter().map(|s| format!("`{s}`")).collect::<Vec<_>>().join(", ")
    );
    let show_sigs: Vec<&Calibrated> = cals.iter().filter(|c| c.sig == "conf" || within.contains(&c.sig)).collect();
    let head: Vec<String> = show_sigs.iter().map(|c| format!("`{}` before → after", c.sig)).collect();
    let _ = writeln!(md, "| cell | n | {} |\n|---|---|{}", head.join(" | "), "---|".repeat(show_sigs.len()));
    let mut cells: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for &i in &fit {
        cells.entry(trs[i].cell.clone()).or_default().push(i);
    }
    let _ = writeln!(csv, "m3_ece,signal,cell,n,before,before_lo,before_hi,after,after_lo,after_hi");
    for (cell, idx) in &cells {
        let mut cols = vec![];
        for c in &show_sigs {
            let (b0, a0): (Vec<_>, Vec<_>) = idx
                .iter()
                .map(|&i| {
                    let b = trs[i].beats.as_ref().expect("beats");
                    (
                        bins_of(&b.sig[c.sig], &b.ok),
                        bins_of(c.values[i].as_ref().expect("calibrated"), &b.ok),
                    )
                })
                .unzip();
            let (e0, c0) = ece_boot(&b0, 41);
            let (e1, c1) = ece_boot(&a0, 42);
            cols.push(format!("{} → {}", show(e0, c0, 3), show(e1, c1, 3)));
            let _ = writeln!(
                csv,
                "m3_ece,{},{cell},{},{},{},{},{},{},{}",
                c.sig,
                idx.len(),
                e0.map_or(String::new(), |v| format!("{v:.4}")),
                c0.map_or(String::new(), |v| format!("{:.4}", v.0)),
                c0.map_or(String::new(), |v| format!("{:.4}", v.1)),
                e1.map_or(String::new(), |v| format!("{v:.4}")),
                c1.map_or(String::new(), |v| format!("{:.4}", v.0)),
                c1.map_or(String::new(), |v| format!("{:.4}", v.1)),
            );
        }
        let _ = writeln!(md, "| {cell} | {} | {} |", idx.len(), cols.join(" | "));
    }
    // Break-point tables.
    let _ = writeln!(extra, "# Isotonic maps fitted on all dev beats (lowest x of the block, value)\n");
    for c in &cals {
        let _ = writeln!(extra, "## {} ({} blocks)\n", c.sig, c.blocks.len());
        let _ = writeln!(
            extra,
            "{}\n",
            c.blocks.iter().map(|b| format!("({:.4}, {:.4})", b.0, b.1)).collect::<Vec<_>>().join(" ")
        );
    }

    // Trust share.
    let _ = writeln!(
        md,
        "\n### Trust share: beats with calibrated confidence ≥ 0.5, per track\n\nToday every chart beat is trusted. Per cell on drum = yes and unknown tracks: the mean over tracks of the share of the track's beats at or above 0.5, the share of tracks that keep ≥ 98 % of their beats, and the 10th percentile of the track shares. Out-of-fold values.\n"
    );
    let show_sigs2: Vec<&Calibrated> = cals.iter().collect();
    let _ = writeln!(
        md,
        "| cell | drums | n | {} |\n|---|---|---|{}",
        show_sigs2.iter().map(|c| format!("`{}`", c.sig)).collect::<Vec<_>>().join(" | "),
        "---|".repeat(show_sigs2.len())
    );
    for (cell, idx) in &cells {
        let drums = &trs[idx[0]].drums;
        if drums == "no" {
            continue;
        }
        let cols: Vec<String> = show_sigs2
            .iter()
            .map(|c| {
                let sh: Vec<f64> = idx
                    .iter()
                    .map(|&i| {
                        let v = c.values[i].as_ref().expect("calibrated");
                        v.iter().filter(|&&x| x >= 0.5).count() as f64 / v.len().max(1) as f64
                    })
                    .collect();
                let ge98 = sh.iter().filter(|&&s| s >= KEEP_DRUM).count();
                let mut s2 = sh.clone();
                s2.sort_by(f64::total_cmp);
                format!(
                    "{:.3} / {ge98}/{} / {:.2}",
                    mean_of(&sh).unwrap_or(0.0),
                    sh.len(),
                    s2[((s2.len() - 1) as f64 * 0.1).round() as usize]
                )
            })
            .collect();
        let _ = writeln!(md, "| {cell} | {drums} | {} | {} |", idx.len(), cols.join(" | "));
    }
    let _ = writeln!(md, "\n(each cell: mean share / tracks with share ≥ 0.98 / 10th percentile)\n");

    // The region sweep.
    let sweep_sigs: Vec<&Calibrated> = cals.iter().filter(|c| RULE_SIGS.contains(&c.sig)).collect();
    let cfgs = configs();
    let scored: Vec<usize> = fit.iter().copied().filter(|&i| !trs[i].nobeat).collect();
    let nob: Vec<usize> = (0..trs.len())
        .filter(|&i| trs[i].nobeat && trs[i].beats.is_some())
        .collect();
    let base: Vec<RegionRes> = scored.iter().map(|&i| baseline(&trs[i])).collect();
    let _ = writeln!(
        md,
        "\n### Regions: the sweep (all five rule signals; within 0.01 of the best rule-input AUC: {})\n\n\
         Hysteresis over the calibrated confidence of the chart's beats (on at ≥ `on`, off below `off`), gaps of up to {MAX_GAP_BARS} bars bridged where the grids extrapolated from both sides agree within 70 ms, then regions shorter than `min` beats dropped (bridging before the length filter, as in 2.0-P). \
         **Objective**, per track with beat truth: (chart beats inside regions that are correct − chart beats inside regions that are wrong) / truth beats; a track with no region scores 0; cell-balanced mean. The baseline is \"no regions\" with today's song gate (`song_pulse ≥ {TODAY_GATE}`: all beats inside; below: no beat, 0). \
         Also reported (outside the objective): CMLt and beat F inside the regions (per region, weighted by its truth beats), coverage. \
         **Constraints**: drum = yes tracks keep ≥ {KEEP_DRUM} of today's chart beats inside regions (reported as the cell-balanced mean of the per-cell pooled share, and the lowest cell); no-beat tracks have no region. \
         **Selectivity** per cell: right-out % (correct beats outside) and wrong-out % (wrong beats outside); the paired CI of (wrong-out % − right-out %) over the cell's tracks.\n\n\
         *Reading note for the objective.* The earlier wording of the objective in the brief penalised wrong beats *outside* regions, which no region set can improve on (\"no regions\" has nothing outside); this report uses the rev-2 text (correct inside − wrong inside). \
         Every count is in the CSV (`regions-<signal>.csv`: right/wrong inside/outside per cell), so another form can be recomputed.\n",
        within.iter().map(|s| format!("`{s}`")).collect::<Vec<_>>().join(", ")
    );
    let groups = [("nu", vec!["no", "unknown"]), ("no", vec!["no"]), ("unknown", vec!["unknown"]), ("yes", vec!["yes"]), ("asap", vec!["asap"])];
    let base_obj = |m: &[&str]| cell_mean(trs, &scored, &base, m, |r| Some(r.objective));
    let _ = writeln!(
        md,
        "**Baseline (no regions, today's song gate)**: objective {} on drum = no + unknown (without ASAP), {} on no, {} on unknown, {} on yes, {} on ASAP.\n",
        f3(base_obj(&["no", "unknown"])),
        f3(base_obj(&["no"])),
        f3(base_obj(&["unknown"])),
        f3(base_obj(&["yes"])),
        f3(base_obj(&["asap"]))
    );
    for c in &sweep_sigs {
        let mut res: Vec<Vec<RegionRes>> = vec![];
        let mut nob_res: Vec<Vec<RegionRes>> = vec![];
        for cfg in &cfgs {
            res.push(
                scored
                    .iter()
                    .map(|&i| {
                        let t = &trs[i];
                        let b = t.beats.as_ref().expect("beats");
                        eval_regions(t, &regions(c.values[i].as_ref().expect("calibrated"), &b.t, t.meter, *cfg))
                    })
                    .collect(),
            );
            nob_res.push(
                nob.iter()
                    .map(|&i| {
                        let t = &trs[i];
                        let b = t.beats.as_ref().expect("beats");
                        let mut r = eval_regions(t, &regions(c.values[i].as_ref().expect("calibrated"), &b.t, t.meter, *cfg));
                        r.n_truth = 0.0;
                        r
                    })
                    .collect(),
            );
        }
        let _ = writeln!(md, "\n#### `{}` ({})\n", c.sig, c.kind);
        let _ = writeln!(
            md,
            "| on | off | min | objective no+unknown | objective yes | objective no | objective unknown | drum = yes kept (cell-balanced / lowest cell) | no-beat tracks with a region | CMLt in (no+unk) | beat F in (no+unk) | cover % (no+unk) | wrong-out − right-out, % (no+unk, CI) |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|"
        );
        let _ = writeln!(csv, "m3_regions,signal,on,off,min,group,cell,tracks,objective,right_in,wrong_in,right_out,wrong_out,kept,wrong_minus_right_out,sel_lo,sel_hi,cml_in,f_in,coverage");
        for (ki, cfg) in cfgs.iter().enumerate() {
            let r = &res[ki];
            let o = |m: &[&str]| cell_mean(trs, &scored, r, m, |x| Some(x.objective));
            // Drum = yes kept share: per cell pooled, then mean and min.
            let mut kept: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
            for (k, &i) in scored.iter().enumerate() {
                if group_name(&trs[i]) == "yes" {
                    let n = trs[i].beats.as_ref().map_or(0.0, |b| b.t.len() as f64);
                    let e = kept.entry(trs[i].cell.as_str()).or_default();
                    e.0 += r[k].kept * n;
                    e.1 += n;
                }
            }
            let shares: Vec<f64> = kept.values().filter(|v| v.1 > 0.0).map(|v| v.0 / v.1).collect();
            let nob_any = nob_res[ki].iter().filter(|x| x.any).count();
            let cml = cell_mean(trs, &scored, r, &["no", "unknown"], |x| x.cml_in);
            let fin = cell_mean(trs, &scored, r, &["no", "unknown"], |x| x.f_in);
            let cov = cell_mean(trs, &scored, r, &["no", "unknown"], |x| Some(x.coverage * 100.0));
            // Selectivity: cell-balanced, tracks resampled within cells.
            let mut per_cell: BTreeMap<&str, Vec<&RegionRes>> = BTreeMap::new();
            for (k, &i) in scored.iter().enumerate() {
                if ["no", "unknown"].contains(&group_name(&trs[i])) {
                    per_cell.entry(trs[i].cell.as_str()).or_default().push(&r[k]);
                }
            }
            let sel_cells: Vec<Option<f64>> = per_cell.values().map(|v| selectivity(v)).collect();
            let sel_point = mean_of(&sel_cells.iter().flatten().copied().collect::<Vec<_>>());
            let mut rng = metrics::SplitMix(500 + ki as u64);
            let sel_ci_g = q_ci(
                (0..REPS)
                    .filter_map(|_| {
                        let v: Vec<f64> = per_cell
                            .values()
                            .filter_map(|items| {
                                let s: Vec<&RegionRes> = resample(items.len(), &mut rng).iter().map(|&j| items[j]).collect();
                                selectivity(&s)
                            })
                            .collect();
                        mean_of(&v)
                    })
                    .collect(),
            );
            let _ = writeln!(
                md,
                "| {:.1} | {:.1} | {} | {} | {} | {} | {} | {} / {} | {}/{} | {} | {} | {} | {} |",
                cfg.on,
                cfg.off,
                cfg.min,
                f3(o(&["no", "unknown"])),
                f3(o(&["yes"])),
                f3(o(&["no"])),
                f3(o(&["unknown"])),
                f3(mean_of(&shares)),
                f3(shares.iter().copied().fold(None, |a: Option<f64>, v| Some(a.map_or(v, |x| x.min(v))))),
                nob_any,
                nob.len(),
                f3(cml),
                f3(fin),
                f2(cov),
                show(sel_point, sel_ci_g, 1),
            );
            // CSV per cell.
            let mut cell_items: BTreeMap<&str, Vec<(&Tr, &RegionRes)>> = BTreeMap::new();
            for (k, &i) in scored.iter().enumerate() {
                cell_items.entry(trs[i].cell.as_str()).or_default().push((&trs[i], &r[k]));
            }
            for (cell, items) in &cell_items {
                let rs: Vec<&RegionRes> = items.iter().map(|x| x.1).collect();
                let s = |f: fn(&RegionRes) -> f64| rs.iter().map(|r| f(r)).sum::<f64>();
                let objs: Vec<f64> = rs.iter().map(|r| r.objective).collect();
                let sp = selectivity(&rs);
                let sc = sel_ci(&rs, 900 + ki as u64);
                let cmls: Vec<f64> = rs.iter().filter_map(|r| r.cml_in).collect();
                let fs: Vec<f64> = rs.iter().filter_map(|r| r.f_in).collect();
                let kept = rs.iter().map(|r| r.kept).sum::<f64>() / rs.len() as f64;
                let _ = writeln!(
                    csv,
                    "m3_regions,{},{:.1},{:.1},{},{},{cell},{},{:.4},{},{},{},{},{kept:.4},{},{},{},{},{},{:.4}",
                    c.sig,
                    cfg.on,
                    cfg.off,
                    cfg.min,
                    group_name(items[0].0),
                    rs.len(),
                    mean_of(&objs).unwrap_or(0.0),
                    s(|r| r.right_in),
                    s(|r| r.wrong_in),
                    s(|r| r.right_out),
                    s(|r| r.wrong_out),
                    sp.map_or(String::new(), |v| format!("{v:.3}")),
                    sc.map_or(String::new(), |v| format!("{:.3}", v.0)),
                    sc.map_or(String::new(), |v| format!("{:.3}", v.1)),
                    mean_of(&cmls).map_or(String::new(), |v| format!("{v:.4}")),
                    mean_of(&fs).map_or(String::new(), |v| format!("{v:.4}")),
                    rs.iter().map(|r| r.coverage).sum::<f64>() / rs.len() as f64,
                );
            }
        }
        let _ = groups.len();
    }
    // No-beat songs: how much trust they get.
    let _ = writeln!(md, "\n### No-beat songs: beats with calibrated confidence ≥ 0.5\n\nThe acceptance wants none. Per song, the number of chart beats and, per signal, how many have a calibrated confidence ≥ 0.5 (dev `corpus/rubato` out of fold; the synthetic songs with the map fitted on all real dev beats).\n");
    let sc: Vec<&Calibrated> = cals.iter().collect();
    let _ = writeln!(md, "| song | beats | {} |\n|---|---|{}", sc.iter().map(|c| format!("`{}`", c.sig)).collect::<Vec<_>>().join(" | "), "---|".repeat(sc.len()));
    for &i in &nob {
        let t = &trs[i];
        let n = t.beats.as_ref().map_or(0, |b| b.t.len());
        let cols: Vec<String> = sc
            .iter()
            .map(|c| format!("{}", c.values[i].as_ref().map_or(0, |v| v.iter().filter(|&&x| x >= 0.5).count())))
            .collect();
        let _ = writeln!(md, "| {} | {n} | {} |", if t.synthetic { t.audio.clone() } else { format!("{} (real, dev)", file_name(&t.audio)) }, cols.join(" | "));
    }
    cals
}

fn f2(v: Option<f64>) -> String {
    v.map_or("–".into(), |v| format!("{v:.2}"))
}

fn file_name(p: &str) -> String {
    Path::new(p).file_name().map_or(p.to_string(), |s| s.to_string_lossy().into_owned())
}

// ---- M5 -----------------------------------------------------------------------------------

/// The weighted quantile of `(value, weight)` pairs (the lowest value whose cumulative weight
/// reaches `q` of the total).
fn wquantile(mut v: Vec<(f64, f64)>, q: f64) -> f64 {
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = v.iter().map(|x| x.1).sum();
    let mut acc = 0.0;
    for (x, w) in &v {
        acc += w;
        if acc >= q * total - 1e-12 {
            return *x;
        }
    }
    v.last().map_or(0.0, |x| x.0)
}

fn ramp(m: f64, a: f64, b: f64) -> f64 {
    if a >= b {
        return f64::from(m >= b);
    }
    ((m - a) / (b - a)).clamp(0.0, 1.0)
}

fn sec_m5(trs: &[Tr], md: &mut String, csv: &mut String) {
    let p = Params::default();
    let real: Vec<&Tr> = trs.iter().filter(|t| !t.synthetic).collect();
    let _ = writeln!(
        md,
        "\n## M5. Drum weight under the stage-2 mechanism\n\n\
         **Mechanism (C2, simulated after `pick`)**: per event of `low`, `mid` and `high`, the weight `max(w_song, w_window)`; the event is kept when `strength × weight ≥ pick_floor` ({}); a `mid` event that is not kept is moved into the harmonic stream (not counted in the phantom rate), `low` and `high` events that are not kept are dropped. \
         `w_song` is the ramp of the song's measure; `w_window` is the same ramp of the median windowed mid-band share at the events of the measure's stream within `window / 2` either side of the event (0 when there are none). Measure (iii) reads the `low` stream, measure (i) the `mid` stream; the window measure uses the same stream. \
         Candidates: a ∈ {{drum = no p50, p75}}, b = drum = yes p1; where a ≥ b the weight is a step at b. The values of a and b are the cell-balanced quantiles `BALANCED.md` publishes (each cell weighs the same, real dev tracks); this run's own quantiles are printed below. \
         **Phantom rate** = kept `low + mid + high` events per second on drum = no tracks (cell-balanced mean over those cells). \
         **Cap**: share of dev drum = yes tracks (real) with `w_song < 1`. The window mechanism is not part of the cap.\n",
        p.pick_floor
    );
    let drum_cells = by_cell(&real.iter().copied().filter(|t| t.drums == "yes").collect::<Vec<_>>());
    let no_cells = by_cell(&real.iter().copied().filter(|t| t.drums == "no").collect::<Vec<_>>());
    let q = |measure: usize, cells: &BTreeMap<String, Vec<&Tr>>, qq: f64| -> f64 {
        let v: Vec<(f64, f64)> = cells
            .values()
            .flat_map(|ts| ts.iter().map(move |t| (if measure == 0 { t.m_iii } else { t.m_i }, 1.0 / ts.len() as f64)))
            .collect();
        wquantile(v, qq)
    };
    let _ = writeln!(md, "**Quantiles (cell-balanced, this run)** against the values in `BALANCED.md` (yes p1 / no p50 / no p75): (i) {:.4} / {:.4} / {:.4} against 0.0544 / 0.0576 / 0.0652; (iii) {:.4} / {:.4} / {:.4} against 0.0482 / 0.0405 / 0.0588. {} drum = yes cells, {} drum = no cells.\n",
        q(1, &drum_cells, 0.01), q(1, &no_cells, 0.5), q(1, &no_cells, 0.75),
        q(0, &drum_cells, 0.01), q(0, &no_cells, 0.5), q(0, &no_cells, 0.75),
        drum_cells.len(), no_cells.len());
    let _ = writeln!(csv, "m5,measure,a_name,a,b,window,cap_tracks,cap_total,drum_events_dropped_pct,phantom_balanced,cell,phantom_cell");
    let _ = writeln!(
        md,
        "| measure | a | ramp (a, b) | window | drum = yes tracks with w_song < 1 | drum events not kept % (yes tracks) | phantom ev/s, drum = no cells (balanced) | per cell | piano_then_drums: kept before / after 15 s |\n|---|---|---|---|---|---|---|---|---|"
    );
    for measure in [1usize, 0] {
        let name = if measure == 1 { "(i) mid" } else { "(iii) low" };
        // This run's cell-balanced quantiles, to 4 decimals (the stage-2 C2b re-pick: the measure
        // reads the picked events, so its operating point belongs to the `pick` it was made with;
        // the values `BALANCED.md` published, for the old `pick`, are printed above).
        let cells_q = |cells: &BTreeMap<String, Vec<&Tr>>, qq: f64| (q(measure, cells, qq) * 1e4).round() / 1e4;
        let b = cells_q(&drum_cells, 0.01);
        let published_a = [cells_q(&no_cells, 0.5), cells_q(&no_cells, 0.75)];
        for (aname, a) in [("no p50", published_a[0]), ("no p75", published_a[1])] {
            for window in [0.0f64, 8.0, 16.0] {
                let weight = |t: &Tr, time: f64| -> f64 {
                    let m = if measure == 0 { t.m_iii } else { t.m_i };
                    let ws = ramp(m, a, b);
                    if window == 0.0 {
                        return ws;
                    }
                    let (ev, sh) = if measure == 0 { (&t.ev[0], &t.sh_low) } else { (&t.ev[1], &t.sh_mid) };
                    let lo = ev.partition_point(|e| e[0] < time - window / 2.0);
                    let hi = ev.partition_point(|e| e[0] <= time + window / 2.0);
                    let ww = if hi > lo { ramp(median_of(&sh[lo..hi]), a, b) } else { 0.0 };
                    ws.max(ww)
                };
                let kept_of = |t: &Tr| -> (usize, usize, [Vec<f64>; 3]) {
                    let mut tot = 0;
                    let mut kept_n = 0;
                    let mut kept: [Vec<f64>; 3] = Default::default();
                    for (events, out) in t.ev.iter().zip(kept.iter_mut()) {
                        for e in events {
                            tot += 1;
                            let w = weight(t, e[0]);
                            if ((e[1] * w) as f32) >= p.pick_floor {
                                kept_n += 1;
                                out.push(e[0]);
                            }
                        }
                    }
                    (tot, kept_n, kept)
                };
                let cap_tracks = drum_cells
                    .values()
                    .flat_map(|ts| ts.iter())
                    .filter(|t| ramp(if measure == 0 { t.m_iii } else { t.m_i }, a, b) < 1.0)
                    .count();
                let cap_total: usize = drum_cells.values().map(Vec::len).sum();
                let (mut tot, mut dropped) = (0usize, 0usize);
                for t in drum_cells.values().flat_map(|ts| ts.iter()) {
                    let (n, k, _) = kept_of(t);
                    tot += n;
                    dropped += n - k;
                }
                let mut cell_rates = vec![];
                for (cell, ts) in &no_cells {
                    let r: Vec<f64> = ts.iter().map(|t| {
                        let (_, k, _) = kept_of(t);
                        k as f64 / t.duration.max(1e-9)
                    }).collect();
                    cell_rates.push((cell.clone(), mean_of(&r).unwrap_or(0.0)));
                }
                let phantom = mean_of(&cell_rates.iter().map(|c| c.1).collect::<Vec<_>>()).unwrap_or(0.0);
                let ptd = trs.iter().find(|t| t.synthetic && t.audio == "piano_then_drums").map(|t| {
                    let (_, _, k) = kept_of(t);
                    let before: usize = k.iter().map(|v| v.iter().filter(|&&x| x < 15.0).count()).sum();
                    let after: usize = k.iter().map(|v| v.iter().filter(|&&x| x >= 15.0).count()).sum();
                    let all: [usize; 2] = [0, 1].map(|h| {
                        t.ev.iter().flatten().filter(|e| (e[0] >= 15.0) == (h == 1)).count()
                    });
                    format!("{before}/{} → {after}/{}", all[0], all[1])
                });
                let per = cell_rates.iter().map(|(c, r)| format!("{} {:.2}", c.trim_start_matches("corpus/"), r)).collect::<Vec<_>>().join("; ");
                let _ = writeln!(
                    md,
                    "| {name} | {aname} = {a:.4} | ({}, {b:.4}) | {} | {cap_tracks}/{cap_total} = {:.1} % | {:.2} | {phantom:.2} | {per} | {} |",
                    if a >= b { format!("step at {b:.4}") } else { format!("{a:.4}") },
                    if window == 0.0 { "song only".into() } else { format!("{window} s") },
                    100.0 * cap_tracks as f64 / cap_total.max(1) as f64,
                    100.0 * dropped as f64 / tot.max(1) as f64,
                    ptd.unwrap_or_default(),
                );
                let _ = writeln!(
                    csv,
                    "m5,{name},{aname},{a:.4},{b:.4},{window},{cap_tracks},{cap_total},{:.3},{phantom:.3},,",
                    100.0 * dropped as f64 / tot.max(1) as f64
                );
            }
        }
    }
}

// ---- the command --------------------------------------------------------------------------

fn cmd_report(a: &Args) -> Result<()> {
    let input = a.input.clone().context("--in is needed (the directory of rows.jsonl)")?;
    let out = a.out.clone().context("--out is needed")?;
    fs::create_dir_all(&out)?;
    let mut rows = read_rows(&input.join("rows.jsonl"))?;
    if let Some(s) = &a.synth {
        rows.extend(read_rows(&s.join("rows.jsonl"))?);
    }
    let failed = rows.iter().filter(|r| r.get("error").is_some()).count();
    let trs: Vec<Tr> = rows.iter().filter_map(load_tr).collect();
    let mut md = String::new();
    let _ = writeln!(
        md,
        "# Stage 2.1: measurements M1 to M5 (dev only, no chart change)\n\n{} rows ({} real dev tracks, {} synthetic songs), {failed} failed. Every table is a number a decision rule of the stage-2 design needs; nothing below applies a rule or names a winner (readings are marked as readings).\n",
        trs.len(),
        trs.iter().filter(|t| !t.synthetic).count(),
        trs.iter().filter(|t| t.synthetic).count()
    );
    let mut m1csv = String::new();
    sec_m1(&trs, &mut md, &mut m1csv);
    fs::write(out.join("m1.csv"), &m1csv)?;
    let mut m2csv = String::new();
    let g = sec_m2(&trs, &mut md, &mut m2csv);
    sec_octave(&trs, &mut md);
    fs::write(out.join("m2.csv"), &m2csv)?;
    // The signals within 0.01 of the best on the rule input (all rule signals: the one the M3 text
    // asks the calibration for).
    let best = RULE_SIGS.iter().filter_map(|s| g[s][0]).fold(f64::NEG_INFINITY, f64::max);
    let within: Vec<&'static str> = RULE_SIGS
        .iter()
        .copied()
        .filter(|s| g[s][0].is_some_and(|v| v >= best - M2_MARGIN))
        .collect();
    let mut m3csv = String::new();
    let mut maps = String::new();
    let cals = sec_m3(&trs, &within, &mut md, &mut m3csv, &mut maps);
    let _ = cals;
    fs::write(out.join("m3.csv"), &m3csv)?;
    fs::write(out.join("isotonic-maps.md"), &maps)?;
    let mut m5csv = String::new();
    sec_m5(&trs, &mut md, &mut m5csv);
    fs::write(out.join("m5.csv"), &m5csv)?;
    if let Some(n) = &a.notes {
        md.push('\n');
        md.push_str(&fs::read_to_string(n)?);
    }
    fs::write(out.join("REPORT.md"), md)?;
    eprintln!("report in {}", out.display());
    Ok(())
}
