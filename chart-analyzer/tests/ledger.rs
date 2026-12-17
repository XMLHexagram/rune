//! Keeps `PARAMS.md` in step with the code. Every `const` of the analysis and every `Params` field
//! has exactly one row there, no row names something that is gone, and for each row:
//!
//! - the `file:line` is the line that declares it;
//! - the value cell is the code's own: the right-hand side of the declaration for a constant (or
//!   `(long)` when it is over 80 characters), `{:?}` of `Params::default()`'s field for a field;
//! - the class is one of A, B, C, D, E or none (E may be followed by a note in brackets).
//!
//! The sources are scanned line by line, which is enough for the plain declarations they have. A
//! row is a table line whose first cell is a name in backticks: a constant by its name (with the
//! file in front, `file.rs::NAME`, where two files have one), a `Params` field as `Params::name`.
//! Other table lines (the inline literals) are not checked for their place and value, but are
//! read for their class: the `none` rows (of both tables) are pinned (see [`FROZEN_NONE`]), and
//! the `D` rows must point at their data or protocol.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use chart_analyzer::Params;

mod p5_ledger;
use p5_ledger::{
    Dest, Disk, Env, Migration, WaveA, WaveB, WaveC, WaveCKind, WaveKind, audit_holds,
    check_wave_c_new_rows_staged, class, compat_v1_file_rows, covers_every_frozen_id_once, delete,
    deletes, dest_of, destinations_hold, effective_migrations, effective_migrations_wave_c,
    effective_migrations_waves, evidence_and_labels_hold, inline_cell_holds, inline_rows,
    is_class_for, is_inline, keep_none, mirrors_hold, none_ratchet_holds, relocate, table_rows,
    wave_a_left_none, wave_a_none_values, wave_a_table_holds, wave_b_table_holds, wave_c_left_none,
    wave_c_table_holds, waves_left_none,
};

/// The files whose constants the ledger covers.
const SOURCES: [&str; 15] = [
    "back.rs",
    "drum.rs",
    "tempo.rs",
    "sections.rs",
    "streams.rs",
    "front.rs",
    "ndimage.rs",
    "decode.rs",
    "onset_diag.rs",
    "loudness.rs",
    "curves.rs",
    "operators.rs",
    "bundle.rs",
    "meter.rs",
    "prior.rs",
];

/// The longest value a row spells out.
const LONG: usize = 80;

fn read(path: &str) -> String {
    let full = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    fs::read_to_string(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()))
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
        // The value: after the first `=`, up to the `;` outside any brackets.
        let mut text = lines[i..].join("\n");
        let eq = text.find('=').expect("a const has a value");
        text = text[eq + 1..].to_string();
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

/// The fields of `struct Params` in `params.rs`, with their line numbers.
fn fields(src: &str) -> Vec<(String, usize)> {
    let mut found = vec![];
    let mut inside = false;
    for (i, line) in src.lines().enumerate() {
        let line = line.trim_start();
        if line.starts_with("pub struct Params {") {
            inside = true;
        } else if inside && line.starts_with('}') {
            break;
        } else if inside
            && let Some(rest) = line.strip_prefix("pub ")
            && let Some((name, _)) = rest.split_once(':')
        {
            found.push((name.to_string(), i + 1));
        }
    }
    found
}

/// `{:?}` of the default `Params`, field by field: the text of each value.
fn default_values() -> BTreeMap<String, String> {
    let text = format!("{:?}", Params::default());
    let inner = text
        .strip_prefix("Params { ")
        .and_then(|t| t.strip_suffix(" }"))
        .expect("the shape of Debug");
    let (mut depth, mut piece, mut pieces) = (0, String::new(), vec![]);
    for c in inner.chars() {
        match c {
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth -= 1,
            _ => {}
        }
        if c == ',' && depth == 0 {
            pieces.push(std::mem::take(&mut piece));
        } else {
            piece.push(c);
        }
    }
    pieces.push(piece);
    pieces
        .iter()
        .map(|p| {
            let (name, value) = p.split_once(':').expect("name: value");
            (name.trim().to_string(), shown(value))
        })
        .collect()
}

/// The cells of a ledger row: the name, `file:line`, value, class (the others are for people).
struct Row {
    name: String,
    place: String,
    value: String,
    class: String,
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
            }
        })
        .collect()
}

/// Whether `class` is A, B, C, D, E or none, with a note in brackets after it, whatever the
/// migration table says of the row (see `is_class_for`: `none (<reason>)` needs the table).
fn is_class(class: &str) -> bool {
    is_class_for(class, None)
}

