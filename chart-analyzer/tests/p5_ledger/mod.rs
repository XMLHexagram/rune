//! The Phase 5 migration machinery of the parameter ledgers (design `phase5-design.md` section 3.6),
//! shared by `chart-analyzer/tests/ledger.rs` and `visualizer/tests/ledger.rs` (the visualizer
//! includes this file by path, so the two crates cannot drift apart).
//!
//! The frozen history (`FROZEN_NONE`, `FROZEN_NONE_INLINE`) is never edited. Beside it each crate
//! has a `P5_MIGRATION` table: one entry per stable ID of the frozen rows, with exactly one
//! destination, the value expected, and the evidence for it. At Phase 5a every ID is
//! `keep-none("pending")` except the deleted `MIN_SECONDS`. The checks here make a later move of a
//! row (to a class, out of `src`, or into the bin) answer to the code, not to words:
//!
//! 1. every frozen ID is in the table once ([`covers_every_frozen_id_once`]);
//! 2. a `class` or `keep-none` ID has a `PARAMS.md` row with that class (or reason) and value;
//! 3. a `delete` ID's symbol is gone from `src`, and its row from `PARAMS.md`;
//! 4. a `relocate` ID's symbol is at the new path and gone from `src`;
//! 5. the evidence resolves: a named test is a real `#[test] fn` in code (not a comment) whose
//!    body names the symbol (for an inline row: its function or underlying constant, and the
//!    `file:line` cell holds); an anchor is a heading whose section is not empty;
//! 6. an inline `file:line` cell holds its value ([`inline_cell_holds`]);
//! 7. only a row whose file cell is `compat_v1.rs` (or `compat_v1/...`) is refused, so a class
//!    label or a test name may say `compat_v1` ([`compat_v1_file_rows`]);
//! 8. `none (<reason>)` is a class only for an ID whose destination is `keep-none` with that
//!    reason, and a bare `C` is refused for an ID that migrates to a `C (...)` label
//!    ([`is_class_for`]).

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

// ---- The table ----

/// Where an ID goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dest {
    /// Stays class `none`, with the reason (`pending` until the phase decides).
    KeepNone(&'static str),
    /// Gets this class label, e.g. `C (contract: compat_v1)`.
    Class(&'static str),
    /// The symbol and its row are gone.
    Delete,
    /// The symbol moves out of `src` to this path (relative to the repository root).
    Relocate(&'static str),
}

/// One ID of the frozen `none` rows.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub id: &'static str,
    pub dest: Dest,
    /// The value as the frozen list has it (`""`: no value to check).
    pub value: &'static str,
    /// `pending`, or `;`-separated `test:NAME`, `anchor:FILE#slug`, `commit:HASH`, `doc:PATH:LINE`.
    pub evidence: &'static str,
}

pub const PENDING: &str = "pending";

pub const fn pending(id: &'static str, value: &'static str) -> Migration {
    Migration {
        id,
        dest: Dest::KeepNone(PENDING),
        value,
        evidence: PENDING,
    }
}

pub const fn keep_none(
    id: &'static str,
    reason: &'static str,
    value: &'static str,
    evidence: &'static str,
) -> Migration {
    Migration {
        id,
        dest: Dest::KeepNone(reason),
        value,
        evidence,
    }
}

pub const fn class(
    id: &'static str,
    label: &'static str,
    value: &'static str,
    evidence: &'static str,
) -> Migration {
    Migration {
        id,
        dest: Dest::Class(label),
        value,
        evidence,
    }
}

pub const fn delete(id: &'static str, value: &'static str, evidence: &'static str) -> Migration {
    Migration {
        id,
        dest: Dest::Delete,
        value,
        evidence,
    }
}

pub const fn relocate(
    id: &'static str,
    path: &'static str,
    value: &'static str,
    evidence: &'static str,
) -> Migration {
    Migration {
        id,
        dest: Dest::Relocate(path),
        value,
        evidence,
    }
}

pub fn dest_of(table: &[Migration], id: &str) -> Option<Dest> {
    table.iter().find(|m| m.id == id).map(|m| m.dest)
}

pub fn deletes(table: &[Migration]) -> usize {
    table.iter().filter(|m| m.dest == Dest::Delete).count()
}

/// An inline row has a prose name (spaces), a named one is a constant, `Params::field` or a
/// `runtime.toml` key.
pub fn is_inline(id: &str) -> bool {
    id.contains(' ')
}

/// The identifier a named ID stands for: `Params::x` is `x`, `scene/audio.rs::BANDS` is `BANDS`.
pub fn symbol(id: &str) -> &str {
    id.rsplit("::").next().unwrap_or(id)
}

// ---- Reading the repository ----

/// The text the checks read: the crate's sources, its tests, and any file by path.
pub trait Files {
    /// A file by path, relative to the crate directory or to the repository root.
    fn read(&self, path: &str) -> Option<String>;
    /// Every `.rs` file of `src/` as (`src/...`, text).
    fn src(&self) -> Vec<(String, String)>;
    /// Every `.rs` file of `src/` and `tests/` as (path, text): where a `#[test] fn` can be.
    fn code(&self) -> Vec<(String, String)>;
}

/// The crate that includes this module, on disk.
pub struct Disk {
    pub crate_dir: PathBuf,
    pub root: PathBuf,
}

impl Disk {
    pub fn here() -> Disk {
        let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let root = crate_dir.parent().unwrap_or(&crate_dir).to_path_buf();
        Disk { crate_dir, root }
    }

    fn walk(&self, sub: &str) -> Vec<(String, String)> {
        let mut out = vec![];
        let start = self.crate_dir.join(sub);
        fn go(dir: &Path, crate_dir: &Path, out: &mut Vec<(String, String)>) {
            let Ok(read) = fs::read_dir(dir) else { return };
            let mut paths: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
            paths.sort();
            for path in paths {
                if path.is_dir() {
                    go(&path, crate_dir, out);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && let Ok(text) = fs::read_to_string(&path)
                {
                    let rel = path.strip_prefix(crate_dir).unwrap_or(&path);
                    out.push((rel.to_string_lossy().replace('\\', "/"), text));
                }
            }
        }
        go(&start, &self.crate_dir, &mut out);
        out
    }
}

impl Files for Disk {
    fn read(&self, path: &str) -> Option<String> {
        [&self.crate_dir, &self.root]
            .iter()
            .find_map(|base| fs::read_to_string(base.join(path)).ok())
    }
    fn src(&self) -> Vec<(String, String)> {
        self.walk("src")
    }
    fn code(&self) -> Vec<(String, String)> {
        let mut all = self.walk("src");
        all.extend(self.walk("tests"));
        all
    }
}

/// Files held in memory, for the synthetic tables of the tests below.
pub struct Mem(pub BTreeMap<String, String>);

impl Mem {
    pub fn new(files: &[(&str, &str)]) -> Mem {
        Mem(files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect())
    }
}

impl Files for Mem {
    fn read(&self, path: &str) -> Option<String> {
        self.0.get(path).cloned()
    }
    fn src(&self) -> Vec<(String, String)> {
        self.0
            .iter()
            .filter(|(p, _)| p.starts_with("src/") && p.ends_with(".rs"))
            .map(|(p, t)| (p.clone(), t.clone()))
            .collect()
    }
    fn code(&self) -> Vec<(String, String)> {
        self.0
            .iter()
            .filter(|(p, _)| p.ends_with(".rs"))
            .map(|(p, t)| (p.clone(), t.clone()))
            .collect()
    }
}

// ---- Rows of PARAMS.md ----

/// The cells of a ledger row, named or inline.
#[derive(Debug, Clone)]
pub struct Cells {
    pub name: String,
    pub place: String,
    pub value: String,
    pub class: String,
    pub source: String,
}

/// A cell that is one code span is its text, else the cell as it is.
fn unwrap_ticks(cell: &str) -> String {
    if cell.len() >= 2
        && cell.starts_with('`')
        && cell.ends_with('`')
        && !cell[1..cell.len() - 1].contains('`')
    {
        cell[1..cell.len() - 1].to_string()
    } else {
        cell.to_string()
    }
}

/// Every row of every 7-cell table of `md` (the constants, fields, toml keys and inline
/// literals): the tables of other shapes have fewer cells.
pub fn table_rows(md: &str) -> Vec<Cells> {
    md.lines()
        .filter(|l| l.starts_with('|'))
        .filter_map(|l| {
            let cells: Vec<&str> = l.split('|').map(str::trim).collect();
            if cells.len() < 9 || cells[1] == "name" || cells[1].starts_with("---") {
                return None;
            }
            Some(Cells {
                name: cells[1].trim_matches('`').to_string(),
                place: unwrap_ticks(cells[2]),
                value: cells[3].trim_matches('`').to_string(),
                class: cells[5].to_string(),
                source: cells[6].to_string(),
            })
        })
        .collect()
}

fn row_of<'a>(rows: &'a [Cells], id: &str) -> Result<Option<&'a Cells>, String> {
    let mut found = rows.iter().filter(|r| r.name == id);
    let first = found.next();
    if found.next().is_some() {
        return Err(format!("{id} has more than one row"));
    }
    Ok(first)
}

