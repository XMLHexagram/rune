//! Wave C C2e (TASK-4.39): the mechanism tests of what the sub-phase deletes. A deleted constant
//! must be named nowhere in `src/`, so this test reads the source; the behaviour that replaces it
//! is tested next to its code (`rhythm.rs`: `conformance_the_live_integrated_loudness_...`).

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

/// The long energy of the live tracker is the loudness integrated since the song began (the
/// blocks over the relative gate), no longer a 20 s average: `ENERGY_LONG_SECONDS` and the long
/// power average are gone from every source, and the gate of the integration is a constant.
#[test]
fn the_long_energy_is_the_integrated_loudness_since_the_song_began() {
    let mut paths = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut paths,
    );
    for path in paths {
        let text = fs::read_to_string(&path).unwrap();
        for gone in ["ENERGY_LONG_SECONDS", "power_long"] {
            assert!(
                !text.contains(gone),
                "{gone} is still in {}",
                path.display()
            );
        }
    }
    let rhythm =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/rhythm.rs")).unwrap();
    assert!(rhythm.contains("const INTEGRATED_GATE_LU: f64 = -10.0;"));
    assert!(rhythm.contains("self.loud.integrated"));
}

/// The frozen fits of C2e-S11 (`tests/data/wave_c2e_fits.json`): no group of the live drum-onset
/// constants is accepted, so every one of them keeps its value and stays `none`.
#[test]
fn the_frozen_drum_fits_accept_nothing() {
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/wave_c2e_fits.json"),
    )
    .unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    let holm = doc["holm"].as_array().unwrap();
    assert_eq!(holm.len(), 3);
    for g in holm {
        assert_eq!(g["accepted"], false, "{g}");
    }
}
