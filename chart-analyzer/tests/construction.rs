//! Every entry point builds each stage once (design §6.3): one decode for a file, none for PCM,
//! one front end with its fine and coarse STFT and one HPSS, and no second `Stft(CN, CHOP)` in
//! the compat extractor. Needs `--features count-construction`; the counters are per thread.
#![cfg(feature = "count-construction")]

use std::f32::consts::TAU;
use std::sync::atomic::AtomicBool;

use chart_analyzer::compat_v1::Extractor;
use chart_analyzer::construction::{Counts, counts, reset};
use chart_analyzer::decode::decode_source_with;
use chart_analyzer::front::{CHOP, CN, HOP, N};
use chart_analyzer::{analyze, analyze_bundle, analyze_source};
use std::io::Cursor;

const RATE: u32 = 22050;

fn tone(seconds: usize) -> Vec<f32> {
    (0..seconds * RATE as usize)
        .map(|i| 0.3 * (TAU * 440.0 * i as f32 / RATE as f32).sin())
        .collect()
}

fn wav(samples: &[f32]) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&((s * 30000.0) as i16).to_le_bytes());
    }
    b
}

/// One front end: the fine and the coarse STFT, one HPSS.
fn one_front(decodes: usize) -> Counts {
    Counts {
        decodes,
        stfts: vec![(N, HOP), (CN, CHOP)],
        hpss: 1,
        fronts: 1,
    }
}

#[test]
fn pcm_is_one_front_and_no_decode() {
    let x = tone(3);
    reset();
    analyze(&x);
    assert_eq!(counts(), one_front(0));
    reset();
    analyze_bundle(&x);
    assert_eq!(counts(), one_front(0));
}

#[test]
fn a_source_is_one_decode_and_one_front() {
    let bytes = wav(&tone(3));
    reset();
    analyze_source(
        Box::new(Cursor::new(bytes)),
        Some("wav"),
        "t",
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(counts(), one_front(1));
}

#[test]
fn a_decode_alone_builds_no_front() {
    let bytes = wav(&tone(1));
    reset();
    decode_source_with(
        Box::new(Cursor::new(bytes)),
        Some("wav"),
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(
        counts(),
        Counts {
            decodes: 1,
            ..Counts::default()
        }
    );
}

#[test]
fn the_compat_extractor_runs_no_second_coarse_stft() {
    reset();
    let mut e = Extractor::new();
    e.push(&tone(3));
    e.finish();
    assert_eq!(counts(), one_front(0));
}