// ---- Identifiers, numbers, comments ----

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// The byte offsets where `sym` stands as a whole identifier.
pub fn ident_at(text: &str, sym: &str) -> Vec<usize> {
    let mut out = vec![];
    if sym.is_empty() {
        return out;
    }
    let b = text.as_bytes();
    let mut from = 0;
    while let Some(p) = text[from..].find(sym) {
        let at = from + p;
        let end = at + sym.len();
        let before_ok = at == 0 || !is_ident_byte(b[at - 1]);
        let after_ok = end >= b.len() || !is_ident_byte(b[end]);
        if before_ok && after_ok {
            out.push(at);
        }
        from = at + 1;
        while from < text.len() && !text.is_char_boundary(from) {
            from += 1;
        }
    }
    out
}

pub fn has_ident(text: &str, sym: &str) -> bool {
    !ident_at(text, sym).is_empty()
}

/// Whether `text` names the ID: a dotted `runtime.toml` key as written, any other by its symbol.
fn names_id(text: &str, id: &str) -> bool {
    if id.contains('.') && !id.contains("::") {
        text.contains(id)
    } else {
        has_ident(text, symbol(id))
    }
}

/// `text` twice, the same length: once with the comments blanked (strings kept), once with the
/// comments and the insides of strings and characters blanked too (for finding `fn` and braces).
fn scan(text: &str) -> (String, String) {
    let b = text.as_bytes();
    let n = b.len();
    let mut clean = b.to_vec();
    let mut mask = b.to_vec();
    fn blank(v: &mut [u8], from: usize, to: usize) {
        for byte in v.iter_mut().take(to).skip(from) {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    let mut i = 0;
    while i < n {
        let c = b[i];
        if c == b'/' && i + 1 < n && b[i + 1] == b'/' {
            let end = text[i..].find('\n').map_or(n, |p| i + p);
            blank(&mut clean, i, end);
            blank(&mut mask, i, end);
            i = end;
        } else if c == b'/' && i + 1 < n && b[i + 1] == b'*' {
            let (mut depth, mut j) = (1, i + 2);
            while j < n && depth > 0 {
                if b[j] == b'/' && j + 1 < n && b[j + 1] == b'*' {
                    depth += 1;
                    j += 2;
                } else if b[j] == b'*' && j + 1 < n && b[j + 1] == b'/' {
                    depth -= 1;
                    j += 2;
                } else {
                    j += 1;
                }
            }
            blank(&mut clean, i, j);
            blank(&mut mask, i, j);
            i = j;
        } else if (c == b'r' || (c == b'b' && i + 1 < n && b[i + 1] == b'r'))
            && (i == 0 || !is_ident_byte(b[i - 1]))
            && let Some((hashes, open)) = raw_open(b, i)
        {
            let close: Vec<u8> = std::iter::once(b'"')
                .chain(std::iter::repeat_n(b'#', hashes))
                .collect();
            let end = text[open..]
                .find(std::str::from_utf8(&close).unwrap())
                .map_or(n, |p| open + p);
            blank(&mut mask, open, end);
            i = (end + close.len()).min(n);
        } else if c == b'"' {
            let mut j = i + 1;
            while j < n && b[j] != b'"' {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            let j = j.min(n);
            blank(&mut mask, i + 1, j);
            i = (j + 1).min(n);
        } else if c == b'\'' {
            // A character literal, or a lifetime (which has no closing quote).
            let close = if i + 1 < n && b[i + 1] == b'\\' {
                text[i + 2..].find('\'').map(|p| i + 2 + p)
            } else if i + 1 < n && b[i + 1] >= 0x80 {
                text[i + 1..]
                    .find('\'')
                    .map(|p| i + 1 + p)
                    .filter(|&p| p <= i + 5)
            } else if i + 2 < n && b[i + 2] == b'\'' {
                Some(i + 2)
            } else {
                None
            };
            if let Some(close) = close {
                blank(&mut mask, i + 1, close);
                i = close + 1;
            } else {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    (
        String::from_utf8(clean).expect("comments blanked whole"),
        String::from_utf8(mask).expect("strings blanked whole"),
    )
}

/// `r"`, `r#"`, `br#"`: the number of hashes and where the text starts.
fn raw_open(b: &[u8], i: usize) -> Option<(usize, usize)> {
    let mut j = i + if b[i] == b'b' { 2 } else { 1 };
    let mut hashes = 0;
    while j < b.len() && b[j] == b'#' {
        hashes += 1;
        j += 1;
    }
    (j < b.len() && b[j] == b'"').then_some((hashes, j + 1))
}

/// The body of the `#[test] fn name` of a file of code, with its comments blanked.
fn test_body(text: &str, name: &str) -> Result<String, bool> {
    let (clean, mask) = scan(text);
    let mut saw_plain_fn = false;
    for at in ident_at(&mask, name) {
        let before = mask[..at].trim_end();
        if !before.ends_with("fn") || !is_ident_boundary_before(before, "fn") {
            continue;
        }
        let fn_at = before.len() - 2;
        let rest = mask[at + name.len()..].trim_start();
        if !(rest.starts_with('(') || rest.starts_with('<')) {
            continue;
        }
        let head = &mask[..fn_at];
        let start = head.rfind([';', '{', '}']).map_or(0, |p| p + 1);
        if !head[start..].contains("#[test]") {
            saw_plain_fn = true;
            continue;
        }
        let open = mask[at..].find('{').map(|p| at + p).ok_or(false)?;
        let (mut depth, mut end) = (0i32, None);
        for (k, ch) in mask[open..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(open + k);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end.ok_or(false)?;
        return Ok(clean[open + 1..end].to_string());
    }
    Err(saw_plain_fn)
}

fn is_ident_boundary_before(text: &str, word: &str) -> bool {
    let at = text.len() - word.len();
    at == 0 || !is_ident_byte(text.as_bytes()[at - 1])
}

/// The body of the `#[test] fn name` somewhere in the crate's code.
pub fn find_test(files: &dyn Files, name: &str) -> Result<String, String> {
    let mut plain = false;
    for (_, text) in files.code() {
        match test_body(&text, name) {
            Ok(body) => return Ok(body),
            Err(p) => plain |= p,
        }
    }
    Err(if plain {
        format!("`fn {name}` is not a #[test]")
    } else {
        format!("no #[test] fn {name} in code (a comment does not count)")
    })
}

// ---- Markdown anchors ----

/// The anchor GitHub gives a heading: lower case, spaces to hyphens, punctuation dropped.
pub fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

/// The text under the heading whose anchor is `anchor`, up to the next heading of its level or
/// above; an error when there is no such heading or nothing is under it.
pub fn section(md: &str, anchor: &str) -> Result<String, String> {
    let mut fenced = false;
    let mut level = None::<usize>;
    let mut body = String::new();
    for line in md.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        let hashes = line.chars().take_while(|c| *c == '#').count();
        let heading = !fenced && hashes > 0 && line[hashes..].starts_with(' ');
        match level {
            None if heading && slug(&line[hashes..]) == anchor => level = Some(hashes),
            Some(l) if heading && hashes <= l => break,
            Some(_) => {
                body.push_str(line);
                body.push('\n');
            }
            None => {}
        }
    }
    if level.is_none() {
        return Err(format!("no heading with the anchor #{anchor}"));
    }
    if body.trim().is_empty() {
        return Err(format!("the section #{anchor} is empty"));
    }
    Ok(body)
}

// ---- Inline `file:line` cells (design 3.6.6) ----

/// The numbers and the constant-like identifiers (`EPS32`: upper case, a letter first, at least
/// three characters) that a piece of text names. Digits inside an identifier or a word are not
/// numbers; `0..1` is the numbers 0 and 1.
pub fn literals(text: &str) -> (Vec<f64>, Vec<String>) {
    let chars: Vec<char> = text.chars().collect();
    let (mut numbers, mut idents) = (vec![], vec![]);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let constant_like = word.len() >= 3
                && word.starts_with(|c: char| c.is_ascii_uppercase())
                && word
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
            if constant_like {
                idents.push(word);
            }
        } else if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
                i += 1;
            }
            if i + 1 < chars.len() && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
                    i += 1;
                }
            }
            let word: String = chars[start..i].iter().filter(|c| **c != '_').collect();
            if let Ok(n) = word.parse::<f64>() {
                numbers.push(n);
            }
        } else {
            i += 1;
        }
    }
    (numbers, idents)
}

