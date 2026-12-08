//! Keeps `PARAMS.md` in step with the code: every `const` of the analysis and every `Params`
//! field has exactly one row there, no row names something that is gone, and every row's
//! `file:line` points at the line that declares it.
//!
//! The sources are scanned line by line, which is enough for the plain declarations they have.
//! A row is a table line whose first cell is a name in backticks: a constant by its name, a
//! `Params` field as `Params::name`. Other table lines (the inline literals) are not checked.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// The files whose constants the ledger covers.
const SOURCES: [&str; 5] = [
    "back.rs",
    "tempo.rs",
    "sections.rs",
    "streams.rs",
    "front.rs",
];

fn read(path: &str) -> String {
    let full = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    fs::read_to_string(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()))
}

/// The names of the `const` items outside the test module of `src`, with their line numbers
/// (from 1).
fn consts(src: &str) -> Vec<(String, usize)> {
    let mut found = vec![];
    for (i, line) in src.lines().enumerate() {
        let line = line.trim_start();
        if line.starts_with("#[cfg(test)]") {
            break;
        }
        let rest = line
            .strip_prefix("pub(crate) ")
            .or_else(|| line.strip_prefix("pub "))
            .unwrap_or(line);
        if let Some(rest) = rest.strip_prefix("const ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            found.push((name, i + 1));
        }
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

/// The rows of the ledger: the name in backticks, and the `file:line` of the second cell.
fn rows(md: &str) -> Vec<(String, String)> {
    md.lines()
        .filter(|l| l.starts_with("| `"))
        .map(|l| {
            let cells: Vec<&str> = l.split('|').map(str::trim).collect();
            (
                cells[1].trim_matches('`').to_string(),
                cells[2].trim_matches('`').to_string(),
            )
        })
        .collect()
}

#[test]
fn every_constant_and_field_has_one_row_and_every_row_a_constant_or_field() {
    // What the code declares: the key of its row, and where.
    let mut declared: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for file in SOURCES {
        let path = format!("src/{file}");
        for (name, line) in consts(&read(&path)) {
            let old = declared.insert(name.clone(), (path.clone(), line));
            assert!(old.is_none(), "const {name} is declared twice");
        }
    }
    for (name, line) in fields(&read("src/params.rs")) {
        declared.insert(
            format!("Params::{name}"),
            ("src/params.rs".to_string(), line),
        );
    }
    assert!(
        declared.len() > 100,
        "the scan found only {}",
        declared.len()
    );

    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    let ledger = read("PARAMS.md");
    for (name, place) in rows(&ledger) {
        *count.entry(name.clone()).or_default() += 1;
        let Some((path, line)) = declared.get(&name) else {
            panic!("PARAMS.md has a row for {name}, which the code does not declare");
        };
        assert_eq!(
            place,
            format!("{path}:{line}").replace("src/", ""),
            "the place of {name}"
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
