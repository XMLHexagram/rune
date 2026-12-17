//! Wave C C2h (`P5-PARAMS.md#wc-c2h`): `CLOCK_PULL` was scored on scripted sessions of the player's own
//! clock (`examples/clock_record.rs fit --json`), not on a recording of the engine, and it stays `none`.
//! The committed evidence is `tests/data/wave_c2h_fits.json`.

use serde_json::Value;

const FITS: &str = include_str!("data/wave_c2h_fits.json");

fn fits() -> Value {
    serde_json::from_str(FITS).unwrap()
}

/// The file says what it is: scripted sessions, 160 of them, the incumbent 0.1.
#[test]
fn the_clock_fit_says_it_is_scripted_and_scores_the_incumbent() {
    let f = fits();
    assert!(
        f["kind"]
            .as_str()
            .unwrap()
            .starts_with("scripted sessions, not a recording of the engine")
    );
    assert_eq!(f["incumbent"], 0.1);
    let strata = f["strata"].as_array().unwrap();
    assert_eq!(strata.len(), 4);
    let sessions: u64 = strata.iter().map(|s| s["sessions"].as_u64().unwrap()).sum();
    assert_eq!(sessions, 160);
    // 0.1 keeps the constraints at every scripted jitter.
    assert!(strata.iter().all(|s| s["incumbent"]["feasible"] == true));
}

/// Why no row moves: at every jitter above zero the best feasible pull is the least one scored but 0,
/// on every fold (the script has no clock drift, so the optimum runs to the edge of the grid), and a
/// pull of 1 (no smoothing) runs frames backwards from 10 ms of jitter. So `CLOCK_PULL` is neither a
/// fit (the optimum is at an edge) nor deleted (the smoothing is not noise-free).
#[test]
fn the_best_scripted_pull_is_at_the_edge_of_the_grid_so_clock_pull_stays_none() {
    let f = fits();
    for s in f["strata"].as_array().unwrap() {
        let jitter = s["jitter_ms"].as_f64().unwrap();
        let pulls = s["pulls"].as_array().unwrap();
        if jitter > 0.0 {
            assert_eq!(s["best_feasible"]["pull"], 0.02, "{jitter} ms");
            assert!(
                s["fold_choice"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|p| *p == 0.02),
                "{jitter} ms"
            );
            let last = pulls.last().unwrap();
            assert_eq!(last["pull"], 1.0);
            assert!(last["backwards"].as_f64().unwrap() > 0.0, "{jitter} ms");
            assert!(s["incumbent_rms_ms"].as_f64().unwrap() > s["oof_rms_ms"].as_f64().unwrap());
        } else {
            assert!(pulls.iter().all(|p| p["rms_ms"].as_f64().unwrap() < 0.01));
        }
    }
}