/// The `(file, lines)` a `where` cell cites: `moments.rs:50/:51` is `("moments.rs", [50, 51])`.
/// A cell with no line number (a function name, a bare file) cites none: `None`.
pub fn cited_lines(place: &str) -> Option<(String, Vec<usize>)> {
    let place = place.trim().trim_matches('`');
    let colon = place
        .char_indices()
        .find(|(i, c)| *c == ':' && place[i + 1..].starts_with(|d: char| d.is_ascii_digit()))?
        .0;
    let lines: Vec<usize> = place[colon..]
        .split('/')
        .map(|part| part.trim_start_matches(':').parse::<usize>())
        .collect::<Result<_, _>>()
        .ok()?;
    Some((place[..colon].to_string(), lines))
}

/// Whether the value cell of an inline row holds at the lines its `where` cell cites: every
/// number and identifier of the value cell is on one of the cited lines, and every cited line
/// holds at least one of them. `source` gives the text of a file (under `src/`). A cell that
/// cites no line is not checked.
pub fn inline_cell_holds(
    place: &str,
    value: &str,
    source: &dyn Fn(&str) -> String,
) -> Result<(), String> {
    let Some((file, cited)) = cited_lines(place) else {
        return Ok(());
    };
    let text = source(&file);
    let all: Vec<&str> = text.lines().collect();
    let (numbers, idents) = literals(value);
    if numbers.is_empty() && idents.is_empty() {
        return Err(format!(
            "{place}: the value cell {value:?} names no number to check"
        ));
    }
    let mut seen_numbers: Vec<f64> = vec![];
    let mut seen_idents: Vec<String> = vec![];
    for &n in &cited {
        let line = n
            .checked_sub(1)
            .and_then(|i| all.get(i))
            .ok_or_else(|| format!("{place}: {file} has no line {n}"))?;
        let (line_numbers, line_idents) = literals(line);
        let holds_one = numbers.iter().any(|v| line_numbers.contains(v))
            || idents.iter().any(|v| line_idents.contains(v));
        if !holds_one {
            return Err(format!(
                "{place}: line {n} of {file} holds none of the value {value:?}: {}",
                line.trim()
            ));
        }
        seen_numbers.extend(line_numbers);
        seen_idents.extend(line_idents);
    }
    for v in &numbers {
        if !seen_numbers.contains(v) {
            return Err(format!(
                "{place}: the number {v} of {value:?} is on none of the cited lines"
            ));
        }
    }
    for v in &idents {
        if !seen_idents.contains(v) {
            return Err(format!(
                "{place}: {v} of {value:?} is on none of the cited lines"
            ));
        }
    }
    Ok(())
}

/// The `fn` a line of a source is in: the last `fn name` at or above it.
pub fn enclosing_fn(text: &str, line: usize) -> Option<String> {
    let (_, mask) = scan(text);
    mask.lines()
        .take(line)
        .collect::<Vec<_>>()
        .iter()
        .rev()
        .find_map(|l| {
            let at = ident_at(l, "fn").into_iter().next()?;
            let name: String = l[at + 2..]
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            (!name.is_empty()).then_some(name)
        })
}

/// What an inline row's test must name: the function its cell cites (in backticks, or the one the
/// cited line is in) and the constants its value cell names.
fn inline_symbols(row: &Cells, files: &dyn Files) -> Vec<String> {
    let mut out = vec![];
    if let Some(open) = row.place.find(':').and_then(|c| row.place[c..].find('`')) {
        let from = row.place.find(':').unwrap_or(0) + open + 1;
        let name: String = row.place[from..]
            .chars()
            .take_while(|c| *c != '`')
            .collect();
        out.push(name.rsplit("::").next().unwrap_or("").to_string());
    }
    if let Some((file, lines)) = cited_lines(&row.place)
        && let Some(text) = files.read(&format!("src/{file}"))
    {
        out.extend(lines.iter().filter_map(|&n| enclosing_fn(&text, n)));
    }
    out.extend(literals(&row.value).1);
    out.retain(|s| !s.is_empty());
    out
}

// ---- Rule 7: `compat_v1` in a file cell ----

/// The rows whose file cell is `compat_v1.rs` or `compat_v1/...`: the frozen mirror has no rows.
/// A label or a test name that says `compat_v1` is not a row of the mirror.
pub fn compat_v1_file_rows(rows: &[Cells]) -> Vec<String> {
    rows.iter()
        .filter(|r| {
            let file = r.place.split(':').next().unwrap_or("").trim();
            let file = file.strip_prefix("src/").unwrap_or(file);
            file == "compat_v1.rs" || file.starts_with("compat_v1/")
        })
        .map(|r| r.name.clone())
        .collect()
}

// ---- Rule 8: the class labels ----

const WORDS: [&str; 6] = ["A", "B", "C", "D", "E", "none"];

/// The labels of the new classes that stand alone, and the words that start a bracketed note.
const FIXED_LABELS: [&str; 8] = [
    "C (contract: compat_v1)",
    "C (contract: scene API)",
    "C (policy-frozen: v1_frozen)",
    "D (fit)",
    "D (fit: incumbent confirmed)",
    "D (plateau)",
    "D (normalisation)",
    "E (pending hand test)",
];

const C_KINDS: [&str; 7] = [
    "contract:",
    "policy-frozen:",
    "structural:",
    "guard:",
    "derivation:",
    "routing:",
    "mirror:",
];

fn split_label(class: &str) -> (&str, Option<&str>) {
    match class.split_once(" (") {
        Some((word, rest)) => (word, rest.strip_suffix(')')),
        None => (class, None),
    }
}

/// Whether `label` is a label of the new classes: one of the fixed ones, or a `C (structural: T)`,
/// `C (guard: T)`, `C (derivation: ...)`, `C (routing: ...)` or `C (mirror: PATH)` with its
/// argument. A bare `C` is not.
pub fn new_label_ok(label: &str) -> Result<(), String> {
    if FIXED_LABELS.contains(&label) {
        return Ok(());
    }
    let (word, note) = split_label(label);
    match (word, note) {
        ("C", None) => Err("a bare C is refused for a migrated row".to_string()),
        ("C", Some(n)) => {
            let kind = C_KINDS.iter().find(|k| n.starts_with(**k));
            let arg = kind.map(|k| n[k.len()..].trim()).unwrap_or("");
            match kind {
                Some(&"structural:" | &"guard:" | &"derivation:" | &"routing:" | &"mirror:")
                    if !arg.is_empty() =>
                {
                    Ok(())
                }
                _ => Err(format!("{label:?} is not a label of class C")),
            }
        }
        _ => Err(format!("{label:?} is not a label of the new classes")),
    }
}

/// Whether `class` (the class cell of a row) is a class: A, B, C, D, E or none, with a note in
/// brackets after it. `dest` is what the migration table says of the row's ID:
///
/// - `none (<reason>)` holds only for an ID that is `keep-none` with that same reason;
/// - a bare `C` is refused for an ID that migrates to a `C (...)` label;
/// - a note that spells one of the new labels (`C (contract: ...)`, `D (fit)`, ...) must be one
///   exactly.
///
/// A legacy label (`E (inert; ...)`, `D (rule overridden)`) stays valid.
pub fn is_class_for(class: &str, dest: Option<Dest>) -> bool {
    let (word, note) = split_label(class);
    let shaped = class == word || (class.starts_with(&format!("{word} (")) && class.ends_with(')'));
    if !WORDS.contains(&word) || !shaped {
        return false;
    }
    match (word, note) {
        ("none", Some(reason)) => matches!(dest, Some(Dest::KeepNone(r)) if r == reason),
        ("C", None) => !matches!(dest, Some(Dest::Class(l)) if split_label(l).0 == "C"),
        ("C", Some(n)) if C_KINDS.iter().any(|k| n.starts_with(k)) => new_label_ok(class).is_ok(),
        ("D", Some(n))
            if ["fit", "plateau", "normalisation"]
                .iter()
                .any(|k| n.starts_with(k)) =>
        {
            FIXED_LABELS.contains(&class)
        }
        _ => true,
    }
}

