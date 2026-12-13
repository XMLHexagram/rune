//! `compat_v1` against the oracle recorded from `origin/master` `2527a29d3` (see
//! `tests/data/compat_v1/README.md`): the legacy `Front` curves, the full-length onset strength,
//! the padded coarse spectrum and the rounded tempo, bpm, pulse and feel, for four kinds of clip
//! and for awkward push sizes. Nothing here reads model weights.

#[path = "support/compat_v1_fixtures.rs"]
mod fixtures;

use chart_analyzer::compat_v1::{Extractor, SemanticToneExtract};
use chart_analyzer::front::{CHOP, CN, Stft, hz_bin};
use chart_analyzer::{Params, analyze, tempo};
use serde_json::Value;

/// The oracle numbers are exact for the machine they were recorded on (aarch64); `f64` values
/// must match to this, whatever the machine.
const TOL: f64 = 1e-12;

struct Golden {
    json: Value,
    bin: Vec<f64>,
}

fn golden() -> Golden {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/compat_v1");
    let json =
        serde_json::from_str(&std::fs::read_to_string(format!("{dir}/golden.json")).unwrap())
            .unwrap();
    let bytes = std::fs::read(format!("{dir}/golden.bin")).unwrap();
    let bin = bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| f64::from_le_bytes(*b))
        .collect();
    Golden { json, bin }
}

impl Golden {
    fn clip(&self, name: &str) -> &Value {
        self.json["clips"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .unwrap_or_else(|| panic!("no clip {name} in the oracle"))
    }

    fn field(&self, clip: &Value, name: &str) -> &[f64] {
        let at = &clip["fields"][name];
        let (start, len) = (
            at[0].as_u64().unwrap() as usize,
            at[1].as_u64().unwrap() as usize,
        );
        &self.bin[start..start + len]
    }
}

fn extract(pcm: &[f32], chunks: Option<&[usize]>) -> SemanticToneExtract {
    let mut e = Extractor::new();
    match chunks {
        None => e.push(pcm),
        Some(sizes) => {
            let (mut at, mut k) = (0, 0);
            while at < pcm.len() {
                let end = (at + sizes[k % sizes.len()]).min(pcm.len());
                e.push(&pcm[at..end]);
                at = end;
                k += 1;
            }
        }
    }
    e.finish()
}

fn close(what: &str, got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{what}: length");
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert!(
            (g - w).abs() <= TOL,
            "{what}[{i}]: got {g:e}, oracle {w:e}, difference {:e}",
            (g - w).abs()
        );
    }
}

fn flat<const K: usize>(rows: &[[f64; K]]) -> Vec<f64> {
    rows.iter().flatten().copied().collect()
}

fn check(name: &str, x: &SemanticToneExtract, g: &Golden) {
    let c = g.clip(name);
    let f = &x.front;
    assert_eq!(
        f.samples as u64,
        c["front_samples"].as_u64().unwrap(),
        "{name}: samples"
    );
    assert_eq!(
        f.flux.len() as u64,
        c["nf"].as_u64().unwrap(),
        "{name}: fine frames"
    );
    assert_eq!(
        f.loud.len() as u64,
        c["nc"].as_u64().unwrap(),
        "{name}: coarse frames"
    );
    for (field, got) in [
        ("raw_low", &f.raw_low),
        ("raw_mid", &f.raw_mid),
        ("raw_high", &f.raw_high),
        ("raw_harmonic", &f.raw_harmonic),
        ("band_low", &f.band_low),
        ("band_mid", &f.band_mid),
        ("band_high", &f.band_high),
        ("flux", &f.flux),
        ("loud", &f.loud),
        ("cent", &f.cent),
        ("energy_p", &f.energy_p),
        ("energy_h", &f.energy_h),
        ("share_low", &f.share_low),
        ("share_mid", &f.share_mid),
        ("share_high", &f.share_high),
        ("onset_strength", &x.onset_strength),
    ] {
        close(&format!("{name}.{field}"), got, g.field(c, field));
    }
    close(
        &format!("{name}.chroma"),
        &flat(&f.chroma),
        g.field(c, "chroma"),
    );
    close(
        &format!("{name}.timbre"),
        &flat(&f.timbre),
        g.field(c, "timbre"),
    );

    close(
        &format!("{name}.tempo"),
        &[x.bpm, x.bpm_confidence, x.feel_hz],
        &[
            c["bpm"].as_f64().unwrap(),
            c["bpm_confidence"].as_f64().unwrap(),
            c["feel_hz"].as_f64().unwrap(),
        ],
    );

    // The padded coarse spectrum, `Stft::finish` row included.
    assert_eq!(
        x.coarse_mag.len() as u64,
        c["coarse_rows"].as_u64().unwrap(),
        "{name}: coarse rows"
    );
    assert!(
        x.coarse_mag
            .iter()
            .all(|r| r.len() as u64 == c["coarse_cols"].as_u64().unwrap())
    );
    let sums = fixtures::row_sumsq(&x.coarse_mag);
    let want = g.field(c, "coarse_row_sumsq");
    for (i, (s, w)) in sums.iter().zip(want).enumerate() {
        assert!(
            (s - w).abs() <= 1e-9 * w.abs().max(1.0),
            "{name}: coarse row {i} energy {s} vs {w}"
        );
    }
    let hash = format!("{:016x}", fixtures::fnv_rows(&x.coarse_mag));
    if cfg!(all(target_arch = "aarch64", not(debug_assertions))) {
        // The machine and profile of the oracle (a release build): every `f32` of the spectrum is
        // the same bit for bit. A debug build of one clip differs in the last bit of some `f32`s
        // (its rows still hold to the energy check above), so the bits are pinned in release.
        assert_eq!(
            hash,
            c["coarse_fnv"].as_str().unwrap(),
            "{name}: coarse spectrum bits"
        );
    }
}

