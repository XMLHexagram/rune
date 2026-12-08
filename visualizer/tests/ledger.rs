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
//! constraints, the inline literals) are not checked.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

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
        from_consts > 150,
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