// ---- The checks of design 3.6 ----

/// What the destination and evidence checks read besides the files.
pub struct Env<'a> {
    pub files: &'a dyn Files,
    pub rows: Vec<Cells>,
    /// Constant name to its value text as declared (for a mirror: `path` or `path as T`).
    pub declared: BTreeMap<String, String>,
    /// The IDs that may be `C (contract: compat_v1)`.
    pub contract_compat: &'a [&'a str],
    /// The `Params` fields that may be `C (policy-frozen: v1_frozen)`.
    pub policy_frozen: &'a [&'a str],
    /// The files (under `src/`) `compat_v1::Extractor` builds on, where the symbol must be read.
    pub compat_files: &'a [&'a str],
}

/// Rule 1: every frozen ID is in the table once, with the value the frozen list gives it, and the
/// table has nothing else.
pub fn covers_every_frozen_id_once(
    table: &[Migration],
    frozen: &[(String, String)],
) -> Result<(), String> {
    for (id, value) in frozen {
        let hits: Vec<_> = table.iter().filter(|m| m.id == id).collect();
        match hits.as_slice() {
            [] => return Err(format!("frozen ID {id:?} is not in P5_MIGRATION")),
            [m] if m.value != value => {
                return Err(format!(
                    "{id}: the table's value {:?} is not the frozen {value:?}",
                    m.value
                ));
            }
            [_] => {}
            _ => return Err(format!("frozen ID {id:?} is in P5_MIGRATION twice")),
        }
    }
    for m in table {
        if !frozen.iter().any(|(id, _)| id == m.id) {
            return Err(format!("P5_MIGRATION has {:?}, which is not frozen", m.id));
        }
    }
    Ok(())
}

/// Rules 2 to 4: the destination of each entry holds in `PARAMS.md` and in the sources.
pub fn destinations_hold(table: &[Migration], env: &Env) -> Result<(), String> {
    for m in table {
        let row = row_of(&env.rows, m.id)?;
        let sym = symbol(m.id);
        match m.dest {
            Dest::KeepNone(reason) | Dest::Class(reason) => {
                let want = match m.dest {
                    Dest::Class(label) => label.to_string(),
                    _ if reason == PENDING => "none".to_string(),
                    _ => format!("none ({reason})"),
                };
                let Some(row) = row else {
                    return Err(format!("{}: PARAMS.md has no row for it", m.id));
                };
                if row.class != want {
                    return Err(format!(
                        "{}: the class cell is {:?}, the table says {want:?}",
                        m.id, row.class
                    ));
                }
                if !m.value.is_empty() && row.value != m.value {
                    return Err(format!(
                        "{}: the value cell is {:?}, the table says {:?}",
                        m.id, row.value, m.value
                    ));
                }
            }
            Dest::Delete => {
                if row.is_some() {
                    return Err(format!(
                        "{}: deleted, but its row is still in PARAMS.md",
                        m.id
                    ));
                }
                if !is_inline(m.id) {
                    for (path, text) in env.files.src() {
                        if has_ident(&text, sym) {
                            return Err(format!("{}: deleted, but {path} still names {sym}", m.id));
                        }
                    }
                }
            }
            Dest::Relocate(path) => {
                if row.is_some() {
                    return Err(format!(
                        "{}: moved, but its row is still in PARAMS.md",
                        m.id
                    ));
                }
                let Some(text) = env.files.read(path) else {
                    return Err(format!("{}: moved to {path}, which does not exist", m.id));
                };
                if !has_ident(&text, sym) {
                    return Err(format!("{}: {path} does not hold {sym}", m.id));
                }
                for (src_path, src) in env.files.src() {
                    if has_ident(&src, sym) {
                        return Err(format!("{}: moved, but {src_path} still names {sym}", m.id));
                    }
                }
            }
        }
    }
    Ok(())
}

/// One piece of evidence, resolved. `entry` is what it is the evidence for.
fn evidence_part_ok(part: &str, m: &Migration, env: &Env) -> Result<(), String> {
    let id = m.id;
    let (kind, arg) = part.split_once(':').unwrap_or((part, ""));
    match kind {
        "test" => {
            let body = find_test(env.files, arg).map_err(|e| format!("{id}: {e}"))?;
            if is_inline(id) {
                let row = row_of(&env.rows, id)?
                    .ok_or_else(|| format!("{id}: the test names an inline row with no row"))?;
                let syms = inline_symbols(row, env.files);
                if syms.is_empty() {
                    return Err(format!(
                        "{id}: the row names no function or constant to find"
                    ));
                }
                if !syms.iter().any(|s| has_ident(&body, s)) {
                    return Err(format!("{id}: the body of {arg} names none of {syms:?}"));
                }
                let read = |file: &str| env.files.read(&format!("src/{file}")).unwrap_or_default();
                inline_cell_holds(&row.place, &row.value, &read).map_err(|e| format!("{id}: {e}"))
            } else if names_id(&body, id) {
                Ok(())
            } else {
                Err(format!(
                    "{id}: the body of {arg} does not name {}",
                    symbol(id)
                ))
            }
        }
        "anchor" => {
            let (file, anchor) = arg
                .split_once('#')
                .ok_or_else(|| format!("{id}: the anchor {arg:?} has no #"))?;
            let md = env
                .files
                .read(file)
                .ok_or_else(|| format!("{id}: {file} does not exist"))?;
            section(&md, anchor)
                .map(|_| ())
                .map_err(|e| format!("{id}: {file}: {e}"))
        }
        "commit" => {
            if (7..=40).contains(&arg.len()) && arg.chars().all(|c| c.is_ascii_hexdigit()) {
                Ok(())
            } else {
                Err(format!("{id}: {arg:?} is not a commit hash"))
            }
        }
        "doc" => {
            let (path, line) = arg
                .rsplit_once(':')
                .ok_or_else(|| format!("{id}: the doc {arg:?} has no line"))?;
            let n: usize = line
                .parse()
                .map_err(|_| format!("{id}: {line:?} is not a line number"))?;
            let text = env
                .files
                .read(path)
                .ok_or_else(|| format!("{id}: {path} does not exist"))?;
            let held = n
                .checked_sub(1)
                .and_then(|i| text.lines().nth(i))
                .ok_or_else(|| format!("{id}: {path} has no line {n}"))?;
            if m.value.is_empty() || held.contains(m.value) {
                Ok(())
            } else {
                Err(format!("{id}: {path}:{n} does not hold {:?}", m.value))
            }
        }
        _ => Err(format!(
            "{id}: the evidence {part:?} is not test:, anchor:, commit: or doc:"
        )),
    }
}

fn parts(evidence: &str) -> Vec<&str> {
    evidence
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect()
}

/// Rule 5, and the checks each class label calls for: the evidence of every entry resolves, and
/// what a bracket of a `C` or `D` label names exists.
pub fn evidence_and_labels_hold(table: &[Migration], env: &Env) -> Result<(), String> {
    for m in table {
        let ev = parts(m.evidence);
        if m.dest == Dest::KeepNone(PENDING) {
            if ev != [PENDING] {
                return Err(format!(
                    "{}: a pending row has the evidence `pending`",
                    m.id
                ));
            }
            continue;
        }
        if ev.is_empty() || ev.contains(&PENDING) {
            return Err(format!(
                "{}: a decided row needs evidence, not `pending`",
                m.id
            ));
        }
        for part in &ev {
            evidence_part_ok(part, m, env)?;
        }
        if let Dest::Class(label) = m.dest {
            label_holds(m, label, &ev, env)?;
        }
    }
    Ok(())
}

/// Whether the section of `file#anchor` among `ev` names the ID (`P5-PARAMS.md#guards` has a row
/// for the constant).
fn anchored_section_names(
    ev: &[&str],
    anchor: &str,
    m: &Migration,
    env: &Env,
) -> Result<(), String> {
    for part in ev {
        if let Some(arg) = part.strip_prefix("anchor:")
            && let Some((file, a)) = arg.split_once('#')
            && a == anchor
        {
            let md = env.files.read(file).unwrap_or_default();
            let body = section(&md, a)?;
            return if names_id(&body, m.id) {
                Ok(())
            } else {
                Err(format!("{}: {file}#{anchor} has no row for it", m.id))
            };
        }
    }
    Err(format!(
        "{}: its label needs the evidence anchor #{anchor}",
        m.id
    ))
}

