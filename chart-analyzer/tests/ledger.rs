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
//! Other table lines (the inline literals) are not checked.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use chart_analyzer::Params;

/// The files whose constants the ledger covers.
const SOURCES: [&str; 12] = [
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
