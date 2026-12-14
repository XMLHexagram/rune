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

/// The files whose constants the ledger covers.
const SOURCES: [&str; 16] = [
    "back.rs",
    "drum.rs",
    "tempo.rs",
    "sections.rs",
    "streams.rs",
    "front.rs",
    "ndimage.rs",
    "decode.rs",
    "onset_diag.rs",
    "pulse.rs",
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
        let line = line.trim_start();
        if line.starts_with("#[cfg(test)]") {
            break;
        }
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

/// Whether `class` is A, B, C, D, E or none, with a note in brackets after it.
fn is_class(class: &str) -> bool {
    let word = class.split(" (").next().unwrap_or("");
    let note_ok =
        class == word || (class.starts_with(&format!("{word} (")) && class.ends_with(')'));
    ["A", "B", "C", "D", "E", "none"].contains(&word) && note_ok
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
            is_class(&row.class),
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
    assert!(
        !params_md.contains("compat_v1"),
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
    none_is_within(&candidate, &frozen()).unwrap();
    // Phase 5a deletes the unused `MIN_SECONDS` (frozen history keeps its entry): 121 are left.
    assert_eq!(candidate.len(), 121);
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
        md.contains("none 121**"),
        "the counts line of PARAMS.md says none 121"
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

/// The class-D rows Stage 1 and 2 left, whose evidence is a report under `/Volumes/SSD2T2/tmp/stage*`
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
        (LEGACY_D_ROWS.contains(&name) && token.starts_with("/Volumes/SSD2T2/tmp/stage"))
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
    let report = "dev split, `/Volumes/SSD2T2/tmp/stage1-diag/SIM.md` section D";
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
const EXEMPT: [(&str, &[&str]); 7] = [
    ("lib.rs", &[]),
    ("construction.rs", &[]),
    ("chart.rs", &["ANALYZER", "CHART_VERSION"]),
    ("params.rs", &[]),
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