fn label_holds(m: &Migration, label: &str, ev: &[&str], env: &Env) -> Result<(), String> {
    let id = m.id;
    new_label_ok(label).map_err(|e| format!("{id}: {e}"))?;
    let (word, note) = split_label(label);
    let note = note.unwrap_or("");
    let row = row_of(&env.rows, id)?;
    match word {
        "C" if note == "contract: compat_v1" => {
            if !env.contract_compat.contains(&id) {
                return Err(format!("{id}: is not on the CONTRACT_COMPAT list"));
            }
            if is_inline(id) {
                let row = row.ok_or_else(|| format!("{id}: no row"))?;
                let (file, _) = cited_lines(&row.place)
                    .ok_or_else(|| format!("{id}: its cell cites no `file:line`"))?;
                if !env.compat_files.iter().any(|f| *f == file) {
                    return Err(format!("{id}: {file} is not a file compat_v1 builds on"));
                }
                let read = |f: &str| env.files.read(&format!("src/{f}")).unwrap_or_default();
                inline_cell_holds(&row.place, &row.value, &read).map_err(|e| format!("{id}: {e}"))
            } else {
                let sym = symbol(id);
                let read = env.compat_files.iter().any(|f| {
                    env.files
                        .read(&format!("src/{f}"))
                        .is_some_and(|t| has_ident(&t, sym))
                });
                if read {
                    Ok(())
                } else {
                    Err(format!("{id}: no file compat_v1 builds on names {sym}"))
                }
            }
        }
        "C" if note == "contract: scene API" => {
            if ev.iter().any(|p| p.starts_with("doc:")) {
                Ok(())
            } else {
                Err(format!(
                    "{id}: a scene API contract needs a doc:PATH:LINE evidence"
                ))
            }
        }
        "C" if note == "policy-frozen: v1_frozen" => {
            if env.policy_frozen.contains(&symbol(id)) {
                Ok(())
            } else {
                Err(format!("{id}: is not on the POLICY_FROZEN list"))
            }
        }
        "C" if note.starts_with("structural:") || note.starts_with("guard:") => {
            let test = note.split_once(':').map_or("", |(_, t)| t.trim());
            let body = find_test(env.files, test).map_err(|e| format!("{id}: {e}"))?;
            if !names_id(&body, id) {
                return Err(format!(
                    "{id}: the body of {test} does not name {}",
                    symbol(id)
                ));
            }
            if note.starts_with("guard:") {
                anchored_section_names(ev, "guards", m, env)?;
            }
            Ok(())
        }
        "C" if note.starts_with("derivation:") || note.starts_with("routing:") => {
            if ev.iter().any(|p| p.starts_with("test:")) {
                Ok(())
            } else {
                Err(format!(
                    "{id}: a derivation or routing needs a test: evidence"
                ))
            }
        }
        "C" if note.starts_with("mirror:") => mirror_holds(m, label, env),
        "D" => {
            if ev.iter().any(|p| p.starts_with("anchor:")) {
                Ok(())
            } else {
                Err(format!("{id}: a D row names its P5-PARAMS.md anchor"))
            }
        }
        "E" => anchored_section_names(ev, "e-trace", m, env),
        _ => Err(format!("{id}: {label:?} has no check")),
    }
}

/// `C (mirror: PATH)`: the value cell is the path, and the code defines the constant as
/// `const X: T = PATH [as T];`.
fn mirror_holds(m: &Migration, label: &str, env: &Env) -> Result<(), String> {
    let id = m.id;
    let path = split_label(label)
        .1
        .and_then(|n| n.strip_prefix("mirror:"))
        .map_or("", str::trim);
    let row = row_of(&env.rows, id)?.ok_or_else(|| format!("{id}: no row"))?;
    if row.value != path {
        return Err(format!(
            "{id}: the value cell {:?} is not the path {path:?}",
            row.value
        ));
    }
    let declared = env
        .declared
        .get(id)
        .ok_or_else(|| format!("{id}: not declared"))?;
    if declared == path || declared.starts_with(&format!("{path} as ")) {
        Ok(())
    } else {
        Err(format!(
            "{id}: the code says = {declared}, not = {path} [as T]"
        ))
    }
}

/// Every `C (mirror: ...)` entry is defined as its target.
pub fn mirrors_hold(table: &[Migration], env: &Env) -> Result<usize, String> {
    let mut n = 0;
    for m in table {
        if let Dest::Class(label) = m.dest
            && split_label(label)
                .1
                .is_some_and(|x| x.starts_with("mirror:"))
        {
            mirror_holds(m, label, env)?;
            n += 1;
        }
    }
    Ok(n)
}

/// The rows of the table "Inline literals" of a ledger: the numbers written in functions.
pub fn inline_rows(md: &str) -> Vec<Cells> {
    let mut in_table = false;
    let mut out = vec![];
    let mut block = String::new();
    for line in md.lines() {
        if line.starts_with("## ") {
            if in_table {
                out.extend(table_rows(&block));
                block.clear();
            }
            in_table = line.trim() == "## Inline literals";
        } else if in_table {
            block.push_str(line);
            block.push('\n');
        }
    }
    out.extend(table_rows(&block));
    out
}

// ---- The usage audit (`P5-PARAMS.md#audit`) ----

/// What an audit line must hold for `id`: a named ID by its symbol (a `runtime.toml` key by its
/// last part), an inline one by any number or constant of its value cell.
fn audit_line_holds(id: &str, inline_value: &str, line: &str) -> bool {
    if is_inline(id) {
        let (numbers, idents) = literals(inline_value);
        let (here, names) = literals(line);
        numbers.iter().any(|n| here.contains(n)) || idents.iter().any(|i| names.contains(i))
    } else if id.contains('.') && !id.contains("::") {
        has_ident(line, id.rsplit('.').next().unwrap_or(id))
    } else {
        has_ident(line, symbol(id))
    }
}

/// The `path:line` tokens of a cell: `src/back.rs:25`, `runtime.toml:12`.
pub fn place_tokens(cell: &str) -> Vec<(String, usize)> {
    cell.split(|c: char| c.is_whitespace() || ",;()".contains(c))
        .filter_map(|w| {
            let w = w.trim_matches(|c: char| "`.*_".contains(c));
            let (path, line) = w.rsplit_once(':')?;
            let n = line.parse().ok()?;
            (path.ends_with(".rs") || path.ends_with(".toml")).then(|| (path.to_string(), n))
        })
        .collect()
}

/// The audit of design 5a step 8: one row per frozen ID in the section `#audit` of `md`
/// (`| ID | crate | declared at | consumers | masked in production? |`), each `declared at` line
/// holding the symbol, and each consumer `path:line` an existing line that holds it too.
pub fn audit_holds(
    md: &str,
    frozen_ids: &[String],
    table: &[Migration],
    inline_values: &BTreeMap<String, String>,
    files: &dyn Files,
) -> Result<(), String> {
    let body = section(md, "audit")?;
    let mut rows: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    for l in body.lines().filter(|l| l.starts_with('|')) {
        let c: Vec<String> = l.split('|').map(|s| s.trim().to_string()).collect();
        if c.len() < 7 || c[1] == "ID" || c[1].starts_with("---") {
            continue;
        }
        rows.entry(c[1].trim_matches('`').to_string())
            .or_default()
            .push(c);
    }
    for id in frozen_ids {
        let mut got = rows.get(id).map(Vec::as_slice).unwrap_or(&[]).iter();
        let (Some(c), None) = (got.next(), got.next()) else {
            return Err(format!("the audit needs exactly one row for {id}"));
        };
        let (declared, consumers, masked) = (&c[3], &c[4], &c[5]);
        if masked.is_empty() {
            return Err(format!(
                "{id}: the audit row has no `masked in production?`"
            ));
        }
        let value = inline_values.get(id).map_or("", String::as_str);
        let check = |cell: &str, what: &str| -> Result<usize, String> {
            let tokens = place_tokens(cell);
            for (path, n) in &tokens {
                let text = files
                    .read(path)
                    .ok_or_else(|| format!("{id}: {what} {path} does not exist"))?;
                let line = n
                    .checked_sub(1)
                    .and_then(|i| text.lines().nth(i))
                    .ok_or_else(|| format!("{id}: {what} {path} has no line {n}"))?;
                if !audit_line_holds(id, value, line) {
                    return Err(format!(
                        "{id}: {what} {path}:{n} does not hold it: {}",
                        line.trim()
                    ));
                }
            }
            Ok(tokens.len())
        };
        if dest_of(table, id) == Some(Dest::Delete) {
            if !declared.starts_with("deleted") {
                return Err(format!(
                    "{id}: a deleted ID says `deleted` where it was declared"
                ));
            }
            continue;
        }
        if check(declared, "declared at")? != 1 {
            return Err(format!("{id}: `declared at` is one file:line"));
        }
        if check(consumers, "consumer")? == 0 && !consumers.starts_with("no consumer found") {
            return Err(format!(
                "{id}: a row with no consumer says `no consumer found`"
            ));
        }
    }
    for id in rows.keys() {
        if !frozen_ids.contains(id) {
            return Err(format!(
                "the audit has a row for {id}, which is not a frozen ID"
            ));
        }
    }
    Ok(())
}

