//! Keeps `PARAMS.md` in step with the code. Every `const` of the analysis-to-signal path and every
//! number of `runtime.toml` has exactly one row there, no row names something that is gone, and
//! for each row:
//!
//! - the `file:line` is the line that declares it;
//! - the value cell is the code's own: the right-hand side of the declaration for a constant (or
//!   `(long)` when it is over 80 characters), the text after `=` for a `runtime.toml` key;
//! - the class is one of A, B, C, D, E or none (E may be followed by a note in brackets).
//!
//! The sources are scanned line by line, which is enough for the plain declarations they have. A
//! row is a table line whose first cell is a name in backticks; a constant is named by its name
//! (with the file in front, `file.rs::NAME`, where two files have one). Other tables (the
//! constraints) are not checked; the inline literals are read for their class only (see
//! [`inline_rows`]).
//!
//! Two rules keep the classes honest: the `none` rows may only be those frozen in
//! [`FROZEN_NONE`] (nothing new is added with no source, and no value changes under a `none`
//! row), and a row of class D names the protocol file that holds its sweep, which must exist.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

// The checks of the Phase 5 migration table are shared with `chart-analyzer/tests/ledger.rs`.
#[path = "../../chart-analyzer/tests/p5_ledger/mod.rs"]
mod p5_ledger;
use p5_ledger::{
    Dest, Disk, Env, Migration, WaveA, WaveC, WaveCKind, WaveKind, audit_holds,
    check_wave_c_new_rows_staged, cited_lines, class, covers_every_frozen_id_once, delete, dest_of,
    destinations_hold, effective_migrations, effective_migrations_wave_c, evidence_and_labels_hold,
    inline_cell_holds, is_class_for, is_inline, keep_none, literals, mirrors_hold,
    none_ratchet_holds, table_rows, wave_a_none_values, wave_a_table_holds, wave_c_table_holds,
};

/// The files (under `src/`) whose constants the ledger covers. `scene/moments.rs` does not
/// exist; the moments are in `moments.rs`. `rhythm.rs` is the live tracker: out of scope for the
/// analysis but ledgered.
const SOURCES: [&str; 12] = [
    "chart.rs",
    "scene/signals.rs",
    "scene/inputs.rs",
    "moments.rs",
    "switching.rs",
    "bind/sources.rs",
    "scene/audio.rs",
    "course.rs",
    "scene/director.rs",
    "bind/runtime.rs",
    "bind/eval.rs",
    "rhythm.rs",
];

/// The longest value a row spells out.
const LONG: usize = 80;

