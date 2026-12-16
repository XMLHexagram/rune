//! Wave C C1b (TASK-4.39): the mechanism tests of the constants the sub-phase deletes. A deleted
//! constant must be named nowhere in `src/`, so these tests live here and read the source; the
//! behaviour that replaces each is tested next to its code (`scene/signals.rs`).

use std::fs;
use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Every source of the crate, with its text.
fn crate_sources() -> Vec<(PathBuf, String)> {
    let mut paths = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut paths,
    );
    paths
        .into_iter()
        .map(|p| {
            let text = fs::read_to_string(&p).unwrap();
            (p, text)
        })
        .collect()
}

fn named(name: &str) -> Vec<PathBuf> {
    crate_sources()
        .into_iter()
        .filter(|(_, text)| text.contains(name))
        .map(|(path, _)| path)
        .collect()
}

fn signals() -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/scene/signals.rs")).unwrap()
}

/// `TEMPO_STEP` (2 bpm) and `TEMPO_EXACT` (0.5 bpm) are gone: a glide starts and ends at one share
/// of the tempo, `TEMPO_JND` (the behaviour: `the_tempo_glide_starts_and_ends_at_one_share_of_the_tempo`).
#[test]
fn the_fixed_tempo_steps_are_gone_and_one_share_of_the_tempo_stands_in_for_both() {
    for gone in ["TEMPO_STEP", "TEMPO_EXACT"] {
        assert!(
            named(gone).is_empty(),
            "{gone} is still named: {:?}",
            named(gone)
        );
    }
    assert!(signals().contains("pub const TEMPO_JND: f64 = 0.04;"));
}

/// `CLOCK_ARRIVED` (a distance at which the clock was put on its beat) is gone: the ease ends on
/// the beat by itself (the behaviour: `the_clock_eases_to_the_beat_and_stops_there_without_an_arrival_distance`).
#[test]
fn the_clock_arrival_distance_is_gone_and_the_ease_ends_on_the_beat() {
    assert!(
        named("CLOCK_ARRIVED").is_empty(),
        "{:?}",
        named("CLOCK_ARRIVED")
    );
    assert!(signals().contains("fn hermite_ease("));
}

/// `LEVEL_BINS` (16 bins of the heard energy) is gone: the history has 1024 levels in a Fenwick tree
/// (the behaviour: `the_level_history_is_a_time_weighted_empirical_distribution`).
#[test]
fn the_sixteen_level_bins_are_gone_and_the_history_is_a_fenwick_distribution() {
    assert!(named("LEVEL_BINS").is_empty(), "{:?}", named("LEVEL_BINS"));
    assert!(signals().contains("struct LevelHistory"));
}