// ---- Synthetic tables: each rule refuses what it must ----

#[cfg(test)]
mod synthetic {
    use super::*;

    const MD: &str = "\
## Constants

| name | file:line | value | unit | class | source | note |
|---|---|---|---|---|---|---|
| `KEEP` | `a.rs:1` | `1` |  | none | none | n |
| `CLS` | `a.rs:2` | `2` |  | C (structural: pins_cls) | t | n |
| `REASON` | `a.rs:3` | `3` |  | none (no truth: x) | none | n |
| `MIRROR` | `a.rs:4` | `crate::K` |  | C (mirror: crate::K) | t | n |
| `Params::field` | `p.rs:5` | `4` |  | C (policy-frozen: v1_frozen) | t | n |
| `HOP` | `f.rs:6` | `220` |  | C (contract: compat_v1) | t | n |

## Inline literals

| name | where | value | unit | class | source | note |
|---|---|---|---|---|---|---|
| the lag | a.rs:`pick` | 2 frames back |  | none | none | n |
| the clamp | a.rs:7 | clamp(0.05, 1.0) |  | none | none | n |
";

    const A_RS: &str = "\
pub const KEEP: u32 = 1;
pub const CLS: u32 = 2;
pub const REASON: u32 = 3;
pub const MIRROR: f64 = crate::K as f64;
fn pick() { let lag = 2; }
fn other() {
    x.clamp(0.05, 1.0)
}
";

    const TESTS_RS: &str = "\
// #[test] fn only_in_a_comment() { CLS }
#[test]
fn pins_cls() {
    assert_eq!(CLS, 2); let s = \"}\"; let c = '{';
}
#[test]
fn pins_lag() {
    pick(); // the lag
}
#[test]
fn pins_nothing() {
    other();
}
fn not_a_test() { CLS }
#[test]
fn pins_hop() { assert_eq!(HOP, 220); }
#[test]
fn pins_mirror() { assert_eq!(MIRROR, 0.5); }
";

    fn mem() -> Mem {
        Mem::new(&[
            ("src/a.rs", A_RS),
            ("src/f.rs", "pub const HOP: usize = 220;\n"),
            ("tests/t.rs", TESTS_RS),
            (
                "P5-PARAMS.md",
                "# P5\n\n## Guards\n\n| CLS | 1 | 0 |\n\n## E-trace\n\n## Audit\n\nfine\n\n## G1\n\nbody\n",
            ),
            ("docs/scenes.md", "a\nthe width is 256\n"),
        ])
    }

