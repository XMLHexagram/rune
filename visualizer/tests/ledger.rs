//! Keeps `PARAMS.md` in step with the code: every `const` of the analysis-to-signal path and every
//! number of `runtime.toml` has exactly one row there, no row names something that is gone, and
//! every row's `file:line` points at the line that declares it.
//!
//! The sources are scanned line by line, which is enough for the plain declarations they have. A
//! row is a table line whose first cell is a name in backticks.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// The files (under `src/`) whose constants the ledger covers. `scene/moments.rs` does not
/// exist; the moments are in `moments.rs`.
const SOURCES: [&str; 4] = [
    "chart.rs",
    "scene/signals.rs",
    "scene/inputs.rs",
    "moments.rs",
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

/// The `key = value` pairs of the inline table `{ ... }` in `content`, split at the commas that
/// are not inside brackets.
fn table_keys(content: &str) -> Vec<String> {
    let inner = content
        .trim()
        .strip_prefix('{')
        .and_then(|c| c.strip_suffix('}'));
    let Some(inner) = inner else {
        return vec![];
    };
    let (mut keys, mut depth, mut piece) = (vec![], 0, String::new());
    for c in inner.chars() {
        match c {
            '[' | '{' => depth += 1,
            ']' | '}' => depth -= 1,
            _ => {}
        }
        if c == ',' && depth == 0 {
            keys.push(std::mem::take(&mut piece));
        } else {
            piece.push(c);
        }
    }
    keys.push(piece);
    keys.iter()
        .filter_map(|p| p.split_once('=').map(|(k, _)| k.trim().to_string()))
        .collect()
}

/// The rows `runtime.toml` calls for: `target.key` for every key of a `when`, and
/// `target.fallback` for a `fallback`, with the line they are on. A target with several binds is
/// told apart by `@source`.
fn toml_rows(toml: &str) -> BTreeMap<String, usize> {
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
        let quoted = |name: &str| {
            line.strip_prefix(name)
                .and_then(|r| r.trim_start().strip_prefix('='))
                .map(|r| r.trim().trim_matches('"').to_string())
        };
        if let Some(t) = quoted("target") {
            bind.target = t;
        } else if let Some(s) = quoted("source") {
            bind.source = s;
        } else if let Some(r) = line
            .strip_prefix("when")
            .and_then(|r| r.trim_start().strip_prefix('='))
        {
            bind.parts.push(("when", i + 1, r.to_string()));
        } else if let Some(r) = line
            .strip_prefix("fallback")
            .and_then(|r| r.trim_start().strip_prefix('='))
        {
            bind.parts.push(("fallback", i + 1, r.to_string()));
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
            if *kind == "when" {
                for key in table_keys(content) {
                    rows.insert(format!("{id}.{key}"), *line);
                }
            } else {
                rows.insert(format!("{id}.fallback"), *line);
            }
        }
    }
    rows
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
fn every_constant_and_toml_number_has_one_row_and_every_row_something_to_name() {
    // What the code declares: the key of its row, and where.
    let mut declared: BTreeMap<String, String> = BTreeMap::new();
    for file in SOURCES {
        for (name, line) in consts(&read(&format!("src/{file}"))) {
            let old = declared.insert(name.clone(), format!("{file}:{line}"));
            assert!(old.is_none(), "const {name} is declared twice");
        }
    }
    let from_consts = declared.len();
    for (key, line) in toml_rows(&read("runtime.toml")) {
        declared.insert(key, format!("runtime.toml:{line}"));
    }
    assert!(
        from_consts > 50,
        "the scan found only {from_consts} constants"
    );
    assert!(
        declared.len() > from_consts + 20,
        "the scan found too few toml numbers"
    );

    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for (name, place) in rows(&read("PARAMS.md")) {
        *count.entry(name.clone()).or_default() += 1;
        let Some(want) = declared.get(&name) else {
            panic!("PARAMS.md has a row for {name}, which the code does not declare");
        };
        assert_eq!(&place, want, "the place of {name}");
    }
    for name in declared.keys() {
        assert_eq!(
            count.get(name).copied().unwrap_or(0),
            1,
            "{name} needs exactly one row in PARAMS.md"
        );
    }
}