/// The `none` rows of `PARAMS.md` at `a86fe6351` (the end of phase 3b), by name and value as the
/// row shows it. A candidate set of `none` rows may only be a subset of this: a new row of class
/// `none` is refused (give it a class or a source), and so is a `none` row whose value changed
/// (re-source it, then take it off this list). A row that has been given a class, or removed,
/// leaves the list shorter, never longer.
const FROZEN_NONE: &[(&str, &str)] = &[
    (r#"SEEK_THRESHOLD"#, r#"0.3"#),
    (r#"CLOCK_PULL"#, r#"0.1"#),
    (r#"SILENT_LOUDNESS"#, r#"0.05"#),
    (r#"SILENT_SPAN"#, r#"1.0"#),
    (r#"LEVEL_RANK"#, r#"0.5"#),
    (r#"MOTION_OCTAVE_MAX"#, r#"3"#),
    (r#"CHART_HIT_MIN"#, r#"0.3"#),
    (r#"LIVE_HIT_MIN"#, r#"0.5"#),
    (r#"HIT_MAX_FRAME"#, r#"2.0"#),
    (r#"TEMPO_STEP"#, r#"2.0"#),
    (r#"TEMPO_EXACT"#, r#"0.5"#),
    (r#"TEMPO_FEEL_SLOW"#, r#"70.0"#),
    (r#"TEMPO_FEEL_FAST"#, r#"110.0"#),
    (r#"CLOCK_ARRIVED"#, r#"0.002"#),
    (r#"METER_MIN"#, r#"2.0"#),
    (r#"METER_MAX"#, r#"7.0"#),
    (r#"LOCK_BEATS"#, r#"2.5"#),
    (r#"LOCK_SMOOTH"#, r#"0.3"#),
    (r#"LEVEL_BINS"#, r#"16"#),
    (r#"LEVEL_MEMORY"#, r#"180.0"#),
    (r#"INTENSITY_ENERGY_FLOOR"#, r#"0.6"#),
    (r#"INTENSITY_ENERGY_SPAN"#, r#"1.0"#),
    (r#"CUE_LIFT"#, r#"0.1"#),
    (r#"CUE_LOCKED"#, r#"0.5"#),
    (r#"NOTE_RISE"#, r#"0.35"#),
    (r#"NOTE_SLOW"#, r#"0.6"#),
    (r#"NOTE_GAP"#, r#"0.1"#),
    (r#"NOTE_MIN_STRENGTH"#, r#"0.4"#),
    (r#"CHART_NOTE_MIN"#, r#"0.3"#),
    (r#"BAND_ATTACK"#, r#"0.03"#),
    (r#"BAND_RELEASE"#, r#"0.2"#),
    (r#"IMPACT_LEVEL"#, r#"0.95"#),
    (r#"IMPACT_DRIVE"#, r#"0.55"#),
    (r#"IMPACT_GAP"#, r#"6.0"#),
    (r#"PULSE_CONFIDENCE"#, r#"0.3"#),
    (r#"MAX_WALL_DT"#, r#"1.0"#),
    (r#"MAX_JUMP"#, r#"8.0"#),
    (r#"FOLLOWED"#, r#"0.5"#),
    (r#"AUDIBLE_FULL"#, r#"0.25"#),
    (r#"SPECTRUM_WIDTH"#, r#"256"#),
    (r#"SPECTRUM_ROWS"#, r#"128"#),
    (r#"WAVEFORM_WIDTH"#, r#"1024"#),
    (r#"FFT_SIZE"#, r#"2048"#),
    (
        r#"scene/audio.rs::BANDS"#,
        r#"[(20.0, 250.0), (250.0, 4_000.0), (4_000.0, 16_000.0)]"#,
    ),
    (r#"LEVEL_ATTACK"#, r#"0.03"#),
    (r#"LEVEL_RELEASE"#, r#"0.15"#),
    (r#"LEVEL_AVERAGE"#, r#"5.0"#),
    (r#"FEEL_WINDOW"#, r#"8.0"#),
    (r#"FEEL_EVERY"#, r#"0.5"#),
    (r#"FEEL_RATE"#, r#"100.0"#),
    (r#"FEEL_FFT"#, r#"1024"#),
    (r#"MAX_OPTIONS"#, r#"64"#),
    (r#"moments.strong.strength"#, r#"0.8"#),
    (r#"moments.medium@cues.strength"#, r#"0.5"#),
    (r#"moments.medium@impacts.strength"#, r#"0.0"#),
    (r#"director.cadence.below"#, r#"0.35"#),
    (r#"director.cadence.above"#, r#"0.71"#),
    (r#"director.burst.lift"#, r#"0.1"#),
    (r#"look.change.strength"#, r#"0.5"#),
    (r#"look.change.strength_unlabelled"#, r#"0.0"#),
    (r#"HOPS_PER_SECOND"#, r#"100.0"#),
    (r#"WINDOW_SECONDS"#, r#"0.02"#),
    (r#"FLUX_LAG"#, r#"2"#),
    (
        r#"rhythm.rs::BANDS"#,
        r#"[(30.0, 160.0), (160.0, 4_000.0), (5_000.0, 16_000.0)]"#,
    ),
    (r#"COMPRESSION"#, r#"1_000.0"#),
    (r#"FLUX_FLOOR"#, r#"0.02"#),
    (r#"FLUX_AVERAGE_SECONDS"#, r#"3.0"#),
    (r#"HISTORY_SECONDS"#, r#"10.0"#),
    (r#"TEMPO_WINDOW_SECONDS"#, r#"8.0"#),
    (r#"TEMPO_MIN_SECONDS"#, r#"2.5"#),
    (r#"TEMPO_EVERY"#, r#"25"#),
    (r#"MIN_BPM"#, r#"50.0"#),
    (r#"MAX_BPM"#, r#"220.0"#),
    (r#"PRIOR_BPM"#, r#"150.0"#),
    (r#"PRIOR_OCTAVES"#, r#"1.0"#),
    (
        r#"MULTIPLES"#,
        r#"[(0.5, 0.5), (1.0, 1.0), (2.0, 1.0), (3.0, 1.0), (4.0, 1.0)]"#,
    ),
    (r#"SAME_TEMPO"#, r#"0.04"#),
    (r#"KEEP_SHARE"#, r#"0.8"#),
    (r#"RIVAL_ESTIMATES"#, r#"4"#),
    (r#"TEMPO_FOLLOW"#, r#"0.3"#),
    (r#"COMB_BEATS"#, r#"8"#),
    (r#"COMB_DECAY"#, r#"0.85"#),
    (r#"LOCK_GAIN"#, r#"0.6"#),
    (r#"RATE_GAIN"#, r#"0.05"#),
    (r#"MAX_RATE_CHANGE"#, r#"0.3"#),
    (r#"MAX_RATE_DRIFT"#, r#"0.05"#),
    (r#"DRIFT_LEAK_SECONDS"#, r#"8.0"#),
    (r#"PHASE_REACH"#, r#"0.2"#),
    (r#"RIVAL_PHASE"#, r#"1.3"#),
    (r#"RIVAL_PHASE_SECONDS"#, r#"1.5"#),
    (r#"CONFIDENCE_SECONDS"#, r#"0.7"#),
    (r#"UNSURE"#, r#"0.15"#),
    (r#"UNLOCK_SECONDS"#, r#"2.0"#),
    (r#"ONSET_DECAY_SECONDS"#, r#"0.06"#),
    (r#"PEAK_DECAY_SECONDS"#, r#"5.0"#),
    (r#"MIN_PEAK"#, r#"3.0"#),
    (r#"ENERGY_SHORT_SECONDS"#, r#"1.0"#),
    (r#"ENERGY_LONG_SECONDS"#, r#"20.0"#),
    (r#"SILENT_POWER"#, r#"1e-7"#),
];

/// The inline literals of class `none` at `a86fe6351` (names only; the values are below).
const FROZEN_NONE_INLINE: &[&str] = &[
    "onset event strength",
    "section accent strength",
    "feel to tempo, 3 Hz and 7 Hz",
];

/// The value cells of those three rows at `a86fe6351`, in the order of [`FROZEN_NONE_INLINE`]. The
/// migration table is held to them, so a row cannot be dropped or reworded with nothing to check.
const FROZEN_NONE_INLINE_VALUES: &[&str] = &[
    "clamp(0.05, 1.0)",
    "clamp(0.5, 1.0)",
    "(feel - 3) / 4, clamped to 0..1",
];

fn read(path: &str) -> String {
    let full = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    fs::read_to_string(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()))
}

/// Where each stable ID of the frozen `none` rows goes (Phase 5, design section 3.6): the 99 named
/// rows and the 3 inline ones (the inline rows have their frozen value and function). At Phase 5a every ID stays
/// `none` for now (`pending`). The frozen lists above are history and are never edited.
/// `chart-analyzer/tests/p5_ledger/mod.rs` has the checks.
const P5_MIGRATION: [Migration; 102] = [
    keep_none(
        "SEEK_THRESHOLD",
        "no truth: clock control",
        "0.3",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "CLOCK_PULL",
        "no truth: clock control",
        "0.1",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "SILENT_LOUDNESS",
        "no truth: silence",
        "0.05",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "SILENT_SPAN",
        "no truth: silence",
        "1.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    class(
        "LEVEL_RANK",
        "E (pending hand test)",
        "0.5",
        "anchor:P5-PARAMS.md#e-trace",
    ),
    class(
        "MOTION_OCTAVE_MAX",
        "C (guard: motion_octave_guard_bounds)",
        "3",
        "anchor:P5-PARAMS.md#guards",
    ),
    keep_none(
        "CHART_HIT_MIN",
        "no truth: lead stream",
        "0.3",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "LIVE_HIT_MIN",
        "no truth: live onsets",
        "0.5",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "HIT_MAX_FRAME",
        "no truth: clock control",
        "2.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "TEMPO_STEP",
        "no truth: clock control",
        "2.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "TEMPO_EXACT",
        "no truth: clock control",
        "0.5",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "TEMPO_FEEL_SLOW",
        "diagnosed, not tuned: feel to tempo (O9)",
        "70.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "TEMPO_FEEL_FAST",
        "diagnosed, not tuned: feel to tempo (O9)",
        "110.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "CLOCK_ARRIVED",
        "no truth: clock control",
        "0.002",
        "anchor:P5-PARAMS.md#residual",
    ),
    class(
        "METER_MIN",
        "C (mirror: chart_analyzer::MIN_LAG_BEATS)",
        "2.0",
        "test:the_meter_range_and_the_cue_lock_mirror_their_sources",
    ),
    class(
        "METER_MAX",
        "C (mirror: chart_analyzer::MAX_LAG_BEATS)",
        "7.0",
        "test:the_meter_range_and_the_cue_lock_mirror_their_sources",
    ),
    keep_none(
        "LOCK_BEATS",
        "no truth: lock",
        "2.5",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "LOCK_SMOOTH",
        "no truth: lock",
        "0.3",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "LEVEL_BINS",
        "no truth: lift/energy",
        "16",
        "anchor:P5-PARAMS.md#residual",
    ),
    class(
        "LEVEL_MEMORY",
        "E (pending hand test)",
        "180.0",
        "anchor:P5-PARAMS.md#e-trace",
    ),
    class(
        "INTENSITY_ENERGY_FLOOR",
        "E (pending hand test)",
        "0.6",
        "anchor:P5-PARAMS.md#e-trace",
    ),
    class(
        "INTENSITY_ENERGY_SPAN",
        "E (pending hand test)",
        "1.0",
        "anchor:P5-PARAMS.md#e-trace",
    ),
    keep_none(
        "CUE_LIFT",
        "no truth: lift/energy",
        "0.1",
        "anchor:P5-PARAMS.md#residual",
    ),
    class(
        "CUE_LOCKED",
        "C (mirror: crate::switching::FOLLOWED)",
        "0.5",
        "test:the_meter_range_and_the_cue_lock_mirror_their_sources",
    ),
    keep_none(
        "NOTE_RISE",
        "swept, unstable: (v) five L4 fields above the 3-field cap, kept by the Lead's decision; note: optimum 0.18 at the x0.5 screening edge, not bracketed, solo piano truth only",
        "0.35",
        "anchor:P5-PARAMS.md#l4",
    ),
    keep_none(
        "NOTE_SLOW",
        "swept, unstable: (v) five L4 fields above the 3-field cap, kept by the Lead's decision; note: optimum 0.3 at the x0.5 screening edge, not bracketed, solo piano truth only",
        "0.6",
        "anchor:P5-PARAMS.md#l4",
    ),
    keep_none("NOTE_GAP", "underpowered", "0.1", "anchor:P5-PARAMS.md#v3"),
    class(
        "NOTE_MIN_STRENGTH",
        "E (pending hand test)",
        "0.4",
        "anchor:P5-PARAMS.md#e-trace",
    ),
    keep_none(
        "CHART_NOTE_MIN",
        "swept, unstable: (i) to (iii) pass in 5/5 folds (+0.0190), (iv) and (v) not run, kept by the Lead's decision; note: optimum 0.15 at the x0.5 screening edge, not bracketed, solo piano truth only",
        "0.3",
        "anchor:P5-PARAMS.md#v3",
    ),
    class(
        "BAND_ATTACK",
        "E (pending hand test)",
        "0.03",
        "anchor:P5-PARAMS.md#e-trace",
    ),
    class(
        "BAND_RELEASE",
        "E (pending hand test)",
        "0.2",
        "anchor:P5-PARAMS.md#e-trace",
    ),
    keep_none(
        "IMPACT_LEVEL",
        "no truth: lift/energy",
        "0.95",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "IMPACT_DRIVE",
        "no truth: lift/energy",
        "0.55",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "IMPACT_GAP",
        "no truth: lift/energy",
        "6.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    delete("PULSE_CONFIDENCE", "0.3", "anchor:P5-PARAMS.md#o6"),
    keep_none(
        "MAX_WALL_DT",
        "no truth: clock control",
        "1.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "MAX_JUMP",
        "no truth: clock control",
        "8.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    class(
        "FOLLOWED",
        "C (derivation: the symmetric crossing of the low-passed 0/1 lock)",
        "0.5",
        "test:followed_is_the_symmetric_crossing_of_the_low_passed_lock",
    ),
    keep_none(
        "AUDIBLE_FULL",
        "no truth: silence",
        "0.25",
        "anchor:P5-PARAMS.md#residual",
    ),
    class(
        "SPECTRUM_WIDTH",
        "C (contract: scene API)",
        "256",
        "doc:docs/scenes.md:305",
    ),
    class(
        "SPECTRUM_ROWS",
        "C (contract: scene API)",
        "128",
        "doc:docs/scenes.md:305",
    ),
    class(
        "WAVEFORM_WIDTH",
        "C (contract: scene API)",
        "1024",
        "doc:docs/scenes.md:306",
    ),
    keep_none(
        "FFT_SIZE",
        "no truth: live onsets",
        "2048",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "scene/audio.rs::BANDS",
        "no truth: live onsets",
        "[(20.0, 250.0), (250.0, 4_000.0), (4_000.0, 16_000.0)]",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "LEVEL_ATTACK",
        "swept, unstable: (v) five L4 fields above the 3-field cap, kept by the Lead's decision; note: optimum 0.015 at the x0.5 screening edge, not bracketed, solo piano truth only",
        "0.03",
        "anchor:P5-PARAMS.md#l4",
    ),
    keep_none(
        "LEVEL_RELEASE",
        "swept, unstable: (v) five L4 fields above the 3-field cap, kept by the Lead's decision; note: optimum 0.075 at the x0.5 screening edge, not bracketed, solo piano truth only",
        "0.15",
        "anchor:P5-PARAMS.md#l4",
    ),
    keep_none(
        "LEVEL_AVERAGE",
        "swept, unstable: (v) five L4 fields above the 3-field cap, kept by the Lead's decision; note: optimum 2.5 at the x0.5 screening edge, not bracketed, solo piano truth only",
        "5.0",
        "anchor:P5-PARAMS.md#l4",
    ),
    keep_none(
        "FEEL_WINDOW",
        "no truth: live feel",
        "8.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "FEEL_EVERY",
        "no truth: live feel",
        "0.5",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "FEEL_RATE",
        "no truth: live feel",
        "100.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    class(
        "FEEL_FFT",
        "C (derivation: next_pow2 of FEEL_WINDOW x FEEL_RATE)",
        "1024",
        "test:feel_fft_is_the_smallest_power_of_two_that_holds_the_window",
    ),
    class(
        "MAX_OPTIONS",
        "C (guard: max_options_guard_bounds)",
        "64",
        "anchor:P5-PARAMS.md#guards",
    ),
    class(
        "moments.strong.strength",
        "C (routing: the cue set {1.0, 0.5, 0.3, 0.2} to {1.0}; interval (0.5, 1.0])",
        "0.8",
        "test:the_cue_thresholds_route_the_discrete_cue_set",
    ),
    class(
        "moments.medium@cues.strength",
        "C (routing: the cue set {1.0, 0.5, 0.3, 0.2} to {1.0, 0.5}; interval (0.3, 0.5])",
        "0.5",
        "test:the_cue_thresholds_route_the_discrete_cue_set",
    ),
    class(
        "moments.medium@impacts.strength",
        "C (derivation: the lower bound of a non-negative strength)",
        "0.0",
        "test:the_cue_thresholds_route_the_discrete_cue_set",
    ),
    class(
        "director.cadence.below",
        "E (pending hand test)",
        "0.35",
        "anchor:P5-PARAMS.md#e-trace",
    ),
    class(
        "director.cadence.above",
        "E (pending hand test)",
        "0.71",
        "anchor:P5-PARAMS.md#e-trace",
    ),
    keep_none(
        "director.burst.lift",
        "no truth: lift/energy",
        "0.1",
        "anchor:P5-PARAMS.md#residual",
    ),
    class(
        "look.change.strength",
        "C (routing: the cue set {1.0, 0.5, 0.3, 0.2} to {1.0, 0.5}; interval (0.3, 0.5])",
        "0.5",
        "test:the_cue_thresholds_route_the_discrete_cue_set",
    ),
    class(
        "look.change.strength_unlabelled",
        "C (routing: the cue set {1.0, 0.5, 0.3, 0.2} to all; interval [0.0, 0.2])",
        "0.0",
        "test:the_cue_thresholds_route_the_discrete_cue_set",
    ),
    keep_none(
        "HOPS_PER_SECOND",
        "no truth: live onsets",
        "100.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "WINDOW_SECONDS",
        "no truth: live onsets",
        "0.02",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "FLUX_LAG",
        "no truth: live onsets",
        "2",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "rhythm.rs::BANDS",
        "no truth: live onsets",
        "[(30.0, 160.0), (160.0, 4_000.0), (5_000.0, 16_000.0)]",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "COMPRESSION",
        "no truth: live onsets",
        "1_000.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "FLUX_FLOOR",
        "no truth: live onsets",
        "0.02",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "FLUX_AVERAGE_SECONDS",
        "no truth: live onsets",
        "3.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    delete("HISTORY_SECONDS", "10.0", "anchor:P5-PARAMS.md#o6"),
    delete("TEMPO_WINDOW_SECONDS", "8.0", "anchor:P5-PARAMS.md#o6"),
    delete("TEMPO_MIN_SECONDS", "2.5", "anchor:P5-PARAMS.md#o6"),
    delete("TEMPO_EVERY", "25", "anchor:P5-PARAMS.md#o6"),
    delete("MIN_BPM", "50.0", "anchor:P5-PARAMS.md#o6"),
    delete("MAX_BPM", "220.0", "anchor:P5-PARAMS.md#o6"),
    delete("PRIOR_BPM", "150.0", "anchor:P5-PARAMS.md#o6"),
    delete("PRIOR_OCTAVES", "1.0", "anchor:P5-PARAMS.md#o6"),
    delete(
        "MULTIPLES",
        "[(0.5, 0.5), (1.0, 1.0), (2.0, 1.0), (3.0, 1.0), (4.0, 1.0)]",
        "anchor:P5-PARAMS.md#o6",
    ),
    delete("SAME_TEMPO", "0.04", "anchor:P5-PARAMS.md#o6"),
    delete("KEEP_SHARE", "0.8", "anchor:P5-PARAMS.md#o6"),
    delete("RIVAL_ESTIMATES", "4", "anchor:P5-PARAMS.md#o6"),
    delete("TEMPO_FOLLOW", "0.3", "anchor:P5-PARAMS.md#o6"),
    delete("COMB_BEATS", "8", "anchor:P5-PARAMS.md#o6"),
    delete("COMB_DECAY", "0.85", "anchor:P5-PARAMS.md#o6"),
    delete("LOCK_GAIN", "0.6", "anchor:P5-PARAMS.md#o6"),
    delete("RATE_GAIN", "0.05", "anchor:P5-PARAMS.md#o6"),
    delete("MAX_RATE_CHANGE", "0.3", "anchor:P5-PARAMS.md#o6"),
    delete("MAX_RATE_DRIFT", "0.05", "anchor:P5-PARAMS.md#o6"),
    delete("DRIFT_LEAK_SECONDS", "8.0", "anchor:P5-PARAMS.md#o6"),
    delete("PHASE_REACH", "0.2", "anchor:P5-PARAMS.md#o6"),
    delete("RIVAL_PHASE", "1.3", "anchor:P5-PARAMS.md#o6"),
    delete("RIVAL_PHASE_SECONDS", "1.5", "anchor:P5-PARAMS.md#o6"),
    delete("CONFIDENCE_SECONDS", "0.7", "anchor:P5-PARAMS.md#o6"),
    delete("UNSURE", "0.15", "anchor:P5-PARAMS.md#o6"),
    delete("UNLOCK_SECONDS", "2.0", "anchor:P5-PARAMS.md#o6"),
    keep_none(
        "ONSET_DECAY_SECONDS",
        "no truth: live onsets",
        "0.06",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "PEAK_DECAY_SECONDS",
        "no truth: live onsets",
        "5.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "MIN_PEAK",
        "no truth: live onsets",
        "3.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "ENERGY_SHORT_SECONDS",
        "no truth: lift/energy",
        "1.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "ENERGY_LONG_SECONDS",
        "no truth: lift/energy",
        "20.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "SILENT_POWER",
        "no truth: silence",
        "1e-7",
        "anchor:P5-PARAMS.md#residual",
    ),
    // The inline rows: their frozen value, and the function their literal is written in.
    keep_none(
        "onset event strength",
        "no truth: drum onsets",
        "clamp(0.05, 1.0)",
        "anchor:P5-PARAMS.md#residual",
    )
    .at("chart.rs:`events_in`"),
    class(
        "section accent strength",
        "E (pending hand test)",
        "clamp(0.5, 1.0)",
        "anchor:P5-PARAMS.md#e-trace",
    )
    .at("chart.rs:`events_in`"),
    keep_none(
        "feel to tempo, 3 Hz and 7 Hz",
        "diagnosed, not tuned: feel to tempo (O9)",
        "(feel - 3) / 4, clamped to 0..1",
        "anchor:P5-PARAMS.md#residual",
    )
    .at("scene/signals.rs:`tempo_from_feel`"),
];

#[test]
fn the_frozen_inline_values_go_with_the_frozen_inline_names() {
    assert_eq!(FROZEN_NONE_INLINE.len(), FROZEN_NONE_INLINE_VALUES.len());
    assert!(FROZEN_NONE_INLINE_VALUES.iter().all(|v| !v.is_empty()));
    // Each is the value cell of its row today (none moves at 5a).
    let md = read("PARAMS.md");
    for (name, value) in FROZEN_NONE_INLINE.iter().zip(FROZEN_NONE_INLINE_VALUES) {
        // A row that Wave C deletes is gone from `PARAMS.md` (its entry is checked there).
        if WAVE_C
            .iter()
            .any(|w| w.id == *name && w.dest == Dest::Delete)
        {
            continue;
        }
        let row = table_rows(&md)
            .into_iter()
            .find(|r| r.name == *name)
            .expect("the row");
        assert_eq!(row.value, *value, "{name}");
    }
}

/// The rows of the analyzer: with these, 224 stable IDs in all.
const ANALYZER_IDS: usize = 122;
const TOTAL_IDS: usize = 224;

fn frozen_pairs() -> Vec<(String, String)> {
    FROZEN_NONE
        .iter()
        .map(|&(n, v)| (n.to_string(), v.to_string()))
        .chain(
            FROZEN_NONE_INLINE
                .iter()
                .zip(FROZEN_NONE_INLINE_VALUES)
                .map(|(&n, &v)| (n.to_string(), v.to_string())),
        )
        .collect()
}

fn env(files: &Disk) -> Env<'_> {
    let mut declared = BTreeMap::new();
    for file in SOURCES {
        for (name, _, value) in consts(&read(&format!("src/{file}"))) {
            declared.insert(name, value);
        }
    }
    Env {
        files,
        rows: table_rows(&read("PARAMS.md")),
        declared,
        // The visualizer has no value the frozen `compat_v1` reads and no `Params` field.
        contract_compat: &[],
        policy_frozen: &[],
        compat_files: &[],
    }
}

#[test]
fn migration_covers_every_frozen_id_once() {
    covers_every_frozen_id_once(&P5_MIGRATION, &frozen_pairs()).unwrap();
    assert_eq!(
        P5_MIGRATION.len(),
        FROZEN_NONE.len() + FROZEN_NONE_INLINE.len()
    );
    assert_eq!(P5_MIGRATION.len(), 102);
    // 122 in the analyzer and 102 here are the 224 rows of class none of Phase 5; the analyzer's
    // own table is counted from its text (its entries are the lines that open a table call).
    assert_eq!(ANALYZER_IDS + P5_MIGRATION.len(), TOTAL_IDS);
    let analyzer = read("../chart-analyzer/tests/ledger.rs");
    let table = analyzer
        .split("const P5_MIGRATION")
        .nth(1)
        .and_then(|t| t.split("\n];").next())
        .expect("the analyzer's P5_MIGRATION");
    let entries = table
        .lines()
        .filter(|l| {
            ["pending(", "delete(", "class(", "relocate(", "keep_none("]
                .iter()
                .any(|k| l.starts_with(&format!("    {k}")))
        })
        .count();
    assert_eq!(
        entries, ANALYZER_IDS,
        "the analyzer's P5_MIGRATION has that many entries"
    );
    // The table's entries that have left `pending` carry a destination and evidence, which the
    // checks of `tests/p5_ledger/mod.rs` hold against the code and `PARAMS.md`.
    assert!(
        P5_MIGRATION
            .iter()
            .all(|m| (m.dest == Dest::KeepNone("pending")) == (m.evidence == "pending"))
    );
}

#[test]
fn migration_destinations_hold() {
    let disk = Disk::here();
    destinations_hold(&effective(), &env(&disk)).unwrap();
    // The `none` rows of PARAMS.md are the migration's, less what it moves.
    let md = read("PARAMS.md");
    let (inside, outside) = class_counts(&md);
    let moved = effective()
        .iter()
        .filter(|m| !matches!(m.dest, Dest::KeepNone(_)))
        .count();
    assert_eq!(inside[5] + outside[5], P5_MIGRATION.len() - moved);
}

#[test]
fn class_brackets_name_evidence_that_exists() {
    let disk = Disk::here();
    evidence_and_labels_hold(&effective(), &env(&disk)).unwrap();
}

#[test]
fn mirrors_are_defined_as_their_target() {
    let disk = Disk::here();
    // `METER_MIN`, `METER_MAX` and `CUE_LOCKED` become `C (mirror: <path>)` in a later phase; the
    // check runs on whatever the table holds.
    let n = mirrors_hold(&effective(), &env(&disk)).unwrap();
    assert_eq!(
        n,
        effective()
            .iter()
            .filter(|m| matches!(m.dest, Dest::Class(l) if l.starts_with("C (mirror:")))
            .count()
    );
}

/// What a row says of a value: the text itself, whitespace collapsed, or `(long)`.
fn shown(value: &str) -> String {
    let one: String = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.len() > LONG {
        "(long)".to_string()
    } else {
        one
    }
}

struct Declared {
    place: String,
    value: String,
}

/// The `const` items outside the test module of `src`: name, line (from 1) and value as written.
fn consts(src: &str) -> Vec<(String, usize, String)> {
    let lines: Vec<&str> = src.lines().collect();
    let mut found = vec![];
    for (i, line) in lines.iter().enumerate() {
        // The test module is the first `#[cfg(test)]` at the left margin; an indented one is a
        // probe or an injection inside an item.
        if line.starts_with("#[cfg(test)]") {
            break;
        }
        let line = line.trim_start();
        let rest = line
            .strip_prefix("pub(crate) ")
            .or_else(|| line.strip_prefix("pub(super) "))
            .or_else(|| line.strip_prefix("pub "))
            .unwrap_or(line);
        let Some(rest) = rest.strip_prefix("const ") else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        // `const fn` and the like are not constants.
        if name.is_empty() || name.chars().any(|c| c.is_ascii_lowercase()) {
            continue;
        }
        // The value: after the first `=`, up to the `;` outside any brackets and strings.
        let text = lines[i..].join("\n");
        let eq = text.find('=').expect("a const has a value");
        let text = &text[eq + 1..];
        let (mut depth, mut quoted, mut end) = (0i32, false, text.len());
        for (at, c) in text.char_indices() {
            match c {
                '"' => quoted = !quoted,
                '[' | '(' | '{' if !quoted => depth += 1,
                ']' | ')' | '}' if !quoted => depth -= 1,
                ';' if !quoted && depth == 0 => {
                    end = at;
                    break;
                }
                _ => {}
            }
        }
        found.push((name, i + 1, shown(&text[..end])));
    }
    found
}

/// The `key = value` pairs of the inline table `{ ... }` in `content`, split at the commas that
/// are not inside brackets.
fn table_pairs(content: &str) -> Vec<(String, String)> {
    let inner = content
        .trim()
        .strip_prefix('{')
        .and_then(|c| c.strip_suffix('}'));
    let Some(inner) = inner else {
        return vec![];
    };
    let (mut pairs, mut depth, mut piece) = (vec![], 0, String::new());
    for c in inner.chars() {
        match c {
            '[' | '{' => depth += 1,
            ']' | '}' => depth -= 1,
            _ => {}
        }
        if c == ',' && depth == 0 {
            pairs.push(std::mem::take(&mut piece));
        } else {
            piece.push(c);
        }
    }
    pairs.push(piece);
    pairs
        .iter()
        .filter_map(|p| {
            p.split_once('=')
                .map(|(k, v)| (k.trim().to_string(), shown(v)))
        })
        .collect()
}

/// The rows `runtime.toml` calls for: `target.key` for every key of a `when`, and
/// `target.fallback` for a `fallback`, with the line they are on and the value. A target with
/// several binds is told apart by `@source`.
fn toml_rows(toml: &str) -> BTreeMap<String, Declared> {
    struct Bind {
        target: String,
        source: String,
        parts: Vec<(&'static str, usize, String)>,
    }
    let mut binds: Vec<Bind> = vec![];
    for (i, line) in toml.lines().enumerate() {
        if line.starts_with("[[bind]]") {
            binds.push(Bind {
                target: String::new(),
                source: String::new(),
                parts: vec![],
            });
            continue;
        }
        let Some(bind) = binds.last_mut() else {
            continue;
        };
        let after = |name: &str| {
            line.strip_prefix(name)
                .and_then(|r| r.trim_start().strip_prefix('='))
                .map(|r| r.trim().to_string())
        };
        if let Some(t) = after("target") {
            bind.target = t.trim_matches('"').to_string();
        } else if let Some(s) = after("source") {
            bind.source = s.trim_matches('"').to_string();
        } else if let Some(r) = after("when") {
            bind.parts.push(("when", i + 1, r));
        } else if let Some(r) = after("fallback") {
            bind.parts.push(("fallback", i + 1, r));
        }
    }
    let mut rows = BTreeMap::new();
    for bind in &binds {
        let shared = binds.iter().filter(|b| b.target == bind.target).count() > 1;
        let id = if shared {
            format!("{}@{}", bind.target, bind.source)
        } else {
            bind.target.clone()
        };
        for (kind, line, content) in &bind.parts {
            let place = format!("runtime.toml:{line}");
            if *kind == "when" {
                for (key, value) in table_pairs(content) {
                    rows.insert(
                        format!("{id}.{key}"),
                        Declared {
                            place: place.clone(),
                            value,
                        },
                    );
                }
            } else {
                rows.insert(
                    format!("{id}.fallback"),
                    Declared {
                        place,
                        value: shown(content),
                    },
                );
            }
        }
    }
    rows
}

/// The cells of a ledger row: the name, `file:line`, value, class (the others are for people).
struct Row {
    name: String,
    place: String,
    value: String,
    class: String,
    source: String,
}

fn rows(md: &str) -> Vec<Row> {
    md.lines()
        .filter(|l| l.starts_with("| `"))
        .map(|l| {
            let cells: Vec<&str> = l.split('|').map(str::trim).collect();
            assert!(cells.len() >= 9, "a row has 7 cells: {l}");
            Row {
                name: cells[1].trim_matches('`').to_string(),
                place: cells[2].trim_matches('`').to_string(),
                value: cells[3].trim_matches('`').to_string(),
                class: cells[5].to_string(),
                source: cells[6].to_string(),
            }
        })
        .collect()
}

/// The class without its note: `none (new)` is `none`.
fn class_word(class: &str) -> &str {
    class.split(" (").next().unwrap_or("")
}

/// Whether `class` is A, B, C, D, E or none, with a note in brackets after it, whatever the
/// migration table says of the row (see `is_class_for`: `none (<reason>)` needs the table).
fn is_class(class: &str) -> bool {
    is_class_for(class, None)
}

#[test]
fn every_constant_and_toml_number_has_one_right_row_and_every_row_something_to_name() {
    let mut per_file: Vec<(String, String, usize, String)> = vec![];
    for file in SOURCES {
        for (name, line, value) in consts(&read(&format!("src/{file}"))) {
            per_file.push((file.to_string(), name, line, value));
        }
    }
    // What the code declares: the key of its row, where, and its value.
    let mut declared: BTreeMap<String, Declared> = BTreeMap::new();
    for (file, name, line, value) in &per_file {
        let shared = per_file.iter().filter(|(_, n, _, _)| n == name).count() > 1;
        let key = if shared {
            format!("{file}::{name}")
        } else {
            name.clone()
        };
        let place = format!("{file}:{line}");
        let old = declared.insert(
            key.clone(),
            Declared {
                place,
                value: value.clone(),
            },
        );
        assert!(old.is_none(), "{key} is declared twice");
    }
    let from_consts = declared.len();
    declared.extend(toml_rows(&read("runtime.toml")));
    assert!(
        from_consts > 140,
        "the scan found only {from_consts} constants"
    );
    assert!(
        declared.len() > from_consts + 20,
        "the scan found too few toml numbers"
    );

    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for row in rows(&read("PARAMS.md")) {
        *count.entry(row.name.clone()).or_default() += 1;
        let Some(want) = declared.get(&row.name) else {
            panic!(
                "PARAMS.md has a row for {}, which the code does not declare",
                row.name
            );
        };
        assert_eq!(row.place, want.place, "the place of {}", row.name);
        assert_eq!(row.value, want.value, "the value of {}", row.name);
        assert!(
            is_class_for(&row.class, dest_of(&effective(), &row.name)),
            "the class of {} is {:?}",
            row.name,
            row.class
        );
    }
    for name in declared.keys() {
        assert_eq!(
            count.get(name).copied().unwrap_or(0),
            1,
            "{name} needs exactly one row in PARAMS.md"
        );
    }
}

#[test]
fn the_scan_reads_values_as_written() {
    let src = "const A: f64 = 1.5;\nconst B: [(f64, f64); 2] = [(0.5, 0.5),\n    (1.0, 1.0)];\npub const fn f() {}\n";
    let found = consts(src);
    let names: Vec<_> = found.iter().map(|(n, ..)| n.as_str()).collect();
    assert_eq!(names, ["A", "B"]);
    assert_eq!(found[0].2, "1.5");
    assert_eq!(found[1].2, "[(0.5, 0.5), (1.0, 1.0)]");
    assert!(is_class("E (pending hand test)") && is_class("none") && !is_class("B?"));
}

/// The `(name, class)` of each row of the "Inline literals" table: the numbers written in
/// functions. Their values and places are not checked (a line number there goes stale without a
/// failure; the class is what counts).
fn inline_rows(md: &str) -> Vec<(String, String)> {
    inline_full_rows(md)
        .into_iter()
        .map(|r| (r.name, r.class))
        .collect()
}

/// The rows of the "Inline literals" table with the cells that are checked: name, place, value,
/// class and source.
fn inline_full_rows(md: &str) -> Vec<Row> {
    let mut in_table = false;
    let mut found = vec![];
    for line in md.lines() {
        if line.starts_with("## ") {
            in_table = line.trim() == "## Inline literals";
            continue;
        }
        if !in_table || !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        // The header and the rule under it are not rows.
        if cells.get(1) == Some(&"name") || cells.get(1).is_some_and(|c| c.starts_with("---")) {
            continue;
        }
        assert!(cells.len() >= 8, "an inline row has 6 cells: {line}");
        found.push(Row {
            name: cells[1].to_string(),
            place: cells[2].to_string(),
            value: cells[3].to_string(),
            class: cells[5].to_string(),
            source: cells[6].to_string(),
        });
    }
    found
}

/// Whether `none` rows (named ones with their value, and inline ones) are all frozen ones: the
/// first thing wrong is the error.
fn none_rows_are_frozen(
    named: &[(String, String)],
    inline: &[String],
    frozen: &[(&str, &str)],
    frozen_inline: &[&str],
) -> Result<(), String> {
    for (name, value) in named {
        match frozen.iter().find(|(n, _)| n == name) {
            None => {
                return Err(format!(
                    "`{name}` is a new row of class none: give it a class"
                ));
            }
            Some((_, was)) if was != value => {
                return Err(format!(
                    "the value of the none row `{name}` changed from {was} to {value}: source it \
                     (class A to E) and take it off FROZEN_NONE"
                ));
            }
            Some(_) => {}
        }
    }
    for name in inline {
        if !frozen_inline.contains(&name.as_str()) {
            return Err(format!(
                "the inline literal {name:?} is a new row of class none"
            ));
        }
    }
    Ok(())
}

/// The first protocol file a class D row names that is missing (a file name ending `.md` in its
/// source cell, looked for under the crate), or the row has none.
fn missing_protocol(rows: &[Row], exists: impl Fn(&str) -> bool) -> Option<String> {
    for row in rows.iter().filter(|r| class_word(&r.class) == "D") {
        let file = row
            .source
            .split(|c: char| c.is_whitespace() || "`,;:()".contains(c))
            .map(|w| w.trim_matches('.'))
            .find(|w| w.ends_with(".md") && w.len() > 3);
        match file {
            None => {
                return Some(format!(
                    "{} is class D and names no protocol file",
                    row.name
                ));
            }
            Some(file) if !exists(file) => {
                return Some(format!("{} names {file}, which does not exist", row.name));
            }
            Some(_) => {}
        }
    }
    None
}

/// The moves of Wave A (TASK-4.39) after Phase 5: new evidence, dedups and declared value changes,
/// each with its pinning test and commit. `FROZEN_NONE` and `P5_MIGRATION` stay as they are.
///
/// A2a (bytes-identical): both are the same number as a surviving row, so the copy goes. The
/// `commit` of a dedup is the commit at which the deleted row was last alive (the row cannot name
/// the commit that deletes it).
const WAVE_A: [WaveA; 2] = [
    WaveA {
        id: "SILENT_LOUDNESS",
        kind: WaveKind::Dedup,
        dest: Dest::Delete,
        value: "",
        parent: "Params::silence",
        evidence: "test:the_silent_floor_is_the_analyzers_silence",
        commit: "60f0c667d",
    },
    WaveA {
        id: "director.burst.lift",
        kind: WaveKind::Dedup,
        dest: Dest::Delete,
        value: "",
        parent: "CUE_LIFT",
        evidence: "test:the_burst_lift_is_the_cue_lift_and_runtime_toml_does_not_repeat_it",
        commit: "60f0c667d",
    },
];

/// The moves of Wave C (TASK-4.39), the rest of `none`: new evidence, structural deletes, mirrors
/// and new rows, each with its test and commit (rules W-C1 to W-C5 of
/// `chart-analyzer/tests/p5_ledger/mod.rs`). Empty at C0. A row is added in the same commit as the
/// code, `PARAMS.md`, `P5-PARAMS.md#wc-*` and the ceilings below.
const WAVE_C: [WaveC; 29] = [
    WaveC {
        // C1a (bytes-identical). The commit the move is laid on is its parent: a commit cannot
        // name itself.
        id: "onset event strength",
        kind: WaveCKind::StructuralDelete {
            mechanism_test: "onset_event_strengths_are_the_streams_own_and_at_least_the_pick_floor",
        },
        dest: Dest::Delete,
        value: "",
        parent: "",
        evidence: "test:onset_event_strengths_are_the_streams_own_and_at_least_the_pick_floor;anchor:P5-PARAMS.md#wc-c1a",
        commit: "b35c79c93",
    },
    WaveC {
        // C1b (pre-registered behaviour change, `P5-PARAMS.md#wc-c1b`).
        id: "TEMPO_STEP",
        kind: WaveCKind::StructuralDelete {
            mechanism_test: "the_tempo_glide_follows_a_share_of_the_tempo_at_any_tempo",
        },
        dest: Dest::Delete,
        value: "",
        parent: "",
        evidence: "test:the_tempo_glide_follows_a_share_of_the_tempo_at_any_tempo;anchor:P5-PARAMS.md#wc-c1b",
        commit: "960119f3c",
    },
    WaveC {
        // C1b (pre-registered behaviour change, `P5-PARAMS.md#wc-c1b`).
        id: "TEMPO_EXACT",
        kind: WaveCKind::StructuralDelete {
            mechanism_test: "the_tempo_glide_follows_a_share_of_the_tempo_at_any_tempo",
        },
        dest: Dest::Delete,
        value: "",
        parent: "",
        evidence: "test:the_tempo_glide_follows_a_share_of_the_tempo_at_any_tempo;anchor:P5-PARAMS.md#wc-c1b",
        commit: "960119f3c",
    },
    WaveC {
        // C1b (pre-registered behaviour change, `P5-PARAMS.md#wc-c1b`).
        id: "CLOCK_ARRIVED",
        kind: WaveCKind::StructuralDelete {
            mechanism_test: "the_clock_eases_to_each_beat_and_ends_on_it_at_every_frame_rate",
        },
        dest: Dest::Delete,
        value: "",
        parent: "",
        evidence: "test:the_clock_eases_to_each_beat_and_ends_on_it_at_every_frame_rate;anchor:P5-PARAMS.md#wc-c1b",
        commit: "960119f3c",
    },
    WaveC {
        // C1b (pre-registered behaviour change, `P5-PARAMS.md#wc-c1b`).
        id: "LEVEL_BINS",
        kind: WaveCKind::StructuralDelete {
            mechanism_test: "the_level_ranks_the_music_heard_and_a_pause_adds_none_of_it",
        },
        dest: Dest::Delete,
        value: "",
        parent: "",
        evidence: "test:the_level_ranks_the_music_heard_and_a_pause_adds_none_of_it;anchor:P5-PARAMS.md#wc-c1b",
        commit: "960119f3c",
    },
    WaveC {
        // C1b (pre-registered behaviour change, `P5-PARAMS.md#wc-c1b`).
        id: "LOCK_BEATS",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class(
            "C (derivation: one and a half periods, the edge between a beat on time and a beat missed)",
        ),
        value: "1.5",
        parent: "",
        evidence: "test:locked_falls_to_zero_after_one_and_a_half_beats_without_one;anchor:P5-PARAMS.md#wc-c1b",
        commit: "960119f3c",
    },
    WaveC {
        // C1b (pre-registered behaviour change, `P5-PARAMS.md#wc-c1b`).
        id: "TEMPO_JND",
        kind: WaveCKind::NewRow,
        dest: Dest::Class(
            "C (derivation: a Weber fraction of tempo, the middle of the 2 % to 6 % that listeners tell apart)",
        ),
        value: "0.04",
        parent: "",
        evidence: "test:the_tempo_glide_starts_and_ends_at_one_share_of_the_tempo;anchor:P5-PARAMS.md#wc-c1b",
        commit: "960119f3c",
    },
    WaveC {
        // C1b (pre-registered behaviour change, `P5-PARAMS.md#wc-c1b`): a new constant of the level history.
        id: "LEVELS",
        kind: WaveCKind::NewRow,
        dest: Dest::Class(
            "C (derivation: two to the tenth levels, a step of under a thousandth of the energy range)",
        ),
        value: "1024",
        parent: "",
        evidence: "test:the_level_history_is_a_time_weighted_empirical_distribution;anchor:P5-PARAMS.md#wc-c1b",
        commit: "960119f3c",
    },
    WaveC {
        // C1b (pre-registered behaviour change, `P5-PARAMS.md#wc-c1b`): a new constant of the level history.
        id: "LEVEL_RESCALE",
        kind: WaveCKind::NewRow,
        dest: Dest::Class(
            "C (derivation: the exponent at which the weights, e^500 or 1.4e217, are far from the 1.8e308 an f64 holds)",
        ),
        value: "500.0",
        parent: "",
        evidence: "test:the_level_history_is_a_time_weighted_empirical_distribution;anchor:P5-PARAMS.md#wc-c1b",
        commit: "960119f3c",
    },
    WaveC {
        // C1b-2 (pre-registered, `P5-PARAMS.md#wc-c1b-2`): the frame's wall time has two readers.
        id: "MAX_WALL_DT",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class(
            "C (derivation: the slowest fade of the signals times ln 510, a fall under half a step of an 8-bit display)",
        ),
        value: "9.36",
        parent: "",
        evidence: "test:max_wall_dt_is_the_slowest_fade_to_half_a_display_step;anchor:P5-PARAMS.md#wc-c1b-2",
        commit: "ab47715e8",
    },
    WaveC {
        // The live `feel` band, a row that was missed before Wave C: the literal at
        // `scene/audio.rs:150` is the analyzer's `Params::feel_band`. It becomes a defined mirror at
        // C1e; until then the test holds the two literals equal, and W-C3 holds the analyzer's row not
        // to be `none` at C3.
        id: "live feel band",
        kind: WaveCKind::NewRow,
        dest: Dest::Class("C (mirror: Params::feel_band)"),
        value: "(0.5..=12.0)",
        parent: "",
        evidence: "test:the_live_feel_band_is_the_analyzers_feel_band",
        commit: "4dafbe944",
    },
    WaveC {
        // C1c (pre-registered behaviour change, `P5-PARAMS.md#wc-c1c`).
        id: "SILENT_SPAN",
        kind: WaveCKind::StructuralDelete {
            mechanism_test: "a_silent_span_of_the_chart_is_silent_to_its_end_and_no_longer",
        },
        dest: Dest::Delete,
        value: "",
        parent: "",
        evidence: "test:a_silent_span_of_the_chart_is_silent_to_its_end_and_no_longer;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    WaveC {
        // C1c (pre-registered behaviour change, `P5-PARAMS.md#wc-c1c`).
        id: "AUDIBLE_FULL",
        kind: WaveCKind::StructuralDelete {
            mechanism_test: "audible_is_what_the_music_says_is_heard_and_stays_in_0_to_1",
        },
        dest: Dest::Delete,
        value: "",
        parent: "",
        evidence: "test:audible_is_what_the_music_says_is_heard_and_stays_in_0_to_1;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    WaveC {
        // C1c (pre-registered behaviour change, `P5-PARAMS.md#wc-c1c`).
        id: "FLUX_FLOOR",
        kind: WaveCKind::StructuralDelete {
            mechanism_test: "nothing_is_an_onset_under_the_absolute_gate",
        },
        dest: Dest::Delete,
        value: "",
        parent: "",
        evidence: "test:nothing_is_an_onset_under_the_absolute_gate;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    WaveC {
        // C1c (pre-registered behaviour change, `P5-PARAMS.md#wc-c1c`).
        id: "SILENT_POWER",
        kind: WaveCKind::StructuralDelete {
            mechanism_test: "silent_power_decides_the_energy_at_a_fade_in",
        },
        dest: Dest::Delete,
        value: "",
        parent: "",
        evidence: "test:silent_power_decides_the_energy_at_a_fade_in;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    WaveC {
        // C1c (pre-registered behaviour change, `P5-PARAMS.md#wc-c1c`).
        id: "ENERGY_SHORT_SECONDS",
        kind: WaveCKind::Mirror {
            target: "chart_analyzer::loudness::S_WEIGHTING_S",
        },
        dest: Dest::Class("C (mirror: chart_analyzer::loudness::S_WEIGHTING_S)"),
        value: "chart_analyzer::loudness::S_WEIGHTING_S",
        parent: "",
        evidence: "test:the_live_constants_mirror_the_analyzer_s;test:the_short_energy_is_the_s_weighting_with_the_exact_discrete_step;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    WaveC {
        // C1c (pre-registered behaviour change, `P5-PARAMS.md#wc-c1c`).
        id: "BLOCK_OVERLAP",
        kind: WaveCKind::NewRow,
        dest: Dest::Class(
            "C (derivation: a block of 400 ms every 100 ms, the overlap of the gating blocks of BS.1770; the clause is not read)",
        ),
        value: "0.75",
        parent: "",
        evidence: "test:the_live_loudness_reads_a_tone_in_the_blocks_and_bins_of_ebur128;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    WaveC {
        // C1c (pre-registered behaviour change, `P5-PARAMS.md#wc-c1c`).
        id: "BINS",
        kind: WaveCKind::NewRow,
        dest: Dest::Class(
            "C (derivation: 100 LU of bins of `BIN_LU`, from -70 LUFS, the absolute gate, to +30 LUFS)",
        ),
        value: "1000",
        parent: "",
        evidence: "test:the_live_loudness_reads_a_tone_in_the_blocks_and_bins_of_ebur128;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    WaveC {
        // C1c (pre-registered behaviour change, `P5-PARAMS.md#wc-c1c`).
        id: "BIN_LU",
        kind: WaveCKind::NewRow,
        dest: Dest::Class("B"),
        value: "0.1",
        parent: "",
        evidence: "anchor:P5-SOURCES.md#bin_lu;test:the_live_loudness_reads_a_tone_in_the_blocks_and_bins_of_ebur128;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    // C1e (live path of the same source as the chart, `P5-PARAMS.md#wc-c1e`).
    WaveC {
        id: "HOPS_PER_SECOND",
        kind: WaveCKind::Mirror {
            target: "chart_analyzer::front::FPS",
        },
        dest: Dest::Class("C (mirror: chart_analyzer::front::FPS)"),
        value: "chart_analyzer::front::FPS",
        parent: "",
        evidence: "test:the_live_constants_mirror_the_analyzer_s;anchor:P5-PARAMS.md#wc-c1e",
        commit: "692a43a1b",
    },
    WaveC {
        id: "FEEL_RATE",
        kind: WaveCKind::Mirror {
            target: "chart_analyzer::front::FPS",
        },
        dest: Dest::Class("C (mirror: chart_analyzer::front::FPS)"),
        value: "chart_analyzer::front::FPS as f32",
        parent: "",
        evidence: "test:the_feel_rate_mirrors_the_analyzer;anchor:P5-PARAMS.md#wc-c1e",
        commit: "692a43a1b",
    },
    WaveC {
        id: "FLUX_LAG",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class(
            "C (derivation: the analyzer's raw_low lag, the same number of hops now that the hops are at the analyzer's frame rate)",
        ),
        value: "2",
        parent: "",
        evidence: "test:the_live_constants_mirror_the_analyzer_s;anchor:P5-PARAMS.md#wc-c1e",
        commit: "692a43a1b",
    },
    WaveC {
        id: "COMPRESSION",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class(
            "C (derivation: the analyzer's Params::compression, pinned equal by a test)",
        ),
        value: "1_000.0",
        parent: "",
        evidence: "test:the_live_constants_mirror_the_analyzer_s;anchor:P5-PARAMS.md#wc-c1e",
        commit: "692a43a1b",
    },
    WaveC {
        // C2d-0 (pre-registered behaviour change, `P5-PARAMS.md#wc-c2d`): the signal-layer flash limiter.
        id: "FLASH_WINDOW",
        kind: WaveCKind::NewRow,
        dest: Dest::Class("C (derivation: WCAG 2.2 SC 2.3.1, any 1 s period)"),
        value: "1.0",
        parent: "",
        evidence: "test:a_dense_burst_never_flashes_more_than_three_times_in_a_second;anchor:P5-PARAMS.md#wc-c2d",
        commit: "657c03cc4",
    },
    WaveC {
        // C2d-0 (pre-registered behaviour change, `P5-PARAMS.md#wc-c2d`): the signal-layer flash limiter.
        id: "FLASH_COUNT",
        kind: WaveCKind::NewRow,
        dest: Dest::Class(
            "C (derivation: WCAG 2.3.1 count, 3 flashes/s, applied conservatively to every flash-capable signal event as a signal-layer upper bound; pixel-level 10-degree luminance & red-flash WCAG 2.2 SC 2.3.1 is a separate Flutter/Shader track)",
        ),
        value: "3",
        parent: "",
        evidence: "test:a_dense_burst_never_flashes_more_than_three_times_in_a_second;anchor:P5-PARAMS.md#wc-c2d",
        commit: "657c03cc4",
    },
    WaveC {
        // C2d-1 (`P5-PARAMS.md#wc-c2d`): the standard time weighting, not worse than the incumbent.
        id: "LEVEL_ATTACK",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class(
            "C (derivation: IEC 61672-1 time weightings, I rises in 35 ms and F in 125 ms; class C pending the verbatim standard, R11)",
        ),
        value: "0.035",
        parent: "",
        evidence: "test:the_level_time_constants_are_the_iec_impulse_rise_and_fast_fall;anchor:P5-PARAMS.md#wc-c2d",
        commit: "1c5827489",
    },
    WaveC {
        // C2d-1 (`P5-PARAMS.md#wc-c2d`): the standard time weighting, not worse than the incumbent.
        id: "LEVEL_RELEASE",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class(
            "C (derivation: IEC 61672-1 time weightings, I rises in 35 ms and F in 125 ms; class C pending the verbatim standard, R11)",
        ),
        value: "0.125",
        parent: "",
        evidence: "test:the_level_time_constants_are_the_iec_impulse_rise_and_fast_fall;anchor:P5-PARAMS.md#wc-c2d",
        commit: "1c5827489",
    },
    WaveC {
        // C2e (pre-registered behaviour change, `P5-PARAMS.md#wc-c2e`): the long energy is the integrated loudness.
        id: "ENERGY_LONG_SECONDS",
        kind: WaveCKind::StructuralDelete {
            mechanism_test: "the_long_energy_is_the_integrated_loudness_since_the_song_began",
        },
        dest: Dest::Delete,
        value: "",
        parent: "",
        evidence: "test:the_long_energy_is_the_integrated_loudness_since_the_song_began;anchor:P5-PARAMS.md#wc-c2e",
        commit: "ddf3c5b99",
    },
    WaveC {
        // C2e (`P5-PARAMS.md#wc-c2e`): the gate of the integrated loudness, a new constant.
        id: "INTEGRATED_GATE_LU",
        kind: WaveCKind::NewRow,
        dest: Dest::Class(
            "C (derivation: BS.1770 relative gate of -10 LU under the mean of the blocks over the absolute gate; the clause is not read, R11)",
        ),
        value: "-10.0",
        parent: "",
        evidence: "test:conformance_the_live_integrated_loudness_leaves_out_blocks_under_the_relative_gate;anchor:P5-PARAMS.md#wc-c2e",
        commit: "ddf3c5b99",
    },
];

/// Rows of class `none` of the tables in scope, and of the "Out of scope" table, when Wave C
/// starts (C0).
const NONE_START_VZ: usize = 35;
const NONE_START_VZ_OUT: usize = 13;

/// The `none` rows `PARAMS.md` has now, in scope and out of scope. Each equals its start less the
/// Wave C rows that leave `none` in that scope: a test holds both sides as an equation, so a
/// ceiling, the rows and the Wave C table move together or the test fails. They only go down.
const NONE_CEILING_VZ: usize = 23;
const NONE_CEILING_VZ_OUT: usize = 6;

/// Whether a mirror's target must not be `none` (W-C3): set at C3, the frozen final check.
const WAVE_C_FINAL: bool = false;

/// The P5 table with the Wave A moves laid over it: where the Wave C moves start from.
fn effective_before_wave_c() -> Vec<Migration> {
    effective_migrations(&P5_MIGRATION, &WAVE_A)
}

/// The P5 table with the Wave A and Wave C moves laid over it: what the code and `PARAMS.md` are
/// held to.
fn effective() -> Vec<Migration> {
    effective_migrations_wave_c(&effective_before_wave_c(), &WAVE_C)
}

/// The 13 rows of the "Out of scope" table of `PARAMS.md` (the live tracker, `rhythm.rs`) when
/// Wave C starts. A row that Wave C deletes is no longer in the table, so the scope of a Wave C
/// entry is read from this list.
const OUT_OF_SCOPE_IDS: [&str; 17] = [
    "HOPS_PER_SECOND",
    "WINDOW_SECONDS",
    "FLUX_LAG",
    "rhythm.rs::BANDS",
    "COMPRESSION",
    "FLUX_FLOOR",
    "FLUX_AVERAGE_SECONDS",
    "ONSET_DECAY_SECONDS",
    "PEAK_DECAY_SECONDS",
    "MIN_PEAK",
    "ENERGY_SHORT_SECONDS",
    "ENERGY_LONG_SECONDS",
    "SILENT_POWER",
    // Rows of Wave C C1c (the live loudness).
    "BLOCK_OVERLAP",
    "BINS",
    "BIN_LU",
    // A row of Wave C C2e.
    "INTEGRATED_GATE_LU",
];

/// How many Wave C rows leave `none` in scope and out of scope (a new row leaves none).
fn wave_c_left_by_scope() -> (usize, usize) {
    let movers: Vec<&WaveC> = WAVE_C
        .iter()
        .filter(|w| w.kind != WaveCKind::NewRow)
        .collect();
    let outside = movers
        .iter()
        .filter(|w| OUT_OF_SCOPE_IDS.contains(&w.id))
        .count();
    (movers.len() - outside, outside)
}

#[test]
fn the_live_feel_band_is_the_analyzers_feel_band() {
    // `scene/audio.rs:150` reads `(0.5..=12.0).contains(&f)`: the band of `Params::feel_band`.
    let (low, high) = chart_analyzer::Params::default().feel_band;
    let text = read("src/scene/audio.rs");
    let line = text.lines().nth(149).expect("scene/audio.rs has line 150");
    // The line is in `measure`, the function the row names.
    let function = "measure";
    assert!(
        text.lines()
            .take(149)
            .any(|l| l.contains(&format!("fn {function}("))),
        "no `fn {function}` before scene/audio.rs:150"
    );
    assert!(
        line.contains(&format!("({low:?}..={high:?}).contains(&f)")),
        "the band at scene/audio.rs:150 is not the analyzer's feel_band ({low:?}, {high:?}): {line}"
    );
}

#[test]
fn the_ledger_of_this_crate_reads_the_aux_guard_of_the_analyzer() {
    // The aux hashes are declared in `chart-analyzer/examples/support/guard.rs`; a ledger of
    // another crate finds it from the repository root.
    let guard = p5_ledger::aux_guard_text(&Disk::here());
    for name in p5_ledger::AUX_HASH_NAMES {
        assert!(
            guard.contains(&format!("pub const {name}")),
            "{name} is not declared"
        );
    }
}

#[test]
fn wave_c_moves_are_declared_and_evidenced() {
    let disk = Disk::here();
    let before = effective_before_wave_c();
    wave_c_table_holds(&WAVE_C, &before, &env(&disk), WAVE_C_FINAL).unwrap();
    let frozen: Vec<(&str, &str)> = FROZEN_NONE
        .iter()
        .copied()
        .chain(
            FROZEN_NONE_INLINE
                .iter()
                .copied()
                .zip(FROZEN_NONE_INLINE_VALUES.iter().copied()),
        )
        .collect();
    check_wave_c_new_rows_staged(&WAVE_C, &before, &frozen, &env(&disk), WAVE_C_FINAL).unwrap();
}

#[test]
fn the_none_rows_are_the_ceilings_and_each_ceiling_is_its_start_less_wave_c() {
    // Two equations, not `<=`: the numbers here, the rows of `PARAMS.md` and the Wave C table move
    // in one commit or the test fails (`none_ratchet_holds` has the synthetic cases).
    let md = read("PARAMS.md");
    let (inside, outside) = class_counts(&md);
    let (left_in, left_out) = wave_c_left_by_scope();
    none_ratchet_holds(
        "visualizer",
        inside[5],
        NONE_CEILING_VZ,
        NONE_START_VZ,
        left_in,
    )
    .unwrap();
    none_ratchet_holds(
        "visualizer (out of scope)",
        outside[5],
        NONE_CEILING_VZ_OUT,
        NONE_START_VZ_OUT,
        left_out,
    )
    .unwrap();
    // The 13 rows of the live tracker are the ones that are out of scope now.
    let out_rows: Vec<String> = md
        .lines()
        .skip_while(|l| !l.starts_with("## Out of scope"))
        .skip(1)
        .take_while(|l| !l.starts_with("## "))
        .filter(|l| l.starts_with("| `"))
        .map(|l| {
            l.split('|')
                .nth(1)
                .unwrap_or("")
                .trim()
                .trim_matches('`')
                .to_string()
        })
        .collect();
    assert!(
        out_rows
            .iter()
            .all(|r| OUT_OF_SCOPE_IDS.contains(&r.as_str()))
    );
}

#[test]
fn wave_a_moves_are_declared_and_evidenced() {
    let disk = Disk::here();
    wave_a_table_holds(&WAVE_A, &P5_MIGRATION, &env(&disk)).unwrap();
}

#[test]
fn only_the_frozen_rows_are_none_and_a_class_d_row_names_its_protocol() {
    let md = read("PARAMS.md");
    // A Wave A value change is a declared exception: the row may show its declared value.
    let declared = wave_a_none_values(&WAVE_A);
    let named: Vec<(String, String)> = rows(&md)
        .into_iter()
        .filter(|r| class_word(&r.class) == "none")
        .map(|r| (r.name, r.value))
        .map(|(n, v)| match FROZEN_NONE.iter().find(|(f, _)| *f == n) {
            Some((_, was)) if declared.contains(&(n.clone(), v.clone())) => (n, was.to_string()),
            _ => (n, v),
        })
        .collect();
    let inline: Vec<String> = inline_rows(&md)
        .into_iter()
        .filter(|(_, class)| class_word(class) == "none")
        .map(|(name, _)| name)
        .collect();
    none_rows_are_frozen(&named, &inline, FROZEN_NONE, FROZEN_NONE_INLINE).unwrap();
    for (name, class) in inline_rows(&md) {
        assert!(
            is_class_for(&class, dest_of(&effective(), &name)),
            "the class of {name} is {class:?}"
        );
    }
    let mut all = rows(&md);
    all.extend(inline_full_rows(&md));
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(
        missing_protocol(&all, |file| root.join(file).is_file()),
        None
    );
}

#[test]
fn the_frozen_none_list_is_what_it_says() {
    assert_eq!(FROZEN_NONE.len(), 99);
    assert!(FROZEN_NONE.iter().all(|(n, _)| !n.is_empty()));
    let mut names: Vec<_> = FROZEN_NONE.iter().map(|(n, _)| *n).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), FROZEN_NONE.len(), "a name is listed twice");
}

#[test]
fn a_none_row_that_is_new_or_changed_in_value_is_refused_and_a_removed_one_is_not() {
    let frozen: &[(&str, &str)] = &[("A", "1"), ("B", "2")];
    let row = |n: &str, v: &str| (n.to_string(), v.to_string());
    assert!(none_rows_are_frozen(&[row("A", "1"), row("B", "2")], &[], frozen, &[]).is_ok());
    // A row given a class (or deleted) leaves the list shorter.
    assert!(none_rows_are_frozen(&[row("B", "2")], &[], frozen, &[]).is_ok());
    assert!(none_rows_are_frozen(&[], &[], frozen, &[]).is_ok());
    let added = none_rows_are_frozen(&[row("A", "1"), row("C", "3")], &[], frozen, &[]);
    assert!(added.unwrap_err().contains("`C` is a new row"));
    let changed = none_rows_are_frozen(&[row("A", "1.5")], &[], frozen, &[]);
    assert!(changed.unwrap_err().contains("`A` changed from 1 to 1.5"));
    let inline = ["x".to_string()];
    assert!(none_rows_are_frozen(&[], &inline, frozen, &["x", "y"]).is_ok());
    assert!(none_rows_are_frozen(&[], &inline, frozen, &["y"]).is_err());
}

#[test]
fn the_inline_table_is_read_by_name_and_class() {
    let md = "## Constants\n\n| `X` | a | b | c | none | d | e |\n\n## Inline literals\n\nText.\n\n\
              | name | where | value | in s or Hz | class | source | note |\n|---|---|---|---|---|---|---|\n\
              | beat event | chart.rs:1 | x |  | C | derivation | n |\n\
              | drumless | chart.rs | y |  | E (pending hand test) | editorial | n |\n\n## Next\n\n| p | q |\n";
    assert_eq!(
        inline_rows(md),
        [
            ("beat event".to_string(), "C".to_string()),
            ("drumless".to_string(), "E (pending hand test)".to_string())
        ]
    );
}

#[test]
fn a_class_d_row_without_a_protocol_file_that_exists_is_refused() {
    let row = |class: &str, source: &str| Row {
        name: "X".to_string(),
        place: String::new(),
        value: String::new(),
        class: class.to_string(),
        source: source.to_string(),
    };
    let there = |file: &str| file == "P4-SIGNALS.md";
    assert_eq!(
        missing_protocol(&[row("D", "protocol: `P4-SIGNALS.md`, 864 dev")], there),
        None
    );
    assert_eq!(missing_protocol(&[row("C", "derivation")], there), None);
    assert!(
        missing_protocol(&[row("D", "protocol: `P9.md`")], there)
            .unwrap()
            .contains("P9.md")
    );
    assert!(
        missing_protocol(&[row("D", "a sweep")], there)
            .unwrap()
            .contains("names no protocol")
    );
}

/// The classes of the rows, in the order the "Class counts" line gives them: A, B, C, D, E, none.
const CLASSES: [&str; 6] = ["A", "B", "C", "D", "E", "none"];

/// How many rows each class has: those of the tables in scope (the named rows and the inline
/// literals) and those of the "Out of scope" table.
fn class_counts(md: &str) -> ([usize; 6], [usize; 6]) {
    let (mut inside, mut outside) = ([0; 6], [0; 6]);
    let mut out_of_scope = false;
    for line in md.lines() {
        if line.starts_with("## ") {
            out_of_scope = line.starts_with("## Out of scope");
        }
        if !line.starts_with("| `") {
            continue;
        }
        let class = line.split('|').map(str::trim).nth(5).unwrap_or("");
        let word = class.split(" (").next().unwrap_or("");
        let at = CLASSES.iter().position(|c| *c == word).expect("a class");
        if out_of_scope {
            outside[at] += 1;
        } else {
            inside[at] += 1;
        }
    }
    for (_, class) in inline_rows(md) {
        let word = class.split(" (").next().unwrap_or("");
        inside[CLASSES.iter().position(|c| *c == word).expect("a class")] += 1;
    }
    (inside, outside)
}

fn counts_line(counts: [usize; 6]) -> String {
    CLASSES
        .iter()
        .zip(counts)
        .map(|(class, n)| format!("{class} {n}"))
        .collect::<Vec<_>>()
        .join(" / ")
}

#[test]
fn the_class_counts_line_is_the_count_of_the_rows() {
    let md = read("PARAMS.md");
    let (inside, outside) = class_counts(&md);
    for counts in [inside, outside] {
        let want = format!("**{}**", counts_line(counts));
        assert!(
            md.contains(&want),
            "PARAMS.md's \"Class counts\" needs {want} (in scope, then out of scope)"
        );
    }
}

#[test]
fn a_none_row_with_a_note_is_still_a_none_row() {
    let named = [("NEW".to_string(), "1".to_string())];
    // The test reads the class word, so `none (new)` cannot hide from the frozen list.
    assert_eq!(class_word("none (new)"), "none");
    assert!(none_rows_are_frozen(&named, &[], &[], &[]).is_err());
    let md = "## Inline literals\n\n| name | where | value | u | class | source | note |\n|---|---|---|---|---|---|---|\n\
              | lit | a.rs:1 | 2 |  | none (new) | s | n |\n";
    let inline: Vec<String> = inline_rows(md)
        .into_iter()
        .filter(|(_, class)| class_word(class) == "none")
        .map(|(name, _)| name)
        .collect();
    assert_eq!(inline, ["lit"]);
    assert!(none_rows_are_frozen(&[], &inline, &[], &[]).is_err());
}

#[test]
fn an_inline_class_d_row_without_a_protocol_file_that_exists_is_refused() {
    let md = "## Inline literals\n\n| name | where | value | u | class | source | note |\n|---|---|---|---|---|---|---|\n\
              | lit | a.rs:1 | 2 |  | D | a sweep | n |\n\
              | lit2 | a.rs:2 | 3 |  | D (flat) | protocol: `P9.md` | n |\n";
    let rows = inline_full_rows(md);
    assert_eq!(rows.len(), 2);
    let there = |file: &str| file == "P4-SIGNALS.md";
    assert!(
        missing_protocol(&rows[..1], there)
            .unwrap()
            .contains("names no protocol")
    );
    assert!(
        missing_protocol(&rows[1..], there)
            .unwrap()
            .contains("P9.md")
    );
}

// ---- Inline `file:line` cells (design §3.6.6) ----

#[test]
fn audit_covers_every_frozen_id_once() {
    // `P5-PARAMS.md#audit`: one row per frozen ID, its `declared at` and every consumer line
    // holding the symbol.
    let ids: Vec<String> = frozen_pairs().into_iter().map(|(n, _)| n).collect();
    let inline_values: BTreeMap<String, String> = table_rows(&read("PARAMS.md"))
        .into_iter()
        .filter(|r| is_inline(&r.name))
        .map(|r| (r.name, r.value))
        .collect();
    let disk = Disk::here();
    audit_holds(
        &read("P5-PARAMS.md"),
        &ids,
        &effective(),
        &inline_values,
        &disk,
    )
    .unwrap();
}

#[test]
fn inline_file_line_cells_hold_their_values() {
    let md = read("PARAMS.md");
    let mut checked = 0;
    for row in inline_full_rows(&md) {
        let source = |file: &str| read(&format!("src/{file}"));
        if cited_lines(&row.place).is_some() {
            checked += 1;
        }
        if let Err(e) = inline_cell_holds(&row.place, row.value.trim_matches('`'), &source) {
            panic!("inline row {:?}: {e}", row.name);
        }
    }
    assert!(
        checked > 0,
        "no inline row cites a line: the check ran on nothing"
    );
}

#[test]
fn the_inline_cell_checker_refuses_a_wrong_line_a_missing_number_and_an_idle_line() {
    let file = "fn a() {\n    x.clamp(0.0, 1.0);\n    let k = 6.0 * EPS32;\n    y(0.4);\n    z(0.15);\n}\n";
    let src = |_: &str| file.to_string();
    assert!(inline_cell_holds("a.rs:2", "clamp(0.0, 1.0)", &src).is_ok());
    assert!(inline_cell_holds("a.rs:4/:5", "strong 0.4, medium 0.15", &src).is_ok());
    assert!(inline_cell_holds("a.rs:3", "EPS32", &src).is_ok());
    assert!(inline_cell_holds("a.rs:3", "6 time constants", &src).is_ok());
    // The line that moved.
    assert!(inline_cell_holds("a.rs:1", "clamp(0.0, 1.0)", &src).is_err());
    // A number that is on none of the cited lines.
    assert!(inline_cell_holds("a.rs:4", "strong 0.4, medium 0.15", &src).is_err());
    // A cited line that holds none of the value.
    assert!(inline_cell_holds("a.rs:4/:1", "0.4", &src).is_err());
    // An identifier that is not there; a line past the end of the file.
    assert!(inline_cell_holds("a.rs:2", "EPS32", &src).is_err());
    assert!(inline_cell_holds("a.rs:99", "0.4", &src).is_err());
    // A cell with no line number is not checked.
    assert!(inline_cell_holds("a.rs (`f`)", "anything", &src).is_ok());
    assert_eq!(cited_lines("scene/signals.rs:313").unwrap().1, [313]);
    assert_eq!(cited_lines("moments.rs:50/:51").unwrap().1, [50, 51]);
    assert!(cited_lines("chart.rs (`ChartEvent::beat_is_silent`)").is_none());
    assert_eq!(
        literals("(feel - 3) / 4, clamped to 0..1").0,
        [3.0, 4.0, 0.0, 1.0]
    );
    assert_eq!(literals("EPS32 and 1e").1, ["EPS32"]);
}