    fn env_of<'a>(files: &'a Mem, declared: &[(&str, &str)]) -> Env<'a> {
        Env {
            files,
            rows: table_rows(MD),
            declared: declared
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            contract_compat: &["HOP", "the lag"],
            policy_frozen: &["field"],
            compat_files: &["f.rs"],
        }
    }

    fn frozen(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn rule_1_every_frozen_id_once() {
        let t = [pending("A", "1"), pending("B", "2")];
        assert!(covers_every_frozen_id_once(&t, &frozen(&[("A", "1"), ("B", "2")])).is_ok());
        let e = covers_every_frozen_id_once(&t, &frozen(&[("A", "1"), ("B", "2"), ("C", "3")]));
        assert!(e.unwrap_err().contains("\"C\" is not in"), "a missing ID");
        let e = covers_every_frozen_id_once(&t, &frozen(&[("A", "1")]));
        assert!(
            e.unwrap_err().contains("not frozen"),
            "an ID that is not frozen"
        );
        let twice = [pending("A", "1"), pending("A", "1")];
        let e = covers_every_frozen_id_once(&twice, &frozen(&[("A", "1")]));
        assert!(e.unwrap_err().contains("twice"));
        let e = covers_every_frozen_id_once(&t, &frozen(&[("A", "9"), ("B", "2")]));
        assert!(
            e.unwrap_err().contains("not the frozen"),
            "a value that moved"
        );
    }

    #[test]
    fn rule_2_class_and_keep_none_ids_have_their_row() {
        let files = mem();
        let env = env_of(&files, &[]);
        let ok = [
            pending("KEEP", "1"),
            keep_none("REASON", "no truth: x", "3", "commit:abcdef0"),
            class("CLS", "C (structural: pins_cls)", "2", "commit:abcdef0"),
        ];
        assert_eq!(destinations_hold(&ok, &env), Ok(()));
        let bad_class = [class("CLS", "C (guard: pins_cls)", "2", "x")];
        assert!(
            destinations_hold(&bad_class, &env)
                .unwrap_err()
                .contains("class cell")
        );
        let bad_reason = [keep_none("REASON", "no truth: y", "3", "x")];
        assert!(
            destinations_hold(&bad_reason, &env)
                .unwrap_err()
                .contains("class cell")
        );
        let pending_with_reason = [pending("REASON", "3")];
        assert!(destinations_hold(&pending_with_reason, &env).is_err());
        let bad_value = [pending("KEEP", "9")];
        assert!(
            destinations_hold(&bad_value, &env)
                .unwrap_err()
                .contains("value cell")
        );
        let no_row = [pending("NOPE", "1")];
        assert!(
            destinations_hold(&no_row, &env)
                .unwrap_err()
                .contains("no row")
        );
        let inline_no_value = [pending("the lag", "")];
        assert_eq!(destinations_hold(&inline_no_value, &env), Ok(()));
    }

    #[test]
    fn rule_3_a_deleted_symbol_and_row_are_gone() {
        let files = mem();
        let env = env_of(&files, &[]);
        let gone = [delete("GONE", "1", "commit:abcdef0")];
        assert_eq!(destinations_hold(&gone, &env), Ok(()));
        let still_declared = [delete("KEEP", "1", "x")];
        let e = destinations_hold(&still_declared, &env).unwrap_err();
        assert!(e.contains("row is still"), "{e}");
        // Without its row but with its symbol in the source.
        let mut env2 = env;
        env2.rows.retain(|r| r.name != "KEEP");
        let e = destinations_hold(&still_declared, &env2).unwrap_err();
        assert!(e.contains("still names KEEP"), "{e}");
        // A longer name that holds the symbol is not the symbol.
        let files3 = Mem::new(&[("src/a.rs", "const TEMPO_KEEP: u8 = 1;\n")]);
        let mut env3 = Env {
            files: &files3,
            ..env2
        };
        env3.rows.clear();
        assert_eq!(destinations_hold(&still_declared, &env3), Ok(()));
        // An inline row may not stay when its ID is deleted.
        let inline = [delete("the lag", "", "x")];
        let e = destinations_hold(&inline, &env_of(&files, &[])).unwrap_err();
        assert!(e.contains("row is still"), "{e}");
        assert_eq!(
            destinations_hold(&inline, &env3),
            Ok(()),
            "gone with its row"
        );
    }

    #[test]
    fn rule_4_a_relocated_symbol_is_at_its_path_and_gone_from_src() {
        let moved = Mem::new(&[
            ("src/a.rs", "fn f() {}\n"),
            ("examples/support/pulse.rs", "pub const STEP: f64 = 1.0;\n"),
        ]);
        let env_moved = Env {
            rows: vec![],
            ..env_of(&moved, &[])
        };
        let t = [relocate("STEP", "examples/support/pulse.rs", "1.0", "x")];
        assert_eq!(destinations_hold(&t, &env_moved), Ok(()));
        let t = [relocate("STEP", "examples/support/none.rs", "1.0", "x")];
        assert!(
            destinations_hold(&t, &env_moved)
                .unwrap_err()
                .contains("does not exist")
        );
        let t = [relocate("OTHER", "examples/support/pulse.rs", "1.0", "x")];
        assert!(
            destinations_hold(&t, &env_moved)
                .unwrap_err()
                .contains("does not hold")
        );
        let both = Mem::new(&[
            ("src/pulse.rs", "const STEP: f64 = 1.0;\n"),
            ("examples/support/pulse.rs", "pub const STEP: f64 = 1.0;\n"),
        ]);
        let env_both = Env {
            rows: vec![],
            ..env_of(&both, &[])
        };
        let t = [relocate("STEP", "examples/support/pulse.rs", "1.0", "x")];
        assert!(
            destinations_hold(&t, &env_both)
                .unwrap_err()
                .contains("still names")
        );
    }

    #[test]
    fn rule_5_a_named_test_is_a_real_test_that_names_the_symbol() {
        let files = mem();
        let env = env_of(&files, &[]);
        let ok = |ev: &'static str| [class("CLS", "C (derivation: two)", "2", ev)];
        assert_eq!(evidence_and_labels_hold(&ok("test:pins_cls"), &env), Ok(()));
        let e = evidence_and_labels_hold(&ok("test:only_in_a_comment"), &env).unwrap_err();
        assert!(e.contains("a comment does not count"), "{e}");
        let e = evidence_and_labels_hold(&ok("test:not_a_test"), &env).unwrap_err();
        assert!(e.contains("is not a #[test]"), "{e}");
        let e = evidence_and_labels_hold(&ok("test:pins_nothing"), &env).unwrap_err();
        assert!(e.contains("does not name CLS"), "{e}");
        let e = evidence_and_labels_hold(&ok("test:no_such"), &env).unwrap_err();
        assert!(e.contains("no #[test] fn no_such"), "{e}");
        // A pending row may not claim evidence, a decided one may not say pending.
        assert!(
            evidence_and_labels_hold(&[keep_none("KEEP", "no truth: x", "1", "pending")], &env)
                .is_err()
        );
        let bad_pending = [Migration {
            evidence: "test:pins_cls",
            ..pending("CLS", "2")
        }];
        assert!(evidence_and_labels_hold(&bad_pending, &env).is_err());
        // Commit shape and a missing kind.
        assert!(evidence_and_labels_hold(&ok("commit:xyz"), &env).is_err());
        assert!(evidence_and_labels_hold(&ok("see the notes"), &env).is_err());
    }

    #[test]
    fn rule_5_an_anchor_is_a_heading_with_a_section_that_is_not_empty() {
        let files = mem();
        let env = env_of(&files, &[]);
        let t = |ev: &'static str| [keep_none("KEEP", "no truth: x", "1", ev)];
        assert_eq!(
            evidence_and_labels_hold(&t("anchor:P5-PARAMS.md#guards"), &env),
            Ok(())
        );
        assert_eq!(
            evidence_and_labels_hold(&t("anchor:P5-PARAMS.md#g1"), &env),
            Ok(())
        );
        let e = evidence_and_labels_hold(&t("anchor:P5-PARAMS.md#e-trace"), &env).unwrap_err();
        assert!(e.contains("is empty"), "{e}");
        let e = evidence_and_labels_hold(&t("anchor:P5-PARAMS.md#nothing"), &env).unwrap_err();
        assert!(e.contains("no heading"), "{e}");
        let e = evidence_and_labels_hold(&t("anchor:MISSING.md#guards"), &env).unwrap_err();
        assert!(e.contains("does not exist"), "{e}");
        // A line that only looks like a heading, in a code fence, is not one.
        let md = "## A\n\n```\n## B\ntext\n```\n\n## C\n\nx\n";
        assert!(section(md, "b").is_err());
        assert_eq!(section(md, "a").unwrap().trim(), "```\n## B\ntext\n```");
        assert_eq!(slug("E-trace"), "e-trace");
        assert_eq!(slug("Live CPU"), "live-cpu");
    }

    #[test]
    fn rule_5_an_inline_test_names_the_function_or_constant_and_the_cell_holds() {
        let files = mem();
        let env = env_of(&files, &[]);
        // `the lag` cites the function `pick`; `pins_lag` calls it.
        let t = [keep_none("the lag", "no truth: x", "", "test:pins_lag")];
        assert_eq!(evidence_and_labels_hold(&t, &env), Ok(()));
        let t = [keep_none("the lag", "no truth: x", "", "test:pins_nothing")];
        let e = evidence_and_labels_hold(&t, &env).unwrap_err();
        assert!(e.contains("names none of"), "{e}");
        // `the clamp` cites a line: the enclosing function `other` is what a test must name, and
        // the cited line must hold the value.
        let t = [keep_none(
            "the clamp",
            "no truth: x",
            "",
            "test:pins_nothing",
        )];
        assert_eq!(evidence_and_labels_hold(&t, &env), Ok(()));
        let mut env_moved = env;
        env_moved.rows.iter_mut().for_each(|r| {
            if r.name == "the clamp" {
                r.place = "a.rs:6".to_string();
            }
        });
        let e = evidence_and_labels_hold(&t, &env_moved).unwrap_err();
        assert!(e.contains("holds none of the value"), "{e}");
    }

    #[test]
    fn rule_6_the_inline_cell_checker_refuses_a_wrong_line_a_missing_number_and_an_idle_line() {
        let file = "fn a() {\n    x.clamp(0.0, 1.0);\n    let k = 6.0 * EPS32;\n    y(0.4);\n    z(0.15);\n}\n";
        let src = |_: &str| file.to_string();
        assert!(inline_cell_holds("a.rs:2", "clamp(0.0, 1.0)", &src).is_ok());
        assert!(inline_cell_holds("a.rs:4/:5", "strong 0.4, medium 0.15", &src).is_ok());
        assert!(inline_cell_holds("a.rs:3", "EPS32", &src).is_ok());
        assert!(inline_cell_holds("a.rs:1", "clamp(0.0, 1.0)", &src).is_err());
        assert!(inline_cell_holds("a.rs:4", "strong 0.4, medium 0.15", &src).is_err());
        assert!(inline_cell_holds("a.rs:4/:1", "0.4", &src).is_err());
        assert!(inline_cell_holds("a.rs:2", "EPS32", &src).is_err());
        assert!(inline_cell_holds("a.rs:99", "0.4", &src).is_err());
        // A cell that cites a function, not a line, is not checked.
        assert!(inline_cell_holds("a.rs:`pick`", "anything", &src).is_ok());
        assert_eq!(enclosing_fn(file, 4).as_deref(), Some("a"));
    }

    #[test]
    fn rule_7_only_a_file_cell_of_the_frozen_mirror_is_refused() {
        let md = "| `A` | `compat_v1.rs:3` | `1` |  | none | none | n |\n\
                  | `B` | `compat_v1/tempo.rs:3` | `1` |  | none | none | n |\n\
                  | `C` | `front.rs:3` | `1` |  | C (contract: compat_v1) | compat_v1 parity | n |\n\
                  | `D` | `not_compat_v1.rs:3` | `1` |  | none | none | n |\n";
        assert_eq!(compat_v1_file_rows(&table_rows(md)), ["A", "B"]);
        assert!(compat_v1_file_rows(&table_rows(MD)).is_empty());
    }

    #[test]
    fn rule_8_none_with_a_reason_and_a_bare_c_are_checked_against_the_table() {
        let keep = Some(Dest::KeepNone("no truth: silence"));
        assert!(is_class_for("none", keep) && is_class_for("none", None));
        assert!(is_class_for("none (no truth: silence)", keep));
        assert!(
            !is_class_for("none (no truth: sections)", keep),
            "another reason"
        );
        assert!(
            !is_class_for("none (no truth: silence)", None),
            "no destination"
        );
        assert!(!is_class_for(
            "none (no truth: silence)",
            Some(Dest::Delete)
        ));
        let to_c = Some(Dest::Class("C (guard: t)"));
        assert!(
            !is_class_for("C", to_c),
            "a bare C for a row that migrates to C"
        );
        assert!(is_class_for("C", None), "a legacy bare C");
        assert!(is_class_for("C", Some(Dest::KeepNone("pending"))));
        for ok in [
            "C (contract: compat_v1)",
            "C (contract: scene API)",
            "C (policy-frozen: v1_frozen)",
            "C (structural: a_test)",
            "C (guard: a_test)",
            "C (derivation: 2 * x)",
            "C (routing: the cue table)",
            "C (mirror: chart_analyzer::MIN_LAG_BEATS)",
            "D (fit)",
            "D (fit: incumbent confirmed)",
            "D (plateau)",
            "D (normalisation)",
            "E (pending hand test)",
            "E (inert; head dropped in Phase 3b)",
            "D (rule overridden)",
            "A",
            "B (library, file)",
        ] {
            assert!(is_class_for(ok, None), "{ok}");
        }
        for bad in [
            "C (contract: other)",
            "C (guard: )",
            "C (mirror:)",
            "D (fit: guess)",
            "D (plateau-ish)",
            "F",
            "B?",
            "C (a note",
        ] {
            assert!(!is_class_for(bad, None), "{bad}");
        }
        assert!(new_label_ok("C").is_err());
        assert!(new_label_ok("C (policy-frozen: v1_frozen)").is_ok());
    }

    #[test]
    fn the_class_labels_name_what_their_check_needs() {
        let files = mem();
        let env = env_of(&files, &[("MIRROR", "crate::K as f64")]);
        let ok = |t: Migration| assert_eq!(evidence_and_labels_hold(&[t], &env), Ok(()), "{t:?}");
        let bad = |t: Migration, needle: &str| {
            let e = evidence_and_labels_hold(&[t], &env).unwrap_err();
            assert!(e.contains(needle), "{e}");
        };
        // compat_v1 contract: on the list, read by a file the extractor builds on.
        ok(class(
            "HOP",
            "C (contract: compat_v1)",
            "220",
            "test:pins_hop",
        ));
        bad(
            class("KEEP", "C (contract: compat_v1)", "1", "commit:abcdef0"),
            "CONTRACT_COMPAT",
        );
        // policy-frozen: on the POLICY_FROZEN list.
        ok(class(
            "Params::field",
            "C (policy-frozen: v1_frozen)",
            "4",
            "commit:abcdef0",
        ));
        bad(
            class(
                "Params::other",
                "C (policy-frozen: v1_frozen)",
                "4",
                "commit:abcdef0",
            ),
            "POLICY_FROZEN",
        );
        // structural: the named test exists and names the constant.
        ok(class(
            "CLS",
            "C (structural: pins_cls)",
            "2",
            "commit:abcdef0",
        ));
        bad(
            class("CLS", "C (structural: pins_nothing)", "2", "commit:abcdef0"),
            "does not name CLS",
        );
        bad(
            class(
                "CLS",
                "C (structural: only_in_a_comment)",
                "2",
                "commit:abcdef0",
            ),
            "comment",
        );
        // guard: the test, and a row of the constant in P5-PARAMS.md#guards.
        let guard = |ev| class("CLS", "C (guard: pins_cls)", "2", ev);
        ok(guard("anchor:P5-PARAMS.md#guards"));
        bad(guard("commit:abcdef0"), "needs the evidence anchor #guards");
        bad(
            class(
                "KEEP",
                "C (guard: pins_cls)",
                "1",
                "anchor:P5-PARAMS.md#guards",
            ),
            "does not name KEEP",
        );
        // a mirror: the value cell is the path and the code says = path [as T].
        ok(class(
            "MIRROR",
            "C (mirror: crate::K)",
            "crate::K",
            "test:pins_mirror",
        ));
        bad(
            class(
                "MIRROR",
                "C (mirror: crate::J)",
                "crate::J",
                "test:pins_mirror",
            ),
            "is not the path",
        );
        // a scene API contract needs a doc line holding the value.
        ok(class(
            "KEEP",
            "C (contract: scene API)",
            "256",
            "doc:docs/scenes.md:2",
        ));
        bad(
            class(
                "KEEP",
                "C (contract: scene API)",
                "7",
                "doc:docs/scenes.md:2",
            ),
            "does not hold",
        );
        bad(
            class("KEEP", "C (contract: scene API)", "1", "commit:abcdef0"),
            "doc:PATH:LINE",
        );
        // D and E: their anchors.
        ok(class("CLS", "D (fit)", "2", "anchor:P5-PARAMS.md#g1"));
        bad(class("CLS", "D (fit)", "2", "commit:abcdef0"), "anchor");
        bad(
            class(
                "CLS",
                "E (pending hand test)",
                "2",
                "anchor:P5-PARAMS.md#g1",
            ),
            "needs the evidence anchor #e-trace",
        );
        // a bare C or an unknown label.
        bad(class("CLS", "C", "2", "commit:abcdef0"), "bare C");
        bad(
            class("CLS", "C (contract: other)", "2", "commit:abcdef0"),
            "not a label",
        );
    }

    #[test]
    fn the_audit_is_checked_row_by_row() {
        let files = mem();
        let table = [
            pending("KEEP", "1"),
            pending("CLS", "2"),
            delete("GONE", "6.0", "x"),
            pending("the clamp", ""),
        ];
        let ids: Vec<String> = ["KEEP", "CLS", "GONE", "the clamp"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let values: BTreeMap<String, String> =
            [("the clamp".to_string(), "clamp(0.05, 1.0)".to_string())].into();
        let head = "# P5\n\n## Audit\n\n| ID | crate | declared at | consumers | masked |\n|---|---|---|---|---|\n";
        let good = format!(
            "{head}| `KEEP` | c | `src/a.rs:1` | what it does: `src/a.rs:1` (f) | no |\n\
             | `CLS` | c | `src/a.rs:2` | no consumer found | no |\n\
             | `GONE` | c | deleted (was `src/a.rs:9`) | no consumer found | no |\n\
             | `the clamp` | c | `src/a.rs:7` | the clamp: `src/a.rs:7` (other) | no |\n"
        );
        let check = |md: &str, ids: &[String]| audit_holds(md, ids, &table, &values, &files);
        assert_eq!(check(&good, &ids), Ok(()));
        // A missing row, a doubled row and a row for what is not frozen.
        let short = good.replace(
            "| `CLS` | c | `src/a.rs:2` | no consumer found | no |\n",
            "",
        );
        assert!(
            check(&short, &ids)
                .unwrap_err()
                .contains("exactly one row for CLS")
        );
        let twice = format!("{good}| `KEEP` | c | `src/a.rs:1` | no consumer found | no |\n");
        assert!(
            check(&twice, &ids)
                .unwrap_err()
                .contains("exactly one row for KEEP")
        );
        let extra = format!("{good}| `EXTRA` | c | `src/a.rs:1` | no consumer found | no |\n");
        assert!(check(&extra, &ids).unwrap_err().contains("not a frozen ID"));
        // A declared line that does not hold the name, a line that is not there, a file that is not.
        let moved = good.replace("`src/a.rs:2` | no consumer", "`src/a.rs:3` | no consumer");
        assert!(
            check(&moved, &ids)
                .unwrap_err()
                .contains("does not hold it")
        );
        let far = good.replace("`src/a.rs:2` | no consumer", "`src/a.rs:99` | no consumer");
        assert!(check(&far, &ids).unwrap_err().contains("has no line 99"));
        let nofile = good.replace("`src/a.rs:2` | no consumer", "`src/zz.rs:2` | no consumer");
        assert!(check(&nofile, &ids).unwrap_err().contains("does not exist"));
        // A consumer that does not hold the name, and a row that names no consumer and no excuse.
        let bad_consumer = good.replace("`src/a.rs:1` (f)", "`src/a.rs:2` (f)");
        assert!(
            check(&bad_consumer, &ids)
                .unwrap_err()
                .contains("does not hold it")
        );
        let silent = good.replace("what it does: `src/a.rs:1` (f)", "something");
        assert!(
            check(&silent, &ids)
                .unwrap_err()
                .contains("no consumer found")
        );
        // An inline row's lines hold a number of its value; a deleted ID says so.
        let idle = good.replace("`src/a.rs:7` (other)", "`src/a.rs:5` (other)");
        assert!(check(&idle, &ids).unwrap_err().contains("does not hold it"));
        let alive = good.replace("deleted (was `src/a.rs:9`)", "`src/a.rs:1`");
        assert!(check(&alive, &ids).unwrap_err().contains("says `deleted`"));
        let nomask = good.replace("| no |\n| `CLS`", "|  |\n| `CLS`");
        assert!(check(&nomask, &ids).is_err());
        // The tokens of a cell.
        assert_eq!(
            place_tokens("`src/a.rs:3` (f +1), runtime.toml:12; examples/x.rs:5."),
            [
                ("src/a.rs".to_string(), 3),
                ("runtime.toml".to_string(), 12),
                ("examples/x.rs".to_string(), 5)
            ]
        );
    }
}
