//! Wave C C2f (`P5-PARAMS.md#wc-c2f`): the section and phrase rows were fitted on a constructed proxy
//! (the texture and repetition of the Slakh2100 `aux-dev` MIDI), the estimates are the committed
//! `tests/data/wave_c2f_fits.json`, and only `phrase_unit` left `none` (a plateau, its value kept).
//! The rows whose fit failed the gates keep their values.

use chart_analyzer::Params;
use serde_json::Value;

const FITS: &str = include_str!("data/wave_c2f_fits.json");
const GUARD: &str = include_str!("../examples/support/guard.rs");
const TRUTH_TOOL: &str = include_str!("../tools/wave-c/c2f_truth.py");

fn fits() -> Value {
    serde_json::from_str(FITS).unwrap()
}

/// None of the ten rows moved: the defaults are the incumbents of the pre-registration, and the
/// incumbents the JSON says it scored against are the defaults.
#[test]
fn the_section_and_phrase_defaults_are_the_incumbents_of_the_fit() {
    let p = Params::default();
    let f = fits();
    let inc = &f["incumbent"];
    let eq = |name: &str, got: f64| assert_eq!(inc[name].as_f64().unwrap(), got, "{name}");
    eq("loud_weight", p.loud_weight);
    eq("compare_seconds", p.compare_seconds);
    eq("section_threshold", p.section_threshold);
    eq("section_seconds", p.section_seconds);
    eq("same_section", p.same_section);
    eq("phrase_unit", p.phrase_unit);
    eq("phrase_kernel", p.phrase_kernel as f64);
    eq("phrase_radius", p.phrase_radius as f64);
    eq("phrase_threshold", p.phrase_threshold);
    eq("smooth", 2.0);
}

/// The fit's decisions: the one plateau, and why each of the others did not move (the rule of the
/// pre-registration, read from the committed numbers, not asserted).
#[test]
fn the_section_and_phrase_fit_moved_nothing_and_only_phrase_unit_is_a_plateau() {
    let f = fits();
    assert_eq!(
        f["kind"],
        "constructed proxy, Slakh texture (not a human structure annotation)"
    );
    assert_eq!(f["split"], "aux-dev");
    let by = |g: &str| {
        f["results"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["group"] == g)
            .unwrap()
            .clone()
    };
    let outcomes: Vec<(&str, String)> = ["G1", "G2", "G3", "G4", "G5"]
        .iter()
        .map(|g| (*g, by(g)["outcome"].as_str().unwrap().to_string()))
        .collect();
    assert_eq!(
        outcomes,
        [
            ("G1", "none".to_string()),
            ("G2", "none".to_string()),
            ("G3", "none".to_string()),
            ("G4", "plateau".to_string()),
            ("G5", "none".to_string()),
        ]
    );
    // The rule: a move needs the Holm rejection, an interior best cell, 4 folds, 5 % response.
    for g in ["G1", "G2", "G3", "G5"] {
        let r = by(g);
        let moved = r["holm_reject"] == true
            && r["best_is_incumbent"] == false
            && r["best_interior"] == true
            && r["folds_positive"].as_u64().unwrap() >= 4
            && r["response"].as_f64().unwrap() >= 0.05;
        assert!(!moved, "{g} would have moved");
    }
    // G1 and G3 gain out of fold, but at the edge of their grids: no move, the optimum is a limit of the
    // proxy's scale, not an interior estimate.
    for g in ["G1", "G3"] {
        let r = by(g);
        assert!(
            r["holm_reject"] == true && r["oof_gain"].as_f64().unwrap() > 0.0,
            "{g}"
        );
        assert!(r["best_interior"] == false, "{g}");
    }
    // G4: `phrase_unit` keeps 0.25 s; the incumbent is interior and no cell beats it by more than the margin.
    let g4 = by("G4");
    assert_eq!(Params::default().phrase_unit, 0.25);
    assert!(g4["incumbent_interior"] == true);
    assert!(g4["best_gain_ci95"][1].as_f64().unwrap() <= 0.01);
    // The smoothing was not deleted: the window of one scored lower than the window of two.
    let g5 = by("G5");
    let means = &g5["cell_means"];
    assert!(means["G5|smooth=1"].as_f64().unwrap() < means["G5|smooth=2"].as_f64().unwrap());
    // The cluster is the manifest's group, resampled whole: the groups are counted, and B and the seed are the rule's.
    for g in ["G1", "G2", "G3", "G4", "G5"] {
        let r = by(g);
        assert_eq!(r["boot"], 2000, "{g}");
        assert_eq!(r["seed"], 20_261_217, "{g}");
        let (groups, tracks) = (r["groups"].as_u64().unwrap(), r["tracks"].as_u64().unwrap());
        assert!(0 < groups && groups <= tracks, "{g}");
    }
}

/// The pinned hashes the JSON names are the guard's, and its truth constants are the tool's.
#[test]
fn the_fit_names_the_pinned_corpus_and_the_preregistered_truth() {
    let f = fits();
    for name in ["AUX_MANIFEST_SHA256", "AUX_SPLIT_SHA256"] {
        let hash = f[name].as_str().unwrap();
        assert_eq!(hash.len(), 64);
        assert!(GUARD.contains(hash), "{name} is not the guard's");
    }
    let pre = &f["truth_prereg"];
    for (name, key) in [
        ("MIN_RUN_BARS", "min_run_bars"),
        ("SAME_BARS", "same_bars"),
        ("SAME_JACCARD", "same_jaccard"),
        ("MIN_PHRASES", "min_phrases"),
        ("MIN_BARS", "min_bars"),
    ] {
        let line = TRUTH_TOOL
            .lines()
            .find(|l| l.starts_with(&format!("{name} = ")))
            .unwrap_or_else(|| panic!("{name} is not a constant of c2f_truth.py"));
        let v: f64 = line.split('=').nth(1).unwrap().trim().parse().unwrap();
        assert_eq!(pre[key].as_f64().unwrap(), v, "{name}");
    }
}