#[test]
fn every_clip_matches_the_oracle() {
    let g = golden();
    for clip in fixtures::clips() {
        check(clip.name, &extract(&clip.pcm, None), &g);
    }
}

#[test]
fn awkward_push_sizes_match_the_oracle() {
    let g = golden();
    for clip in fixtures::clips() {
        check(clip.name, &extract(&clip.pcm, Some(&fixtures::CHUNKS)), &g);
    }
    // Chunks of one sample and of one sample more than a hop.
    let a = fixtures::clips().remove(0);
    for sizes in [[1usize, 1, 1, 7], [221, 221, 221, 221]] {
        let pcm = &a.pcm[..60_000];
        let whole = extract(pcm, None);
        let chunked = extract(pcm, Some(&sizes));
        assert_eq!(whole.coarse_mag, chunked.coarse_mag);
        close(
            "onset strength",
            &chunked.onset_strength,
            &whole.onset_strength,
        );
    }
}

#[test]
fn the_tempo_window_decides_the_early_return() {
    let g = golden();
    let window = tempo::tempo_window(&Params::default());
    assert_eq!(window as u64, g.json["tempo_window"].as_u64().unwrap());
    let clips = fixtures::clips();
    let short = clips.iter().find(|c| c.name == "c_800_frames").unwrap();
    let edge = clips.iter().find(|c| c.name == "c_801_frames").unwrap();
    let (s, e) = (extract(&short.pcm, None), extract(&edge.pcm, None));
    assert_eq!(s.front.flux.len(), window - 1);
    assert_eq!(e.front.flux.len(), window);
    // One frame short: no tempo, no pulse, no feel (`nf < tempo_window()`, 8 s: not the 6 s of
    // `back::MIN_SECONDS`). At the window: a tempo.
    assert_eq!((s.bpm, s.bpm_confidence, s.feel_hz), (0.0, 0.0, 0.0));
    assert!(e.bpm > 100.0 && e.bpm_confidence > 0.0 && e.feel_hz > 0.0);
}

#[test]
fn the_slow_grid_does_not_reach_compat_v1() {
    // The soft piano at 60 bpm: the modern analysis (C3, drum weight 0) reads 60, the frozen one
    // the double, as `2527a29d3` did. If the modern tempo changes, this half may change with it;
    // the oracle half may not.
    let g = golden();
    let clip = fixtures::clips().remove(1);
    let x = extract(&clip.pcm, None);
    let c = g.clip(clip.name);
    assert_eq!(x.bpm, c["bpm"].as_f64().unwrap());
    assert!(x.bpm > 115.0, "compat bpm {}", x.bpm);
    let modern = analyze(&clip.pcm);
    assert!(
        (modern.tempo.bpm - 60.3).abs() < 2.0,
        "modern bpm {} should be the slow grid's",
        modern.tempo.bpm
    );
}

#[test]
fn the_pinned_public_api_taps_the_coarse_spectrum() {
    // `Stft`, `CN`, `CHOP` and `hz_bin` are public API the Semantic Tone feature bank uses.
    let clip = fixtures::clips().remove(0);
    let pcm = &clip.pcm[..50_000];
    let mut rows: Vec<Vec<f32>> = vec![];
    let mut stft = Stft::new(CN, CHOP);
    stft.push(pcm, &mut |r| rows.push(r.to_vec()));
    stft.finish(&mut |r| rows.push(r.to_vec()));
    assert_eq!(rows, extract(pcm, None).coarse_mag);
    assert_eq!(rows[0].len(), CN / 2 + 1);
    assert_eq!(
        (hz_bin(160.0, CN), hz_bin(4000.0, CN), hz_bin(5000.0, CN)),
        (30, 743, 929)
    );
}