#[test]
fn every_constant_and_field_has_one_right_row_and_every_row_a_constant_or_field() {
    // What the code declares: the key of its row, and where, and its value.
    let mut per_file: Vec<(String, String, usize, String)> = vec![];
    for file in SOURCES {
        for (name, line, value) in consts(&read(&format!("src/{file}"))) {
            per_file.push((file.to_string(), name, line, value));
        }
    }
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
    let defaults = default_values();
    let field_names = fields(&read("src/params.rs"));
    assert_eq!(field_names.len(), defaults.len(), "every field is in Debug");
    for (name, line) in field_names {
        let value = defaults
            .get(&name)
            .unwrap_or_else(|| panic!("{name} is not in the Debug of Params"))
            .clone();
        declared.insert(
            format!("Params::{name}"),
            Declared {
                place: format!("params.rs:{line}"),
                value,
            },
        );
    }
    assert!(
        declared.len() > 100,
        "the scan found only {}",
        declared.len()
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

/// The frozen mirror of `origin/master` `2527a29d3` that feeds the Semantic Tone feature bank.
/// Its constants are the deployed model's inputs, not parameters of the modern analysis, so they
/// are not in `SOURCES` and `PARAMS.md` has no rows for them (a second copy of every legacy value
/// would read as a tunable). The exemption is explicit: each file says it is frozen, and the
/// parity oracle (`compat_v1_parity`) is what pins it.
const FROZEN_MIRRORS: [&str; 2] = ["compat_v1.rs", "compat_v1/tempo.rs"];

#[test]
fn the_frozen_compat_v1_mirror_is_exempt_and_says_so() {
    let params_md = read("PARAMS.md");
    for file in FROZEN_MIRRORS {
        assert!(
            !SOURCES.contains(&file),
            "{file} is a frozen mirror, not a ledger source"
        );
        let src = read(&format!("src/{file}"));
        let head: String = src.lines().take(12).collect::<Vec<_>>().join("\n");
        assert!(
            head.to_lowercase().contains("frozen"),
            "{file} must say in its header that it is frozen"
        );
    }
    // A label or a test name may say `compat_v1`; a row of the mirror's own file may not.
    assert_eq!(
        compat_v1_file_rows(&table_rows(&params_md)),
        Vec::<String>::new(),
        "PARAMS.md holds the modern analysis' values only; compat_v1 is exempt"
    );
}

/// Every table row of the ledger, named or inline: the name, the value cell, the class and the
/// source cell. (A row has 7 cells; the tables of other shapes, with fewer, are not rows.)
struct Entry {
    name: String,
    value: String,
    class: String,
    source: String,
}

fn entries(md: &str) -> Vec<Entry> {
    md.lines()
        .filter(|l| l.starts_with('|'))
        .filter_map(|l| {
            let cells: Vec<&str> = l.split('|').map(str::trim).collect();
            if cells.len() < 9 || cells[1] == "name" || cells[1].starts_with("---") {
                return None;
            }
            Some(Entry {
                name: cells[1].trim_matches('`').to_string(),
                value: cells[3].trim_matches('`').to_string(),
                class: cells[5].to_string(),
                source: cells[6].to_string(),
            })
        })
        .collect()
}

fn class_word(class: &str) -> &str {
    class.split(" (").next().unwrap_or("")
}

/// The class-`none` rows of `md` as (name, value).
fn none_rows(md: &str) -> BTreeSet<(String, String)> {
    entries(md)
        .into_iter()
        .filter(|e| class_word(&e.class) == "none")
        .map(|e| (e.name, e.value))
        .collect()
}

/// The rows of class `none` at `75f32794a`, the last commit before the viz-arch work: 113 named
/// (constants and `Params` fields) and 9 inline literals, each by name and by value. The ledger
/// may lose a row from this list (a value gets a source) and may never gain one or change a value:
/// every number added after this commit has a class from A to E.
const FROZEN_NONE: [(&str, &str); 122] = [
    ("N", "1024"),
    ("HOP", "220"),
    ("CN", "4096"),
    ("CHOP", "1102"),
    ("EPS", "1e-9"),
    ("EPS32", "1e-9"),
    ("BLOCK", "256"),
    ("PUSH", "8192"),
    ("TIMBRE_BANDS", "24"),
    ("BPM_STEP", "1.0"),
    ("HARMONICS", "3"),
    ("TIMBRE_COEFFS", "12"),
    ("MAX_CONSECUTIVE_DECODE_ERRORS", "16"),
    ("SINC_LEN", "256"),
    ("OVERSAMPLING", "256"),
    ("CHUNK", "4096"),
    ("MIN_SAMPLE_RATE", "1000"),
    ("MAX_SAMPLE_MAGNITUDE", "1.0e12"),
    ("HELD", "2 * CHUNK"),
    ("MIN_SECONDS", "6.0"),
    ("Params::median_size", "17"),
    ("Params::median_bins", "17"),
    ("Params::compression", "1000.0"),
    ("Params::chroma_range", "(80.0, 5000.0)"),
    ("Params::chroma_compression", "100.0"),
    ("Params::timbre_range", "(60.0, 10000.0)"),
    ("Params::timbre_floor", "1e-8"),
    ("Params::loud_floor", "1e-10"),
    (
        "Params::raw_low",
        "FluxBand { lo: 30.0, hi: 160.0, lag: 2 }",
    ),
    (
        "Params::raw_mid",
        "FluxBand { lo: 160.0, hi: 4000.0, lag: 2 }",
    ),
    (
        "Params::raw_high",
        "FluxBand { lo: 5000.0, hi: 11000.0, lag: 2 }",
    ),
    (
        "Params::raw_harmonic",
        "FluxBand { lo: 250.0, hi: 5000.0, lag: 4 }",
    ),
    (
        "Params::band_low",
        "FluxBand { lo: 30.0, hi: 160.0, lag: 2 }",
    ),
    (
        "Params::band_mid",
        "FluxBand { lo: 160.0, hi: 4000.0, lag: 2 }",
    ),
    (
        "Params::band_high",
        "FluxBand { lo: 5000.0, hi: 11000.0, lag: 2 }",
    ),
    ("Params::flux_max_size", "3"),
    ("Params::energy_low_end", "160.0"),
    ("Params::energy_mid_end", "4000.0"),
    ("Params::energy_high_start", "5000.0"),
    ("Params::odf_sigma", "1.0"),
    ("Params::scale_percentile", "98.0"),
    ("Params::odf_ceiling", "1.5"),
    ("Params::local_seconds", "3.0"),
    ("Params::local_floor", "0.1"),
    ("Params::clarity_from", "0.1"),
    ("Params::clarity_range", "0.25"),
    ("Params::min_pulse", "0.3"),
    ("Params::pulse_percentile", "75.0"),
    ("Params::skipped_beat", "1.5"),
    ("Params::half_beat_span", "16"),
    ("Params::half_beat_min", "8"),
    ("Params::bpm_span", "16"),
    ("Params::near_frames", "3"),
    ("Params::meter_min_beats", "16"),
    ("Params::meters", "[(4, 1.0), (3, 0.8)]"),
    ("Params::downbeat_weights", "[1.0, 0.7, -0.7, 0.3]"),
    ("Params::meter_margin", "0.6"),
    ("Params::strength_full", "3.0"),
    ("Params::percussive_sigma", "0.1"),
    ("Params::bright_low_percentile", "5.0"),
    ("Params::bright_high_percentile", "95.0"),
    ("Params::bright_sound", "0.1"),
    ("Params::loud_top_percentile", "99.0"),
    ("Params::loud_floor_percentile", "5.0"),
    ("Params::loud_range_db", "40.0"),
    (
        "Params::multiples",
        "[(0.5, 0.5), (1.0, 1.0), (2.0, 1.0), (3.0, 1.0), (4.0, 1.0)]",
    ),
    ("Params::min_bpm", "50.0"),
    ("Params::max_bpm", "220.0"),
    ("Params::prior_bpm", "140.0"),
    ("Params::tempo_win", "8.0"),
    ("Params::tempo_step", "1.0"),
    ("Params::feel_win", "8.0"),
    ("Params::feel_step", "2.0"),
    ("Params::feel_band", "(0.5, 12.0)"),
    ("Params::feel_fast", "5.8"),
    ("Params::fast_below", "108.0"),
    ("Params::double_tolerance", "0.1"),
    ("Params::tempo_change", "30.0"),
    ("Params::anchor_width", "0.75"),
    ("Params::evidence_floor", "0.001"),
    ("Params::beat_tightness", "100.0"),
    ("Params::loud_weight", "2.0"),
    ("Params::compare_seconds", "10.0"),
    ("Params::min_kernel", "4"),
    ("Params::section_seconds", "8.0"),
    ("Params::min_section_units", "2"),
    ("Params::section_threshold", "0.2"),
    ("Params::seconds_per_section", "12.0"),
    ("Params::snap_confidence", "0.3"),
    ("Params::half_second", "0.5"),
    ("Params::same_section", "0.75"),
    ("Params::phrase_unit", "0.25"),
    ("Params::phrase_kernel", "8"),
    ("Params::phrase_radius", "6"),
    ("Params::phrase_threshold", "0.3"),
    ("Params::phrase_min_loudness", "0.05"),
    ("Params::pick_gaps", "[0.06, 0.06, 0.04, 0.1]"),
    ("Params::pick_delta", "0.12"),
    ("Params::pick_average", "0.25"),
    ("Params::pick_floor", "0.2"),
    ("Params::min_lead", "1.5"),
    ("Params::lead_step", "0.25"),
    ("Params::busy_sigma", "0.7"),
    ("Params::busy_percentile", "95.0"),
    ("Params::busy_ceiling", "1.5"),
    ("Params::share_sigma", "1.0"),
    ("Params::share_power", "0.3"),
    ("Params::share_base", "0.3"),
    ("Params::silence", "0.05"),
    ("Params::min_salience", "0.15"),
    ("Params::takeover_ratio", "1.3"),
    ("Params::takeover_steps", "4"),
    ("Params::lead_sound", "0.1"),
    ("tempo lag window", "4 beats of the slowest tempo"),
    (
        "multiple search half-width",
        "int(0.5 (m - 1)) frames for the multiple m",
    ),
    ("clarity peak half-width", "+-2 frames = 20 ms"),
    ("beat tail", "the last 2 periods"),
    ("spectral flux lag", "2 frames back"),
    ("section smoothing", "uniform filter of 2 units"),
    ("novelty taper", "Gaussian, sigma 0.5 of the half-width"),
    ("pick minimum average window", "3 frames"),
    (
        "HCDF silence guard",
        "ζ = 0` where the L1 norm of the chroma is below `EPS32",
    ),
];

/// Where each stable ID of the frozen `none` rows goes (Phase 5, design section 3.6). At Phase 5a
/// every ID stays `none` for now (`pending`) except `MIN_SECONDS`, which is gone: the first phase
/// that moves a row changes its entry in the same commit as the code and `PARAMS.md`. The frozen
/// list above is history and is never edited. `tests/p5_ledger/mod.rs` has the checks.
const P5_MIGRATION: [Migration; 122] = [
    class("N", "A", "1024", "anchor:P5-SOURCES.md#n"),
    class(
        "HOP",
        "C (contract: compat_v1)",
        "220",
        "test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features",
    ),
    class(
        "CN",
        "C (contract: compat_v1)",
        "4096",
        "test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features",
    ),
    class(
        "CHOP",
        "C (contract: compat_v1)",
        "1102",
        "test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features",
    ),
    class(
        "EPS",
        "C (contract: compat_v1)",
        "1e-9",
        "test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features",
    ),
    class(
        "EPS32",
        "C (contract: compat_v1)",
        "1e-9",
        "test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features",
    ),
    class(
        "BLOCK",
        "C (structural: block_and_push_change_nothing_bit_for_bit)",
        "256",
        "test:block_and_push_change_nothing_bit_for_bit",
    ),
    class(
        "PUSH",
        "C (structural: block_and_push_change_nothing_bit_for_bit)",
        "8192",
        "test:block_and_push_change_nothing_bit_for_bit",
    ),
    class(
        "TIMBRE_BANDS",
        "C (contract: compat_v1)",
        "24",
        "test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features",
    ),
    relocate(
        "BPM_STEP",
        "examples/support/pulse.rs",
        "1.0",
        "doc:examples/support/pulse.rs:26",
    ),
    relocate(
        "HARMONICS",
        "examples/support/pulse.rs",
        "3",
        "doc:examples/support/pulse.rs:29",
    ),
    class(
        "TIMBRE_COEFFS",
        "C (contract: compat_v1)",
        "12",
        "test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features",
    ),
    class(
        "MAX_CONSECUTIVE_DECODE_ERRORS",
        "C (guard: max_consecutive_decode_errors_guard_bounds)",
        "16",
        "anchor:P5-PARAMS.md#guards",
    ),
    class(
        "SINC_LEN",
        "C (contract: compat_v1)",
        "256",
        "test:the_resampler_filter_is_the_one_of_the_frozen_features",
    ),
    class(
        "OVERSAMPLING",
        "C (contract: compat_v1)",
        "256",
        "test:the_resampler_filter_is_the_one_of_the_frozen_features",
    ),
    class(
        "CHUNK",
        "C (contract: compat_v1)",
        "4096",
        "test:chunk_is_not_structural_it_moves_the_bits_of_a_rate_that_is_not_a_whole_ratio",
    ),
    class(
        "MIN_SAMPLE_RATE",
        "C (guard: min_sample_rate_guard_bounds)",
        "1000",
        "anchor:P5-PARAMS.md#guards",
    ),
    class(
        "MAX_SAMPLE_MAGNITUDE",
        "C (guard: max_sample_magnitude_guard_bounds)",
        "1.0e12",
        "anchor:P5-PARAMS.md#guards",
    ),
    class(
        "HELD",
        "C (contract: compat_v1)",
        "2 * CHUNK",
        "test:held_alone_changes_no_sample_bit_for_bit",
    ),
    delete(
        "MIN_SECONDS",
        "6.0",
        "test:no_row_is_class_none_that_was_not_class_none_with_that_value_at_75f32794a",
    ),
    class(
        "Params::median_size",
        "C (policy-frozen: v1_frozen)",
        "17",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::median_bins",
        "C (policy-frozen: v1_frozen)",
        "17",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::compression",
        "C (policy-frozen: v1_frozen)",
        "1000.0",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::chroma_range",
        "C (policy-frozen: v1_frozen)",
        "(80.0, 5000.0)",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::chroma_compression",
        "C (policy-frozen: v1_frozen)",
        "100.0",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::timbre_range",
        "C (policy-frozen: v1_frozen)",
        "(60.0, 10000.0)",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::timbre_floor",
        "C (policy-frozen: v1_frozen)",
        "1e-8",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::loud_floor",
        "C (policy-frozen: v1_frozen)",
        "1e-10",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::raw_low",
        "C (policy-frozen: v1_frozen)",
        "FluxBand { lo: 30.0, hi: 160.0, lag: 2 }",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::raw_mid",
        "C (policy-frozen: v1_frozen)",
        "FluxBand { lo: 160.0, hi: 4000.0, lag: 2 }",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::raw_high",
        "C (policy-frozen: v1_frozen)",
        "FluxBand { lo: 5000.0, hi: 11000.0, lag: 2 }",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::raw_harmonic",
        "C (policy-frozen: v1_frozen)",
        "FluxBand { lo: 250.0, hi: 5000.0, lag: 4 }",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::band_low",
        "C (policy-frozen: v1_frozen)",
        "FluxBand { lo: 30.0, hi: 160.0, lag: 2 }",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::band_mid",
        "C (policy-frozen: v1_frozen)",
        "FluxBand { lo: 160.0, hi: 4000.0, lag: 2 }",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::band_high",
        "C (policy-frozen: v1_frozen)",
        "FluxBand { lo: 5000.0, hi: 11000.0, lag: 2 }",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::flux_max_size",
        "C (policy-frozen: v1_frozen)",
        "3",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::energy_low_end",
        "C (policy-frozen: v1_frozen)",
        "160.0",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::energy_mid_end",
        "C (policy-frozen: v1_frozen)",
        "4000.0",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    class(
        "Params::energy_high_start",
        "C (policy-frozen: v1_frozen)",
        "5000.0",
        "test:policy_frozen_fields_equal_v1_frozen",
    ),
    keep_none(
        "Params::odf_sigma",
        "no truth: drum onsets",
        "1.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::scale_percentile",
        "no truth: drum onsets",
        "98.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::odf_ceiling",
        "no truth: drum onsets",
        "1.5",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::local_seconds",
        "underpowered",
        "3.0",
        "anchor:P5-PARAMS.md#g1",
    ),
    keep_none(
        "Params::local_floor",
        "no response",
        "0.1",
        "anchor:P5-PARAMS.md#g1",
    ),
    keep_none(
        "Params::clarity_from",
        "underpowered",
        "0.1",
        "anchor:P5-PARAMS.md#g8",
    ),
    keep_none(
        "Params::clarity_range",
        "underpowered",
        "0.25",
        "anchor:P5-PARAMS.md#g8",
    ),
    keep_none(
        "Params::min_pulse",
        "swept, unstable: OOF Youden threshold 0.95 in 5/5 folds rejected by the hard drum-beatless gate, 56 drum-tagged tracks drop to beatless",
        "0.3",
        "anchor:P5-PARAMS.md#g9",
    ),
    keep_none(
        "Params::pulse_percentile",
        "underpowered",
        "75.0",
        "anchor:P5-PARAMS.md#g9",
    ),
    keep_none(
        "Params::skipped_beat",
        "no response",
        "1.5",
        "anchor:P5-PARAMS.md#g7",
    ),
    keep_none(
        "Params::half_beat_span",
        "swept, unstable",
        "16",
        "anchor:P5-PARAMS.md#g7",
    ),
    keep_none(
        "Params::half_beat_min",
        "no response",
        "8",
        "anchor:P5-PARAMS.md#g7",
    ),
    keep_none(
        "Params::bpm_span",
        "no response",
        "16",
        "anchor:P5-PARAMS.md#g5",
    ),
    class(
        "Params::near_frames",
        "D (plateau)",
        "3",
        "anchor:P5-PARAMS.md#g7",
    ),
    keep_none(
        "Params::meter_min_beats",
        "no response",
        "16",
        "anchor:P5-PARAMS.md#g10",
    ),
    keep_none(
        "Params::meters",
        "underpowered",
        "[(4, 1.0), (3, 0.8)]",
        "anchor:P5-PARAMS.md#g10",
    ),
    keep_none(
        "Params::downbeat_weights",
        "underpowered",
        "[1.0, 0.7, -0.7, 0.3]",
        "anchor:P5-PARAMS.md#g10",
    ),
    keep_none(
        "Params::meter_margin",
        "underpowered",
        "0.6",
        "anchor:P5-PARAMS.md#g11",
    ),
    keep_none(
        "Params::strength_full",
        "no truth: beat strength",
        "3.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    class(
        "Params::percussive_sigma",
        "E (pending hand test)",
        "0.1",
        "anchor:P5-PARAMS.md#e-trace",
    ),
    class(
        "Params::bright_low_percentile",
        "E (pending hand test)",
        "5.0",
        "anchor:P5-PARAMS.md#e-trace",
    ),
    class(
        "Params::bright_high_percentile",
        "E (pending hand test)",
        "95.0",
        "anchor:P5-PARAMS.md#e-trace",
    ),
    class(
        "Params::bright_sound",
        "E (pending hand test)",
        "0.1",
        "anchor:P5-PARAMS.md#e-trace",
    ),
    keep_none(
        "Params::loud_top_percentile",
        "no truth: silence",
        "99.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::loud_floor_percentile",
        "no truth: silence",
        "5.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::loud_range_db",
        "no truth: silence",
        "40.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::multiples",
        "underpowered",
        "[(0.5, 0.5), (1.0, 1.0), (2.0, 1.0), (3.0, 1.0), (4.0, 1.0)]",
        "anchor:P5-PARAMS.md#g5",
    ),
    keep_none(
        "Params::min_bpm",
        "no response",
        "50.0",
        "anchor:P5-PARAMS.md#g2",
    ),
    keep_none(
        "Params::max_bpm",
        "no response",
        "220.0",
        "anchor:P5-PARAMS.md#g2",
    ),
    keep_none(
        "Params::prior_bpm",
        "underpowered",
        "140.0",
        "anchor:P5-PARAMS.md#g3",
    ),
    keep_none(
        "Params::tempo_win",
        "underpowered",
        "8.0",
        "anchor:P5-PARAMS.md#g4",
    ),
    keep_none(
        "Params::tempo_step",
        "no response",
        "1.0",
        "anchor:P5-PARAMS.md#g4",
    ),
    keep_none(
        "Params::feel_win",
        "no response",
        "8.0",
        "anchor:P5-PARAMS.md#g6",
    ),
    keep_none(
        "Params::feel_step",
        "no response",
        "2.0",
        "anchor:P5-PARAMS.md#g6",
    ),
    keep_none(
        "Params::feel_band",
        "underpowered",
        "(0.5, 12.0)",
        "anchor:P5-PARAMS.md#g6",
    ),
    keep_none(
        "Params::feel_fast",
        "underpowered",
        "5.8",
        "anchor:P5-PARAMS.md#g3",
    ),
    keep_none(
        "Params::fast_below",
        "no response",
        "108.0",
        "anchor:P5-PARAMS.md#g3",
    ),
    keep_none(
        "Params::double_tolerance",
        "no response",
        "0.1",
        "anchor:P5-PARAMS.md#g5",
    ),
    keep_none(
        "Params::tempo_change",
        "no response",
        "30.0",
        "anchor:P5-PARAMS.md#g5",
    ),
    keep_none(
        "Params::anchor_width",
        "no response",
        "0.75",
        "anchor:P5-PARAMS.md#g5",
    ),
    keep_none(
        "Params::evidence_floor",
        "no response",
        "0.001",
        "anchor:P5-PARAMS.md#g5",
    ),
    keep_none(
        "Params::beat_tightness",
        "swept, unstable",
        "100.0",
        "anchor:P5-PARAMS.md#g7",
    ),
    keep_none(
        "Params::loud_weight",
        "no truth: sections",
        "2.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::compare_seconds",
        "no truth: sections",
        "10.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::min_kernel",
        "no truth: sections",
        "4",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::section_seconds",
        "no truth: sections",
        "8.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::min_section_units",
        "no truth: sections",
        "2",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::section_threshold",
        "no truth: sections",
        "0.2",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::seconds_per_section",
        "no truth: sections",
        "12.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::snap_confidence",
        "no truth: sections",
        "0.3",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::half_second",
        "no truth: sections",
        "0.5",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::same_section",
        "no truth: sections",
        "0.75",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::phrase_unit",
        "no truth: sections",
        "0.25",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::phrase_kernel",
        "no truth: sections",
        "8",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::phrase_radius",
        "no truth: sections",
        "6",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::phrase_threshold",
        "no truth: sections",
        "0.3",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::phrase_min_loudness",
        "no truth: sections",
        "0.05",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::pick_gaps",
        "no truth: drum onsets",
        "[0.06, 0.06, 0.04, 0.1]",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::pick_delta",
        "no truth: drum onsets",
        "0.12",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::pick_average",
        "no truth: drum onsets",
        "0.25",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::pick_floor",
        "no truth: drum onsets",
        "0.2",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::min_lead",
        "no truth: lead stream",
        "1.5",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::lead_step",
        "no truth: lead stream",
        "0.25",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::busy_sigma",
        "no truth: lead stream",
        "0.7",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::busy_percentile",
        "no truth: lead stream",
        "95.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::busy_ceiling",
        "no truth: lead stream",
        "1.5",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::share_sigma",
        "no truth: lead stream",
        "1.0",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::share_power",
        "no truth: lead stream",
        "0.3",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::share_base",
        "no truth: lead stream",
        "0.3",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::silence",
        "no truth: silence",
        "0.05",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::min_salience",
        "no truth: lead stream",
        "0.15",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::takeover_ratio",
        "no truth: lead stream",
        "1.3",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::takeover_steps",
        "no truth: lead stream",
        "4",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "Params::lead_sound",
        "no truth: lead stream",
        "0.1",
        "anchor:P5-PARAMS.md#residual",
    ),
    keep_none(
        "tempo lag window",
        "no response",
        "4 beats of the slowest tempo",
        "anchor:P5-PARAMS.md#g4",
    )
    .at("tempo.rs:`acf_lags`"),
    keep_none(
        "multiple search half-width",
        "no response",
        "int(0.5 (m - 1)) frames for the multiple m",
        "anchor:P5-PARAMS.md#g5",
    )
    .at("tempo.rs:`tempo_scores`"),
    class(
        "clarity peak half-width",
        "D (plateau)",
        "+-2 frames = 20 ms",
        "anchor:P5-PARAMS.md#g8",
    )
    .at("tempo.rs:`tempo_diag_with_prior`"),
    class(
        "beat tail",
        "D (plateau)",
        "the last 2 periods",
        "anchor:P5-PARAMS.md#g7",
    )
    .at("tempo.rs:`dp_beats`"),
    class(
        "spectral flux lag",
        "C (contract: compat_v1)",
        "2 frames back",
        "test:push_spectral_flux_compares_a_frame_with_the_one_two_before",
    )
    .at("front.rs:`push_spectral_flux`"),
    keep_none(
        "section smoothing",
        "no truth: sections",
        "uniform filter of 2 units",
        "anchor:P5-PARAMS.md#residual",
    )
    .at("sections.rs:`smooth`"),
    class(
        "novelty taper",
        "B",
        "Gaussian, sigma 0.5 of the half-width",
        "anchor:P5-SOURCES.md#novelty-taper",
    )
    .at("sections.rs:`novelty`"),
    keep_none(
        "pick minimum average window",
        "no truth: drum onsets",
        "3 frames",
        "anchor:P5-PARAMS.md#residual",
    )
    .at("streams.rs:`pick`"),
    keep_none(
        "HCDF silence guard",
        "no truth: silence",
        "ζ = 0` where the L1 norm of the chroma is below `EPS32",
        "anchor:P5-PARAMS.md#residual",
    )
    .at("operators.rs:`tonal_centroid`"),
];

/// The rows of the other crate: with these, 224 stable IDs in all.
const VISUALIZER_IDS: usize = 102;
const TOTAL_IDS: usize = 224;

/// The IDs whose value the shared `compat_v1` code reads (`C (contract: compat_v1)`).
const CONTRACT_COMPAT: [&str; 12] = [
    "HOP",
    "CN",
    "CHOP",
    "TIMBRE_BANDS",
    "TIMBRE_COEFFS",
    "SINC_LEN",
    "OVERSAMPLING",
    "EPS",
    "EPS32",
    "spectral flux lag",
    "CHUNK",
    "HELD",
];

/// The files `compat_v1::Extractor` builds on.
const COMPAT_FILES: [&str; 5] = [
    "compat_v1.rs",
    "front.rs",
    "decode.rs",
    "ndimage.rs",
    "np.rs",
];

/// The 18 front fields of `Params::default()` that are `C (policy-frozen: v1_frozen)`: they reach
/// the Semantic Tone model only through the literal `Params::v1_frozen()`.
const POLICY_FROZEN: [&str; 18] = [
    "median_size",
    "median_bins",
    "compression",
    "chroma_range",
    "chroma_compression",
    "timbre_range",
    "timbre_floor",
    "loud_floor",
    "raw_low",
    "raw_mid",
    "raw_high",
    "band_low",
    "band_mid",
    "band_high",
    "flux_max_size",
    "energy_low_end",
    "energy_mid_end",
    "energy_high_start",
];

/// The moves of Wave A (TASK-4.39) after Phase 5: new evidence, dedups and declared value changes,
/// each with its pinning test and commit. `FROZEN_NONE` and `P5_MIGRATION` stay as they are.
const WAVE_A: [WaveA; 3] = [
    WaveA {
        id: "Params::double_tolerance",
        kind: WaveKind::Dedup,
        dest: Dest::Delete,
        value: "",
        // The octave lag is tied to both `min_bpm` and `max_bpm`; the schema takes one parent
        // field, and `min_bpm` is the one recorded.
        parent: "Params::min_bpm",
        evidence: "test:an_octave_is_a_lag_the_search_has_within_half_a_frame_of_min_bpm_and_max_bpm",
        // The commit at which the deleted row was last alive.
        commit: "bac2fbeff",
    },
    WaveA {
        id: "Params::half_beat_min",
        kind: WaveKind::Dedup,
        dest: Dest::Delete,
        value: "",
        parent: "Params::half_beat_span",
        evidence: "test:the_half_beat_check_needs_more_than_half_a_span_of_beats",
        // The commit at which the deleted row was last alive.
        commit: "06f7cda91",
    },
    WaveA {
        id: "Params::skipped_beat",
        kind: WaveKind::NewEvidence,
        dest: Dest::Class(
            "C (derivation: the nearest whole number of periods, 1.5 is the edge between one beat and two)",
        ),
        value: "1.5",
        parent: "",
        evidence: "test:skipped_beat_is_the_edge_between_one_beat_and_two;test:find_beats_puts_a_beat_back_only_over_one_and_a_half_periods",
        // The commit the move is laid on (its parent): a commit cannot name itself.
        commit: "8b5b7c50a",
    },
];

/// The moves of Wave B (TASK-4.39): a `C (policy-frozen: v1_frozen)` field that the pre-registered
/// protocol of `P5-PARAMS.md#wave-b` gives a fitted default, so that it becomes `D (fit)`. Empty
/// until Wave B B2 fills it; a Wave B move never reduces `none`.
const WAVE_B: [WaveB; 1] = [WaveB {
    id: "Params::raw_harmonic",
    from: "C (policy-frozen: v1_frozen)",
    dest: Dest::Class("D (fit)"),
    value: "FluxBand { lo: 250.0, hi: 5000.0, lag: 1 }",
    evidence: "anchor:P5-PARAMS.md#wave-b-raw_harmonic;test:wave_b_default_raw_harmonic_is_the_fit_and_v1_frozen_is_unchanged",
    // The commit that makes the move: `Params::default().raw_harmonic.lag` goes from 4 to 1.
    commit: "05b108e31",
}];

/// The moves of Wave C (TASK-4.39), the rest of `none`: new evidence, structural deletes, mirrors
/// and new rows, each with its test and commit (rules W-C1 to W-C5 of `tests/p5_ledger/mod.rs`).
/// Empty at C0. A row is added in the same commit as the code, `PARAMS.md`,
/// `P5-PARAMS.md#wc-*` and `NONE_CEILING_CA`.
const WAVE_C: [WaveC; 16] = [
    // C1a (bytes-identical on the 864 dev tracks). The commit each move is laid on is its parent:
    // a commit cannot name itself.
    WaveC {
        id: "Params::min_kernel",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class(
            "C (derivation: Foote's kernel has a unit either side of its centre, so a kernel is at least one unit)",
        ),
        value: "1",
        parent: "",
        evidence: "test:a_kernel_and_a_section_are_at_least_one_unit;anchor:P5-PARAMS.md#wc-c1a",
        commit: "b35c79c93",
    },
    WaveC {
        id: "Params::min_section_units",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class("C (derivation: a section is at least one unit)"),
        value: "1",
        parent: "",
        evidence: "test:a_kernel_and_a_section_are_at_least_one_unit;anchor:P5-PARAMS.md#wc-c1a",
        commit: "b35c79c93",
    },
    WaveC {
        id: "tempo lag window",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class("C (derivation: the furthest lag the readers read)"),
        value: "the furthest lag read: 2 lag_max + 2, or round(m lag_max) + 0.5 (m - 1)",
        parent: "",
        evidence: "test:the_default_window_holds_every_read_and_a_window_of_the_reach_reads_the_same;anchor:P5-PARAMS.md#wc-c1a",
        commit: "b35c79c93",
    },
    WaveC {
        id: "pick minimum average window",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class(
            "C (derivation: a mean centred on a frame has a frame either side, 2 * 1 + 1)",
        ),
        value: "3 frames",
        parent: "",
        evidence: "test:the_minimum_average_window_is_a_centred_mean_and_pick_never_meets_it;anchor:P5-PARAMS.md#wc-c1a",
        commit: "b35c79c93",
    },
    // C1c (pre-registered behaviour change, `P5-PARAMS.md#wc-c1c`): what is sound is what the K-weighted gate says (`voiced`).
    WaveC {
        id: "Params::phrase_min_loudness",
        kind: WaveCKind::StructuralDelete {
            mechanism_test: "a_phrase_starts_only_where_the_song_has_sound",
        },
        dest: Dest::Delete,
        value: "",
        parent: "",
        evidence: "test:a_phrase_starts_only_where_the_song_has_sound;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    WaveC {
        id: "Params::silence",
        kind: WaveCKind::StructuralDelete {
            mechanism_test: "nothing_leads_where_the_song_has_no_sound",
        },
        dest: Dest::Delete,
        value: "",
        parent: "",
        evidence: "test:nothing_leads_where_the_song_has_no_sound;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    WaveC {
        id: "Params::lead_sound",
        kind: WaveCKind::StructuralDelete {
            mechanism_test: "nothing_leads_where_the_song_has_no_sound",
        },
        dest: Dest::Delete,
        value: "",
        parent: "",
        evidence: "test:nothing_leads_where_the_song_has_no_sound;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    WaveC {
        id: "Params::share_power",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class(
            "C (derivation: the sone scale, where a level 10 phon higher is twice as loud, so loudness goes as energy to the power log10 2)",
        ),
        value: "0.30103",
        parent: "",
        evidence: "test:the_share_power_is_the_sone_exponent;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    WaveC {
        id: "HCDF silence guard",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class("C (guard: the_absolute_gate_decides_silence_before_the_epsilon_guard)"),
        value: "ζ = 0` where the L1 norm of the chroma is below `EPS32",
        parent: "",
        evidence: "test:the_absolute_gate_decides_silence_before_the_epsilon_guard;anchor:P5-PARAMS.md#guards;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    WaveC {
        id: "MOMENTARY_S",
        kind: WaveCKind::NewRow,
        dest: Dest::Class("A"),
        value: "0.4",
        parent: "",
        evidence: "anchor:P5-SOURCES.md#momentary_s;standard:EBU Tech 3341 2.2;test:conformance_the_momentary_window_is_four_tenths_of_a_second_to_a_frame;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    WaveC {
        id: "S_WEIGHTING_S",
        kind: WaveCKind::NewRow,
        dest: Dest::Class(
            "C (derivation: the S time weighting is an exponential average of time constant 1 s (IEC 61672-1); the clause is not read)",
        ),
        value: "1.0",
        parent: "",
        evidence: "test:the_s_weighting_falls_at_4_point_3_db_per_second;anchor:P5-PARAMS.md#wc-c1c",
        commit: "c0ae77750",
    },
    // C1d (annotation-only normalisation, `P5-PARAMS.md#wc-c1d`).
    WaveC {
        id: "Params::seconds_per_section",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class("D (normalisation)"),
        value: "20.0345",
        parent: "",
        evidence: "test:the_annotation_normalised_rows_are_the_committed_estimates;anchor:P5-PARAMS.md#wc-c1d;aux:AUX_ANNOT_SHA256",
        commit: "43120a3da",
    },
    WaveC {
        id: "Params::half_second",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class("D (normalisation)"),
        value: "0.508",
        parent: "",
        evidence: "test:the_annotation_normalised_rows_are_the_committed_estimates;anchor:P5-PARAMS.md#wc-c1d;aux:AUX_ANNOT_SHA256",
        commit: "43120a3da",
    },
    // C2a (`P5-PARAMS.md#wc-c2a`): the beat strength is the probability of sound at the beat. The commit each
    // move is laid on is its parent (CP3).
    WaveC {
        id: "Params::strength_full",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class("D (fit)"),
        value: "1.2137",
        parent: "",
        evidence: "test:the_beat_strength_is_the_committed_logistic_fit;anchor:P5-PARAMS.md#wc-c2a;aux:AUX_MANIFEST_SHA256",
        commit: "5cbd1de8c",
    },
    WaveC {
        id: "Params::strength_slope",
        kind: WaveCKind::NewRow,
        dest: Dest::Class("D (fit)"),
        value: "3.1334",
        parent: "",
        evidence: "test:the_beat_strength_is_the_committed_logistic_fit;anchor:P5-PARAMS.md#wc-c2a;aux:AUX_MANIFEST_SHA256",
        commit: "5cbd1de8c",
    },
    // C2b's S4 (`downbeat_weights` as a conditional-logit fit and `meter_margin` deleted) was rolled back at C3
    // (`P5-PARAMS.md#wc-c3`): both rows are `none` again, so neither is a Wave C move.
    // C2f (pre-registered, `P5-PARAMS.md#wc-c2f`): the section and phrase rows were scored on the Slakh constructed proxy;
    // only `phrase_unit` is a plateau (its value kept), the other nine did not move and stay `none`.
    WaveC {
        id: "Params::phrase_unit",
        kind: WaveCKind::NewEvidence,
        dest: Dest::Class("D (constructed proxy)"),
        value: "0.25",
        parent: "",
        evidence: "test:the_section_and_phrase_fit_moved_nothing_and_only_phrase_unit_is_a_plateau;anchor:P5-PARAMS.md#wc-c2f;aux:AUX_MANIFEST_SHA256;proxy:constructed",
        commit: "fc28e3fa7",
    },
];

/// Rows of class `none` in `PARAMS.md` when Wave C starts (C0), 122 less the Phase 5 moves and
/// the Wave A moves.
const NONE_START_CA: usize = 71;

/// The `none` rows `PARAMS.md` has now. It equals `NONE_START_CA` less the Wave C rows that leave
/// `none`: a test holds both sides as an equation, so this number, the table and the ledger move
/// together or the test fails. It only goes down.
const NONE_CEILING_CA: usize = 58;

/// Whether a mirror's target must not be `none` (W-C3): set at C3, the frozen final check.
const WAVE_C_FINAL: bool = true;

/// The P5 table with the Wave A and Wave B moves laid over it: where the Wave C moves start from.
fn effective_before_wave_c() -> Vec<Migration> {
    effective_migrations_waves(&P5_MIGRATION, &WAVE_A, &WAVE_B)
}

/// The P5 table with the Wave A, Wave B and Wave C moves laid over it: what the code and
/// `PARAMS.md` are held to.
fn effective() -> Vec<Migration> {
    effective_migrations_wave_c(&effective_before_wave_c(), &WAVE_C)
}

/// The P5 table with the Wave A moves only: where the Wave B moves start from.
fn effective_after_wave_a() -> Vec<Migration> {
    effective_migrations(&P5_MIGRATION, &WAVE_A)
}

fn frozen_pairs() -> Vec<(String, String)> {
    FROZEN_NONE
        .iter()
        .map(|&(n, v)| (n.to_string(), v.to_string()))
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
        contract_compat: &CONTRACT_COMPAT,
        policy_frozen: &POLICY_FROZEN,
        compat_files: &COMPAT_FILES,
    }
}

#[test]
fn migration_covers_every_frozen_id_once() {
    covers_every_frozen_id_once(&P5_MIGRATION, &frozen_pairs()).unwrap();
    assert_eq!(P5_MIGRATION.len(), 122);
    // 122 here and 102 in the visualizer are the 224 rows of class none of Phase 5.
    assert_eq!(P5_MIGRATION.len() + VISUALIZER_IDS, TOTAL_IDS);
    // An entry that has left `pending` carries evidence (and the others do not): the checks of
    // `tests/p5_ledger/mod.rs` hold each one against the code and `PARAMS.md`.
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
}

#[test]
fn wave_a_moves_are_declared_and_evidenced() {
    let disk = Disk::here();
    wave_a_table_holds(&WAVE_A, &P5_MIGRATION, &env(&disk)).unwrap();
}

#[test]
fn wave_b_moves_are_declared_and_evidenced() {
    let disk = Disk::here();
    wave_b_table_holds(&WAVE_B, &effective_after_wave_a(), &env(&disk)).unwrap();
}

#[test]
fn wave_c_moves_are_declared_and_evidenced() {
    let disk = Disk::here();
    let before = effective_before_wave_c();
    wave_c_table_holds(&WAVE_C, &before, &env(&disk), WAVE_C_FINAL).unwrap();
    check_wave_c_new_rows_staged(&WAVE_C, &before, &FROZEN_NONE, &env(&disk), WAVE_C_FINAL)
        .unwrap();
}

#[test]
fn class_brackets_name_evidence_that_exists() {
    let disk = Disk::here();
    evidence_and_labels_hold(&effective(), &env(&disk)).unwrap();
}

#[test]
fn mirrors_are_defined_as_their_target() {
    let disk = Disk::here();
    // The analyzer has no mirror at 5a; the visualizer's `METER_MIN`, `METER_MAX` and `CUE_LOCKED`
    // are (their entries are checked there). The check runs on whatever the table holds.
    let n = mirrors_hold(&effective(), &env(&disk)).unwrap();
    assert_eq!(
        n,
        effective()
            .iter()
            .filter(|m| matches!(m.dest, Dest::Class(l) if l.starts_with("C (mirror:")))
            .count()
    );
}

#[test]
fn audit_covers_every_frozen_id_once() {
    // `P5-PARAMS.md#audit`: one row per frozen ID, its `declared at` and every consumer line
    // holding the symbol.
    let ids: Vec<String> = FROZEN_NONE.iter().map(|&(n, _)| n.to_string()).collect();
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
    // The inline rows of this ledger cite a function (`tempo.rs:`window_acfs``), not a line, so
    // the checker runs only on a cell that does cite one (`file.rs:123`).
    let md = read("PARAMS.md");
    for row in inline_rows(&md) {
        let source = |file: &str| {
            if file.starts_with("examples/") {
                read(file)
            } else {
                read(&format!("src/{file}"))
            }
        };
        if let Err(e) = inline_cell_holds(&row.place, &row.value, &source) {
            panic!("inline row {:?}: {e}", row.name);
        }
    }
}

/// The values of the 18 policy-frozen front fields are the ones `Params::v1_frozen()` writes out,
/// bit for bit: `compat_v1` builds its front end with `v1_frozen()`, so a default that moved would
/// no longer be the model's input but would stay under this class.
trait SameBits {
    fn same_bits(&self, other: &Self) -> bool;
}
impl SameBits for usize {
    fn same_bits(&self, other: &Self) -> bool {
        self == other
    }
}
impl SameBits for f32 {
    fn same_bits(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}
impl SameBits for f64 {
    fn same_bits(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}
impl SameBits for (f64, f64) {
    fn same_bits(&self, other: &Self) -> bool {
        self.0.same_bits(&other.0) && self.1.same_bits(&other.1)
    }
}
impl SameBits for chart_analyzer::params::FluxBand {
    fn same_bits(&self, other: &Self) -> bool {
        self.lo.same_bits(&other.lo) && self.hi.same_bits(&other.hi) && self.lag == other.lag
    }
}

#[test]
fn policy_frozen_fields_equal_v1_frozen() {
    let (default, frozen) = (Params::default(), Params::v1_frozen());
    let mut checked: Vec<&str> = vec![];
    macro_rules! same {
        ($($field:ident),* $(,)?) => {$(
            assert!(
                default.$field.same_bits(&frozen.$field),
                "Params::default().{0} is {1:?}, Params::v1_frozen().{0} is {2:?}",
                stringify!($field),
                default.$field,
                frozen.$field
            );
            checked.push(stringify!($field));
        )*};
    }
    same!(
        median_size,
        median_bins,
        compression,
        chroma_range,
        chroma_compression,
        timbre_range,
        timbre_floor,
        loud_floor,
        raw_low,
        raw_mid,
        raw_high,
        band_low,
        band_mid,
        band_high,
        flux_max_size,
        energy_low_end,
        energy_mid_end,
        energy_high_start,
    );
    assert_eq!(checked, POLICY_FROZEN, "the checked fields are the list");
}

/// Wave B: `raw_harmonic.lag` is the fitted 1 in `Params::default()` (the chart path), and the
/// literal `Params::v1_frozen()` keeps the 4 the Semantic Tone model was trained on.
#[test]
fn wave_b_default_raw_harmonic_is_the_fit_and_v1_frozen_is_unchanged() {
    let (default, frozen) = (Params::default(), Params::v1_frozen());
    assert_eq!(default.raw_harmonic.lag, 1, "the fitted default");
    assert_eq!(frozen.raw_harmonic.lag, 4, "the v1_frozen literal");
    // Only the lag moves: the band edges stay the same in both.
    assert!(default.raw_harmonic.lo.same_bits(&frozen.raw_harmonic.lo));
    assert!(default.raw_harmonic.hi.same_bits(&frozen.raw_harmonic.hi));
}

/// Whether `candidate` adds nothing to `frozen`: every `none` row is a frozen one, by name and by
/// value. A row that was dropped or lost its `none` is fine.
fn none_is_within(
    candidate: &BTreeSet<(String, String)>,
    frozen: &BTreeSet<(String, String)>,
) -> Result<(), String> {
    let added: Vec<String> = candidate
        .difference(frozen)
        .map(|(n, v)| format!("{n} = {v}"))
        .collect();
    if added.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "rows of class none that are not in the frozen list (new, or their value changed): {added:?}"
        ))
    }
}

fn frozen() -> BTreeSet<(String, String)> {
    FROZEN_NONE
        .iter()
        .map(|&(n, v)| (n.to_string(), v.to_string()))
        .collect()
}

#[test]
fn the_frozen_none_list_is_the_122_rows_of_75f32794a() {
    let f = frozen();
    assert_eq!(f.len(), 122, "names are unique");
    let named = f.iter().filter(|(n, _)| !n.contains(' ')).count();
    // The named ones are constants and `Params::` fields; the inline literals have spaces in their
    // names.
    assert_eq!((named, f.len() - named), (113, 9));
}

#[test]
fn no_row_is_class_none_that_was_not_class_none_with_that_value_at_75f32794a() {
    let md = read("PARAMS.md");
    let candidate = none_rows(&md);
    // A Wave A value change is a declared exception; nothing else may be new.
    let mut allowed = frozen();
    allowed.extend(wave_a_none_values(&WAVE_A));
    none_is_within(&candidate, &allowed).unwrap();
    // The rows of class `none` left are the 122 less the entries that moved (`delete`,
    // `relocate`, `class(...)`): a `keep-none(reason)` row is still class `none`.
    let moved = P5_MIGRATION
        .iter()
        .filter(|m| !matches!(m.dest, Dest::KeepNone(_)))
        .count();
    assert!(moved >= deletes(&P5_MIGRATION));
    let left_a = wave_a_left_none(&WAVE_A);
    // Wave B moves `C` rows to `D`: it adds nothing to the rows that leave `none`.
    assert_eq!(waves_left_none(&[], &WAVE_B, &P5_MIGRATION), 0);
    assert_eq!(waves_left_none(&WAVE_A, &WAVE_B, &P5_MIGRATION), left_a);
    let left = left_a + wave_c_left_none(&WAVE_C);
    assert_eq!(candidate.len(), 122 - moved - left);
    assert!(
        !candidate.iter().any(|(n, _)| n == "MIN_SECONDS"),
        "MIN_SECONDS is deleted"
    );
    let src = read("src/back.rs");
    assert!(
        !src.contains("MIN_SECONDS"),
        "the constant is gone from back.rs"
    );
    assert!(
        md.contains(&format!("none {}**", 122 - moved - left)),
        "the counts line of PARAMS.md says none {}",
        122 - moved - left
    );
}

#[test]
fn the_none_rows_are_the_ceiling_and_the_ceiling_is_the_start_less_wave_c() {
    // An equation, not `<=`: the number here, the rows of `PARAMS.md` and the Wave C table move in
    // one commit or the test fails (`none_ratchet_holds` has the synthetic cases).
    let md = read("PARAMS.md");
    none_ratchet_holds(
        "chart-analyzer",
        none_rows(&md).len(),
        NONE_CEILING_CA,
        NONE_START_CA,
        wave_c_left_none(&WAVE_C),
    )
    .unwrap();
    assert!(
        md.contains(&format!("none {NONE_CEILING_CA}**")),
        "the counts line of PARAMS.md says none {NONE_CEILING_CA}"
    );
}

fn set(rows: &[(&str, &str)]) -> BTreeSet<(String, String)> {
    rows.iter()
        .map(|&(n, v)| (n.to_string(), v.to_string()))
        .collect()
}

#[test]
fn the_none_check_passes_unchanged_and_removed_and_fails_added_and_changed() {
    let frozen = set(&[("A", "1"), ("B", "2"), ("c d", "3")]);
    assert!(none_is_within(&frozen, &frozen).is_ok(), "unchanged");
    assert!(
        none_is_within(&set(&[("A", "1"), ("c d", "3")]), &frozen).is_ok(),
        "one row left"
    );
    assert!(none_is_within(&set(&[]), &frozen).is_ok(), "all left");
    let added = set(&[("A", "1"), ("B", "2"), ("c d", "3"), ("NEW", "4")]);
    let e = none_is_within(&added, &frozen).expect_err("a new none row");
    assert!(e.contains("NEW"), "{e}");
    let changed = set(&[("A", "1"), ("B", "9"), ("c d", "3")]);
    let e = none_is_within(&changed, &frozen).expect_err("a none row with another value");
    assert!(e.contains("B = 9"), "{e}");
    // The rows are read from the table text the same way: a new row of class none is seen.
    let md = "| `X` | `x.rs:1` | `1` | u | none | none (note) | n |\n\
              | made up | here | `2` | u | none | none | n |\n\
              | `Y` | `x.rs:2` | `3` | u | C | derivation | n |\n";
    assert_eq!(none_rows(md), set(&[("X", "1"), ("made up", "2")]));
}

/// The class-D rows Stage 1 and 2 left, whose evidence is a report under `$RUNE_SCRATCH/stage*`
/// (a scratch disk, not in the repository). Their paths are taken as written; a new class-D row
/// has no such leave: its source names a link or a file that exists.
const LEGACY_D_ROWS: [&str; 5] = [
    "MEASURE_BAND",
    "Params::drum_a",
    "Params::drum_b",
    "Params::drum_stream",
    "Params::drum_window",
];

const DATA_EXTENSIONS: [&str; 6] = [".md", ".json", ".jsonl", ".csv", ".txt", ".tsv"];

/// A link: `http` or `https`, then a host of at least one dot and no empty label.
fn is_link(token: &str) -> bool {
    let Some(rest) = token
        .strip_prefix("https://")
        .or_else(|| token.strip_prefix("http://"))
    else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    host.contains('.') && host.split('.').all(|label| !label.is_empty())
}

/// A file that is in the repository (relative to this crate or to the repository root).
fn is_repository_file(token: &str) -> bool {
    // `join` of an absolute path is that path: a repository file is named relative to it.
    if token.starts_with('/') {
        return false;
    }
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = crate_dir.parent().unwrap_or(crate_dir);
    [crate_dir, root]
        .iter()
        .any(|base| base.join(token).is_file())
}

/// Whether the source cell of class-D row `name` names its data or protocol: a link, or a file
/// of the repository (`LEGACY_D_ROWS` also have their scratch-disk reports).
fn has_protocol_reference(name: &str, source: &str) -> bool {
    let spaced: String = source
        .chars()
        .map(|c| if "`,;()\"'<>[]".contains(c) { ' ' } else { c })
        .collect();
    spaced.split_whitespace().any(|word| {
        let token = word.trim_end_matches(['.', ':']);
        if is_link(token) {
            return true;
        }
        let lower = token.to_lowercase();
        if !DATA_EXTENSIONS.iter().any(|e| lower.ends_with(e)) {
            return false;
        }
        (LEGACY_D_ROWS.contains(&name) && token.starts_with("$RUNE_SCRATCH/stage"))
            || is_repository_file(token)
    })
}

#[test]
fn every_class_d_row_names_its_data_or_protocol() {
    let rows = entries(&read("PARAMS.md"));
    let d: Vec<_> = rows
        .iter()
        .filter(|e| class_word(&e.class) == "D")
        .collect();
    assert!(!d.is_empty(), "the ledger has class-D rows");
    for e in d {
        assert!(
            has_protocol_reference(&e.name, &e.source),
            "{} is class D and its source cell has no link or repository file of its data or protocol",
            e.name
        );
    }
}

#[test]
fn the_legacy_class_d_rows_are_the_rows_there_are() {
    let rows = entries(&read("PARAMS.md"));
    for name in LEGACY_D_ROWS {
        let row = rows
            .iter()
            .find(|e| e.name == name)
            .unwrap_or_else(|| panic!("{name} has no row"));
        assert_eq!(class_word(&row.class), "D", "{name}");
    }
}

#[test]
fn the_protocol_reference_check_sees_what_is_there() {
    let new = "Params::new_field";
    // A link with a host.
    assert!(has_protocol_reference(
        new,
        "see https://example.org/protocol"
    ));
    assert!(has_protocol_reference(new, "see (https://example.org)."));
    // A file of the repository, named with or without its folder.
    assert!(has_protocol_reference(new, "dev split, `PARAMS.md` row 3"));
    assert!(has_protocol_reference(new, "see chart-analyzer/PARAMS.md."));
    // What is not a reference: nothing, a link with no host, a file that is not there.
    assert!(!has_protocol_reference(new, ""));
    assert!(!has_protocol_reference(new, "missing.md"));
    assert!(!has_protocol_reference(new, "https://"));
    assert!(!has_protocol_reference(new, "https:///path.md"));
    assert!(!has_protocol_reference(new, "https://localhost/x"));
    assert!(!has_protocol_reference(new, "see http://a..b/c"));
    assert!(!has_protocol_reference(new, "swept on dev"));
    // A scratch-disk report is the leave of the legacy rows only.
    let report = "dev split, `$RUNE_SCRATCH/stage1-diag/SIM.md` section D";
    assert!(has_protocol_reference("MEASURE_BAND", report));
    assert!(!has_protocol_reference(new, report));
}

/// The sources that hold no ledger constants, and the constants each is allowed to declare
/// (named here, so that a new one is a decision made in this file): the modules of types and
/// entry points, the whole-array mirror of the front end that only the tests compile, the
/// diagnostics (`diag.rs`: names of bands and the width of a region of its report, nothing the
/// analysis reads), the file of `Params` itself, whose fields have rows of their own, and `np.rs`,
/// a port of numpy's own routines (its `BLOCK` is numpy's pairwise-sum block size, a local
/// constant of the port, which the numbers must match to the last bit).
const EXEMPT: [(&str, &[&str]); 15] = [
    ("lib.rs", &[]),
    ("construction.rs", &[]),
    ("chart.rs", &["ANALYZER", "CHART_VERSION"]),
    // `SILENCE` (Wave A) is the default of `Params::silence`, which has the row, exported so that
    // the visualizer reads the same number: a name for the value of a row, not a row of its own.
    // `DEFAULT_WINDOW` (Wave A) is the shared default of `tempo_win` and `feel_win`: a name for
    // the value of two rows, which keep their own rows and their own override.
    ("params.rs", &["SILENCE", "DEFAULT_WINDOW"]),
    ("np.rs", &["BLOCK"]),
    (
        "front_whole.rs",
        &[
            "MEDIAN_SIZE",
            "COMPRESSION",
            "CHROMA_RANGE",
            "CHROMA_COMPRESSION",
            "TIMBRE_RANGE",
            "TIMBRE_FLOOR",
            "LOUD_FLOOR",
        ],
    ),
    ("diag.rs", &["BANDS", "REGION"]),
    // The test-only counters of the guards (`P5-PARAMS.md#guards`): no constants.
    ("probe.rs", &[]),
    // The override cells of the inline literals for the Phase 5c sweeps (`sweep-literals`, off in
    // every shipped build): the defaults stay at their call sites in `tempo.rs`; no constants.
    ("sweep.rs", &["NAMES", "UNSET"]),
    // The lane-parallel kernels (Wave A, `simd` feature): bit for bit the scalar code, with sizes
    // that are the 17 of the median's window (`median_size`, `median_bins`: policy-frozen) and a
    // version of the kernel set for cache keys. They carry no parameter of their own.
    ("simd.rs", &["W", "R", "KERNEL_VERSION"]),
    // `meter_tree` (upstream PR #1071): a diagnostic analysis for `examples/meter_tree` only. The
    // playback chart never runs it (`Chart.meter_tree` stays `None`, held by the test
    // `the_default_analysis_runs_no_meter_tree`), so its values reach no shipped output and have
    // no rows here; making it a source of the chart needs its rows first.
    (
        "meter_tree/mod.rs",
        &["DEFAULT_SWITCH_PENALTY", "DEFAULT_SHIFTING_BASELINE"],
    ),
    (
        "meter_tree/meter.rs",
        &["FREE", "SHIFTING", "MIN_SPAN", "AUDIBLE", "MODELS"],
    ),
    (
        "meter_tree/pulse.rs",
        &[
            "HOP",
            "FIRST",
            "LAST",
            "PERIODS",
            "LAGS",
            "CLEAR",
            "MIN_BPM",
            "MAX_BPM",
            "FEEL_FAST",
        ],
    ),
    ("meter_tree/form.rs", &["BEAT_GROUP_MAX"]),
    ("meter_tree/timeline.rs", &[]),
];

/// Every `.rs` file under `dir`, as a path relative to `src`.
fn rust_files(dir: &Path, root: &Path, out: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, root, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(
                path.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
}

#[test]
fn every_source_file_is_a_ledger_source_a_frozen_mirror_or_exempt_with_its_constants_named() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![];
    rust_files(&root, &root, &mut files);
    assert!(files.len() > 15, "the scan found {files:?}");
    for file in &files {
        let covered = SOURCES.contains(&file.as_str()) || FROZEN_MIRRORS.contains(&file.as_str());
        let exempt = EXEMPT.iter().find(|(f, _)| f == file);
        assert!(
            covered ^ exempt.is_some(),
            "{file} must be in exactly one of SOURCES, FROZEN_MIRRORS and EXEMPT"
        );
        if let Some((_, allowed)) = exempt {
            for (name, ..) in consts(&read(&format!("src/{file}"))) {
                assert!(
                    allowed.contains(&name.as_str()),
                    "{file} declares {name}, which has no row (add the file to SOURCES, or the \
                     name to EXEMPT with a reason)"
                );
            }
        }
    }
    // Nothing listed is gone.
    for file in SOURCES
        .iter()
        .chain(&FROZEN_MIRRORS)
        .chain(EXEMPT.iter().map(|(f, _)| f))
    {
        assert!(
            files.iter().any(|f| f == file),
            "{file} is listed and does not exist"
        );
    }
}
