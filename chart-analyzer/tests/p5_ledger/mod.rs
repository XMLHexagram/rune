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
//! 6. an inline `file:line` cell holds its value ([`inline_cell_holds`]): comments hold no
//!    literal, numbers have their sign and exponent, and a cell that shows `:<digits>` it cannot
//!    parse (`a.rs:4-5`) is an error;
//! 7. only a row whose file cell is `compat_v1.rs` (or `compat_v1/...`) is refused, so a class
//!    label or a test name may say `compat_v1` ([`compat_v1_file_rows`]);
//! 8. every entry has the value it is held to (never empty), and an inline entry has its original
//!    function ([`Migration::at`]): while the row lives that function holds the value, and a
//!    deleted inline row's literal must be gone from it;
//! 9. `none (<reason>)` is a class only for an ID whose destination is `keep-none` with that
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
    /// An inline row's original function, as the `where` cell writes it: ``file.rs:`name` ``
    /// (`""` for a named ID). It is where the value is looked for while the row lives, and where
    /// its literal must be gone once the row is deleted.
    pub place: &'static str,
}

impl Migration {
    /// This entry, with the function an inline row's literal lives in.
    pub const fn at(self, place: &'static str) -> Migration {
        Migration { place, ..self }
    }
}

pub const PENDING: &str = "pending";

pub const fn pending(id: &'static str, value: &'static str) -> Migration {
    Migration {
        id,
        dest: Dest::KeepNone(PENDING),
        value,
        evidence: PENDING,
        place: "",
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
        place: "",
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
        place: "",
    }
}

pub const fn delete(id: &'static str, value: &'static str, evidence: &'static str) -> Migration {
    Migration {
        id,
        dest: Dest::Delete,
        value,
        evidence,
        place: "",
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
        place: "",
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

/// Whether the `-` just before `chars[at]` is a sign (`(-3.0)`, `= -0.5`, `, -1`) and not a
/// subtraction (`x - 3`, `x-3`, `f(a)-3`): the minus touches the digit and what comes before it
/// is not the end of an operand.
fn is_sign_before(chars: &[char], at: usize) -> bool {
    if at == 0 || chars[at - 1] != '-' {
        return false;
    }
    // `+-2` is plus or minus 2, not minus 2.
    if at >= 2 && chars[at - 2] == '+' {
        return false;
    }
    let before = chars[..at - 1].iter().rev().find(|c| !c.is_whitespace());
    !before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | ')' | ']' | '.'))
}

/// The numbers and the constant-like identifiers (`EPS32`: upper case, a letter first, at least
/// three characters) that a piece of text names. Digits inside an identifier or a word are not
/// numbers; `0..1` is the numbers 0 and 1. A number has its sign (`-0.5` is not `0.5`) and its
/// exponent (`1e-9` is one number).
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
            // An exponent: `1e-9`, `2E+3`, `5e4` (an `e` with no digit after it is not one).
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < chars.len() && (chars[j] == '-' || chars[j] == '+') {
                    j += 1;
                }
                if j < chars.len() && chars[j].is_ascii_digit() {
                    while j < chars.len() && (chars[j].is_ascii_digit() || chars[j] == '_') {
                        j += 1;
                    }
                    i = j;
                }
            }
            let word: String = chars[start..i].iter().filter(|c| **c != '_').collect();
            if let Ok(n) = word.parse::<f64>() {
                numbers.push(if is_sign_before(&chars, start) { -n } else { n });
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
    try_cited_lines(place).ok().flatten()
}

/// [`cited_lines`], but a cell that shows `:<digits>` and is not exactly `file:N` or
/// `file:N/:M/...` (`a.rs:4-5`, `a.rs:993, 1012`) is an error, not a cell that cites nothing.
pub fn try_cited_lines(place: &str) -> Result<Option<(String, Vec<usize>)>, String> {
    let place = place.trim().trim_matches('`');
    // `file.rs: 4` (a space after the colon) shows a line number too: it is an error, never a cell
    // that cites nothing.
    if let Some(i) = place.char_indices().find_map(|(i, c)| {
        (c == ':'
            && place[i + 1..].starts_with(char::is_whitespace)
            && place[i + 1..]
                .trim_start()
                .starts_with(|d: char| d.is_ascii_digit()))
        .then_some(i)
    }) {
        return Err(format!(
            "{place}: a space after the colon at byte {i}: write the line as `file:N`"
        ));
    }
    let Some(colon) = place
        .char_indices()
        .find(|(i, c)| *c == ':' && place[i + 1..].starts_with(|d: char| d.is_ascii_digit()))
        .map(|(i, _)| i)
    else {
        return Ok(None);
    };
    let lines: Vec<usize> = place[colon..]
        .split('/')
        .map(|part| part.trim().trim_start_matches(':').parse::<usize>())
        .collect::<Result<_, _>>()
        .map_err(|_| {
            format!("{place}: the lines cited are not `file:N` or `file:N/:M` (one number each)")
        })?;
    Ok(Some((place[..colon].to_string(), lines)))
}

/// Whether the value cell of an inline row holds at the lines its `where` cell cites: every
/// number and identifier of the value cell is on one of the cited lines (comments do not count),
/// and every cited line holds at least one of them. `source` gives the text of a file (under
/// `src/`). A cell that cites no line is not checked, but one that cites lines it cannot parse
/// is an error.
pub fn inline_cell_holds(
    place: &str,
    value: &str,
    source: &dyn Fn(&str) -> String,
) -> Result<(), String> {
    let Some((file, cited)) = try_cited_lines(place)? else {
        return Ok(());
    };
    // The comments of the file hold no literal: blank them (the lines stay where they are).
    let text = scan(&source(&file)).0;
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

/// `file.rs:`name`` (the `where` cell of an inline row) as (`file.rs`, `name`): the last part of a
/// path (`Chart::events_in`) is the function.
pub fn fn_place(place: &str) -> Option<(String, String)> {
    let (file, rest) = place.split_once(':')?;
    let name = rest.trim().strip_prefix('`')?.strip_suffix('`')?;
    let name = name.rsplit("::").next()?;
    let file = file.trim();
    (!file.is_empty() && !name.is_empty()).then(|| (file.to_string(), name.to_string()))
}

/// The bodies of every `fn name` of a file, with the comments blanked (strings kept).
pub fn fn_bodies(text: &str, name: &str) -> Vec<String> {
    let (clean, mask) = scan(text);
    let mut out = vec![];
    for at in ident_at(&mask, name) {
        let before = mask[..at].trim_end();
        if !before.ends_with("fn") || !is_ident_boundary_before(before, "fn") {
            continue;
        }
        let rest = mask[at + name.len()..].trim_start();
        if !(rest.starts_with('(') || rest.starts_with('<')) {
            continue;
        }
        // The body opens at the first `{` outside the parameters and any `[T; N]`; a `;` there
        // first means a declaration with no body.
        let mut nest = 0i32;
        let mut open = None;
        for (k, ch) in mask[at..].char_indices() {
            match ch {
                '(' | '[' => nest += 1,
                ')' | ']' => nest -= 1,
                '{' if nest <= 0 => {
                    open = Some(at + k);
                    break;
                }
                ';' if nest <= 0 => break,
                _ => {}
            }
        }
        let Some(open) = open else { continue };
        let mut depth = 0i32;
        for (k, ch) in mask[open..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        out.push(clean[open + 1..open + k].to_string());
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// Whether `text` holds every number and constant of `value`.
fn holds_literals(text: &str, value: &str) -> bool {
    let (numbers, idents) = literals(value);
    let (here, names) = literals(text);
    numbers.iter().all(|n| here.contains(n)) && idents.iter().all(|i| names.contains(i))
}

/// [`holds_literals`] for a row that lives. The clause after `=` of a value cell is a conversion of
/// the literal before it (`+-2 frames = 20 ms`), not a literal, and the sign is notation (`sigma 0.5`
/// of a code that writes `-0.5 * x * x`): the numbers are compared by their size.
fn living_row_holds(text: &str, value: &str) -> bool {
    let head = value.split('=').next().unwrap_or(value);
    let (numbers, idents) = literals(head);
    let (here, names) = literals(text);
    numbers
        .iter()
        .all(|n| here.iter().any(|h| h.abs() == n.abs()))
        && idents.iter().all(|i| names.contains(i))
}

/// The original function of an inline entry: where its literal is while the row lives and must
/// not be once the row is deleted. The bodies of every function of that name.
fn original_fn(m: &Migration, env: &Env) -> Result<Vec<String>, String> {
    let id = m.id;
    let (file, name) = fn_place(m.place).ok_or_else(|| {
        format!(
            "{id}: an inline row names its original function (file.rs:`name`), not {:?}",
            m.place
        )
    })?;
    let text = env
        .files
        .read(&format!("src/{file}"))
        .ok_or_else(|| format!("{id}: the original function's file src/{file} does not exist"))?;
    let bodies = fn_bodies(&text, &name);
    if bodies.is_empty() {
        return Err(format!(
            "{id}: src/{file} has no fn {name} (if it moved, change the place of the entry)"
        ));
    }
    Ok(bodies)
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
const FIXED_LABELS: [&str; 10] = [
    "A",
    "B",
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
        if value.trim().is_empty() {
            return Err(format!(
                "frozen ID {id:?} has no value to hold the table to"
            ));
        }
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
    let mut misses: Vec<String> = vec![];
    for m in table {
        let row = row_of(&env.rows, m.id)?;
        let sym = symbol(m.id);
        if m.value.trim().is_empty() {
            return Err(format!("{}: the table has no expected value", m.id));
        }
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
                // A mirror's value cell is its path (`mirror_holds` checks it); the table keeps the
                // frozen number.
                let mirror = matches!(m.dest, Dest::Class(l) if l.starts_with("C (mirror:"));
                if !mirror && row.value != m.value {
                    return Err(format!(
                        "{}: the value cell is {:?}, the table says {:?}",
                        m.id, row.value, m.value
                    ));
                }
                // An inline row's original function is still there (a rename is not a deletion), and
                // it still holds the literals of the value cell (a living row is checked as a
                // deleted one is: the number must be where the row says).
                if is_inline(m.id)
                    && !original_fn(m, env)?
                        .iter()
                        .any(|body| living_row_holds(body, m.value))
                {
                    misses.push(format!(
                        "{}: {:?} no longer holds {:?} (a living inline row needs its literals in its function)",
                        m.id, m.place, m.value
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
                if is_inline(m.id) {
                    // The row is gone: its literal must be gone from its original function too.
                    if literals(m.value) == (vec![], vec![]) {
                        return Err(format!(
                            "{}: the value {:?} names no literal",
                            m.id, m.value
                        ));
                    }
                    if original_fn(m, env)?
                        .iter()
                        .any(|body| holds_literals(body, m.value))
                    {
                        return Err(format!(
                            "{}: deleted, but {:?} still holds {:?}",
                            m.id, m.place, m.value
                        ));
                    }
                } else {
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
    if misses.is_empty() {
        Ok(())
    } else {
        Err(misses.join("\n"))
    }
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
            if !m.value.is_empty() && held.contains(m.value) {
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

/// Whether `body` has a Markdown table row (outside a code fence) whose first cell is `id`, in
/// backticks or not. Mentioning the ID in prose does not make a row.
fn has_table_row(body: &str, id: &str) -> bool {
    let mut fenced = false;
    body.lines().any(|line| {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        let line = line.trim_start();
        !fenced
            && line.starts_with('|')
            && line[1..]
                .split('|')
                .next()
                .is_some_and(|cell| unwrap_ticks(cell.trim()) == id)
    })
}

/// Whether the section of `file#anchor` among `ev` has a table row for the ID
/// (`P5-PARAMS.md#guards` has a row whose first cell is the constant).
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
            return if has_table_row(&body, m.id) {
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
                let (file, _) = try_cited_lines(&row.place)
                    .map_err(|e| format!("{id}: {e}"))?
                    .ok_or_else(|| format!("{id}: its cell cites no `file:line`"))?;
                if !env.compat_files.iter().any(|f| *f == file) {
                    return Err(format!("{id}: {file} is not a file compat_v1 builds on"));
                }
                let read = |f: &str| env.files.read(&format!("src/{f}")).unwrap_or_default();
                inline_cell_holds(&row.place, &row.value, &read).map_err(|e| format!("{id}: {e}"))
            } else {
                // A reference, not the line that declares the constant and not a comment: a file
                // compat_v1 builds on uses it, or a test of the evidence (which names it) pins it.
                let sym = symbol(id);
                let read = env.compat_files.iter().any(|f| {
                    env.files
                        .read(&format!("src/{f}"))
                        .is_some_and(|t| references_symbol(&t, sym))
                });
                if read || ev.iter().any(|p| p.starts_with("test:")) {
                    Ok(())
                } else {
                    Err(format!(
                        "{id}: no file compat_v1 builds on uses {sym} (its declaration and comments do not count), and no test: evidence names it"
                    ))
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
            if is_inline(id) {
                // An inline row: the test names its function or constant, and the cell holds.
                let row = row.ok_or_else(|| format!("{id}: no row"))?;
                let syms = inline_symbols(row, env.files);
                if syms.is_empty() {
                    return Err(format!(
                        "{id}: the row names no function or constant to find"
                    ));
                }
                if !syms.iter().any(|s| has_ident(&body, s)) {
                    return Err(format!("{id}: the body of {test} names none of {syms:?}"));
                }
                let read = |f: &str| env.files.read(&format!("src/{f}")).unwrap_or_default();
                inline_cell_holds(&row.place, &row.value, &read)
                    .map_err(|e| format!("{id}: {e}"))?;
            } else if !names_id(&body, id) {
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
        "A" | "B" => {
            // A library or paper source: the section of P5-SOURCES.md that quotes it.
            let mut found = false;
            for part in ev {
                if let Some(arg) = part.strip_prefix("anchor:P5-SOURCES.md#") {
                    let md = env.files.read("P5-SOURCES.md").unwrap_or_default();
                    section(&md, arg).map_err(|e| format!("{id}: P5-SOURCES.md: {e}"))?;
                    found = true;
                }
            }
            if found {
                Ok(())
            } else {
                Err(format!(
                    "{id}: a class {word} row needs an anchor:P5-SOURCES.md#... evidence"
                ))
            }
        }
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

/// Whether the code of `text` (comments blanked) uses `sym` anywhere but in the line that declares
/// it (`const SYM`, `static SYM`, `fn sym`).
fn references_symbol(text: &str, sym: &str) -> bool {
    let (clean, _) = scan(text);
    clean.lines().any(|line| {
        ident_at(line, sym).into_iter().any(|at| {
            let word = line[..at]
                .trim_end()
                .rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .next()
                .unwrap_or("");
            !matches!(word, "const" | "static" | "fn")
        })
    })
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
    if row.value != path && !row.value.starts_with(&format!("{path} as ")) {
        return Err(format!(
            "{id}: the value cell {:?} is not the path {path:?} [as T]",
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
        // The audit finds the number where it is used, whatever its sign (`-0.5 * x` for 0.5).
        numbers
            .iter()
            .any(|n| here.iter().any(|h| h.abs() == n.abs()))
            || idents.iter().any(|i| names.contains(i))
    } else if id.contains('.') && !id.contains("::") {
        has_ident(line, id.rsplit('.').next().unwrap_or(id))
    } else {
        has_ident(line, symbol(id))
    }
}

/// The `path:line` tokens of a cell: `src/back.rs:25`, `runtime.toml:12`.
pub fn place_tokens(cell: &str) -> Vec<(String, usize)> {
    // `a.rs: 4` is the line 4 of `a.rs`, as `a.rs:4` is (it is not skipped for its space).
    let cell = cell.replace(".rs: ", ".rs:").replace(".toml: ", ".toml:");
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

// ---- Wave A migration (TASK-4.39): a second table on top of the frozen P5 one ----

/// What a Wave A entry says happened to an ID that was still `keep-none` at the end of Phase 5.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WaveKind {
    /// The row gets a class label because of new evidence (a source or a derivation).
    NewEvidence,
    /// The row is removed because its value is now the value of `parent` (nothing is sourced).
    Dedup,
    /// The row stays `none` and its value changes (a declared, tested behaviour change).
    ValueChange,
}

/// One declared move of Wave A. `FROZEN_NONE` and the P5 table are never edited: every change
/// after Phase 5 is listed here, with its evidence, the test that pins it and the commit.
#[derive(Debug, Clone, Copy)]
pub struct WaveA {
    pub id: &'static str,
    pub kind: WaveKind,
    /// `Class(label)` for new evidence, `Delete` for a dedup, `KeepNone(reason)` for a value change.
    pub dest: Dest,
    /// The value after the move (`""` for a dedup).
    pub value: &'static str,
    /// The surviving row a dedup folds into (`""` for the other kinds).
    pub parent: &'static str,
    /// `;`-separated evidence as in [`Migration::evidence`]; it must name a `test:`.
    pub evidence: &'static str,
    /// The commit that makes the move (hex hash, 7 to 40 digits).
    pub commit: &'static str,
}

/// Rule W: the Wave A table is a set of declared, evidenced moves of IDs that were `keep-none` at
/// Phase 5, and nothing else. `p5` is the crate's P5 table.
pub fn wave_a_table_holds(wave: &[WaveA], p5: &[Migration], env: &Env) -> Result<(), String> {
    let mut seen: Vec<&str> = vec![];
    for w in wave {
        let id = w.id;
        if seen.contains(&id) {
            return Err(format!("{id}: is declared twice in the Wave A table"));
        }
        seen.push(id);
        let base = p5
            .iter()
            .find(|m| m.id == id)
            .ok_or_else(|| format!("{id}: is not an ID of the P5 table"))?;
        if !matches!(base.dest, Dest::KeepNone(_)) {
            return Err(format!("{id}: had already left `none` at Phase 5"));
        }
        let hash = w.commit;
        if !((7..=40).contains(&hash.len()) && hash.chars().all(|c| c.is_ascii_hexdigit())) {
            return Err(format!("{id}: {hash:?} is not a commit hash"));
        }
        let ev = parts(w.evidence);
        if !ev.iter().any(|p| p.starts_with("test:")) {
            return Err(format!("{id}: a Wave A move names the test that pins it"));
        }
        if ev.contains(&PENDING) {
            return Err(format!("{id}: a Wave A move needs evidence, not `pending`"));
        }
        match (w.kind, w.dest) {
            (WaveKind::NewEvidence, Dest::Class(label)) => {
                if class_word_of(label) == "none" {
                    return Err(format!("{id}: new evidence gives a class, not `none`"));
                }
                if w.value.is_empty() || !w.parent.is_empty() {
                    return Err(format!("{id}: new evidence has a value and no parent"));
                }
            }
            (WaveKind::ValueChange, Dest::KeepNone(reason)) => {
                if reason == PENDING || w.value.is_empty() || w.value == base.value {
                    return Err(format!(
                        "{id}: a value change has a reason, and a value other than {:?}",
                        base.value
                    ));
                }
                if !w.parent.is_empty() {
                    return Err(format!("{id}: a value change has no parent"));
                }
            }
            (WaveKind::Dedup, Dest::Delete) => {
                if w.parent.is_empty() || !w.value.is_empty() {
                    return Err(format!(
                        "{id}: a dedup names the parent row it folds into and has no value"
                    ));
                }
                if wave
                    .iter()
                    .any(|o| o.id == w.parent && o.dest == Dest::Delete)
                {
                    return Err(format!("{id}: the parent {} is itself deleted", w.parent));
                }
            }
            _ => {
                return Err(format!(
                    "{id}: the kind {:?} does not go with the destination {:?}",
                    w.kind, w.dest
                ));
            }
        }
        // The evidence resolves: for a dedup the test names the surviving parent row.
        if w.kind == WaveKind::Dedup {
            for part in &ev {
                let m = Migration {
                    id: w.parent,
                    dest: Dest::KeepNone(PENDING),
                    value: "",
                    evidence: w.evidence,
                    place: "",
                };
                evidence_part_ok(part, &m, env)?;
            }
        } else {
            let m = Migration {
                id,
                dest: w.dest,
                value: w.value,
                evidence: w.evidence,
                place: base.place,
            };
            evidence_and_labels_hold(&[m], env)?;
        }
    }
    Ok(())
}

/// The P5 table with the Wave A moves laid over it: what the ledger checks hold the code and
/// `PARAMS.md` to. `p5` and `FROZEN_NONE` are never edited; an ID of `wave` takes the destination,
/// value and evidence the Wave A entry declares (a dedup keeps the P5 value, which is the literal
/// that must be gone, and names its commit as evidence: the test that pins it names the surviving
/// parent and is held by [`wave_a_table_holds`]).
pub fn effective_migrations(p5: &[Migration], wave: &[WaveA]) -> Vec<Migration> {
    p5.iter()
        .map(|m| match wave.iter().find(|w| w.id == m.id) {
            None => *m,
            Some(w) => match w.kind {
                WaveKind::Dedup => Migration {
                    dest: Dest::Delete,
                    evidence: w.commit_evidence(),
                    ..*m
                },
                WaveKind::NewEvidence | WaveKind::ValueChange => Migration {
                    dest: w.dest,
                    value: w.value,
                    evidence: w.evidence,
                    ..*m
                },
            },
        })
        .collect()
}

impl WaveA {
    /// `commit:HASH` of this entry, as the evidence of a deleted row.
    fn commit_evidence(&self) -> &'static str {
        // The commit is a `&'static str` of hex digits; evidence strings are built once per run.
        Box::leak(format!("commit:{}", self.commit).into_boxed_str())
    }
}

fn class_word_of(label: &str) -> &str {
    label.split(" (").next().unwrap_or(label).trim()
}

/// The `(ID, value)` pairs a Wave A value change makes legal for a `none` row.
pub fn wave_a_none_values(wave: &[WaveA]) -> Vec<(String, String)> {
    wave.iter()
        .filter(|w| w.kind == WaveKind::ValueChange)
        .map(|w| (w.id.to_string(), w.value.to_string()))
        .collect()
}

/// How many rows leave class `none` in Wave A (new evidence or a dedup).
pub fn wave_a_left_none(wave: &[WaveA]) -> usize {
    wave.iter()
        .filter(|w| matches!(w.kind, WaveKind::NewEvidence | WaveKind::Dedup))
        .count()
}

// ---- Wave B migration (TASK-4.39): policy-frozen fields that a pre-registered fit unfreezes ----

/// The only source label of a Wave B move.
pub const WAVE_B_FROM: &str = "C (policy-frozen: v1_frozen)";
/// The only destination label of a Wave B move.
pub const WAVE_B_DEST: &str = "D (fit)";

/// One declared move of Wave B: a `Params` field that was `C (policy-frozen: v1_frozen)` takes a
/// fitted default and becomes `D (fit)`. `Params::v1_frozen()` does not change. It is no move
/// out of class `none`, so [`waves_left_none`] counts it as 0.
#[derive(Debug, Clone, Copy)]
pub struct WaveB {
    pub id: &'static str,
    /// The class the row leaves; it must be [`WAVE_B_FROM`].
    pub from: &'static str,
    /// The class the row gets; it must be `Class(`[`WAVE_B_DEST`]`)`.
    pub dest: Dest,
    /// The fitted default.
    pub value: &'static str,
    /// `;`-separated evidence: `anchor:P5-PARAMS.md#wave-b-<field>` and `test:<name>`, where the
    /// body of the test names the field.
    pub evidence: &'static str,
    /// The commit that makes the move (hex hash, 7 to 40 digits).
    pub commit: &'static str,
}

/// Rule W-B: the Wave B table is a set of declared, evidenced moves of fields that stand in the
/// effective table (P5 and Wave A) as `C (policy-frozen: v1_frozen)`, and nothing else.
pub fn wave_b_table_holds(
    wave_b: &[WaveB],
    effective: &[Migration],
    env: &Env,
) -> Result<(), String> {
    let mut seen: Vec<&str> = vec![];
    for w in wave_b {
        let id = w.id;
        if seen.contains(&id) {
            return Err(format!("{id}: is declared twice in the Wave B table"));
        }
        seen.push(id);
        if w.from != WAVE_B_FROM {
            return Err(format!(
                "{id}: a Wave B move leaves {WAVE_B_FROM:?}, not {:?}",
                w.from
            ));
        }
        if w.dest != Dest::Class(WAVE_B_DEST) {
            return Err(format!("{id}: a Wave B move gets {WAVE_B_DEST:?}"));
        }
        let base = effective
            .iter()
            .find(|m| m.id == id)
            .ok_or_else(|| format!("{id}: is not an ID of the effective table"))?;
        if base.dest != Dest::Class(WAVE_B_FROM) {
            return Err(format!(
                "{id}: is not {WAVE_B_FROM:?} in the effective table"
            ));
        }
        if w.value.is_empty() || w.value == base.value {
            return Err(format!(
                "{id}: a Wave B move has a value other than {:?}",
                base.value
            ));
        }
        let hash = w.commit;
        if !((7..=40).contains(&hash.len()) && hash.chars().all(|c| c.is_ascii_hexdigit())) {
            return Err(format!("{id}: {hash:?} is not a commit hash"));
        }
        let ev = parts(w.evidence);
        if ev.contains(&PENDING) {
            return Err(format!("{id}: a Wave B move needs evidence, not `pending`"));
        }
        let anchor = format!("anchor:P5-PARAMS.md#wave-b-{}", symbol(id));
        if !ev.contains(&anchor.as_str()) {
            return Err(format!("{id}: a Wave B move names `{anchor}`"));
        }
        if !ev.iter().any(|p| p.starts_with("test:")) {
            return Err(format!("{id}: a Wave B move names the test that pins it"));
        }
        let m = Migration {
            id,
            dest: w.dest,
            value: w.value,
            evidence: w.evidence,
            place: base.place,
        };
        // Each part resolves; a test must name the field in its body (`names_id`).
        for part in &ev {
            evidence_part_ok(part, &m, env)?;
        }
    }
    Ok(())
}

/// The effective table of P5 and Wave A with the Wave B moves laid over it.
pub fn effective_migrations_waves(
    p5: &[Migration],
    wave_a: &[WaveA],
    wave_b: &[WaveB],
) -> Vec<Migration> {
    effective_migrations(p5, wave_a)
        .into_iter()
        .map(|m| match wave_b.iter().find(|w| w.id == m.id) {
            None => m,
            Some(w) => Migration {
                dest: w.dest,
                value: w.value,
                evidence: w.evidence,
                ..m
            },
        })
        .collect()
}

/// How many rows the waves move out of class `none`: the entries whose source is a `none` row
/// (`Dest::KeepNone`) and whose destination is not. A Wave B move starts from a `C` row, so Wave B
/// adds 0 (a `C` to `D` move does not reduce `none`).
pub fn waves_left_none(wave_a: &[WaveA], wave_b: &[WaveB], p5: &[Migration]) -> usize {
    let after_a = effective_migrations(p5, wave_a);
    let from_b = wave_b
        .iter()
        .filter(|w| {
            matches!(dest_of(&after_a, w.id), Some(Dest::KeepNone(_)))
                && !matches!(w.dest, Dest::KeepNone(_))
        })
        .count();
    wave_a_left_none(wave_a) + from_b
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

    const PARAMS_MD: &str = "# P5\n\n## Guards\n\n| CLS | 1 | 0 |\n| `the clamp` | 2 | 0 |\n\n## E-trace\n\n## Audit\n\nfine\n\n## G1\n\nbody\n";

    fn mem_md(md: &str, f_rs: &str) -> Mem {
        Mem::new(&[
            ("src/a.rs", A_RS),
            ("src/f.rs", f_rs),
            ("tests/t.rs", TESTS_RS),
            ("P5-PARAMS.md", md),
            (
                "P5-SOURCES.md",
                "# S\n\n## Rows\n\n### `HOP`\n\nthe paper says 220\n\n### `Empty`\n\n## Last\n\nx\n",
            ),
            ("docs/scenes.md", "a\nthe width is 256\n"),
        ])
    }

    fn mem() -> Mem {
        mem_md(PARAMS_MD, "pub const HOP: usize = 220;\n")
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
        // An inline row has its expected value and its original function: an empty value, or no
        // function, is a hole, not a row with nothing to check.
        let inline = [pending("the lag", "2 frames back").at("a.rs:`pick`")];
        assert_eq!(destinations_hold(&inline, &env), Ok(()));
        let e = destinations_hold(&[pending("the lag", "").at("a.rs:`pick`")], &env).unwrap_err();
        assert!(e.contains("no expected value"), "{e}");
        let e = destinations_hold(&[pending("KEEP", "")], &env).unwrap_err();
        assert!(e.contains("no expected value"), "{e}");
        let e = destinations_hold(&[pending("the lag", "2 frames back")], &env).unwrap_err();
        assert!(e.contains("original function"), "{e}");
        let e =
            covers_every_frozen_id_once(&[pending("A", "")], &frozen(&[("A", "")])).unwrap_err();
        assert!(e.contains("no value"), "{e}");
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
        let inline = [delete("the lag", "2 frames back", "x").at("a.rs:`pick`")];
        let e = destinations_hold(&inline, &env_of(&files, &[])).unwrap_err();
        assert!(e.contains("row is still"), "{e}");
        // Gone with its row, and its literal gone from the original function.
        let moved_on = Mem::new(&[("src/a.rs", "fn pick() { let lag = 3; }\n")]);
        let env_gone = Env {
            rows: vec![],
            ..env_of(&moved_on, &[])
        };
        assert_eq!(destinations_hold(&inline, &env_gone), Ok(()), "gone");
    }

    #[test]
    fn rule_3_a_deleted_inline_row_leaves_no_literal_in_its_function() {
        let inline = [delete("the lag", "2 frames back", "x").at("a.rs:`pick`")];
        let gone = |a_rs: &str| {
            let files = Mem::new(&[("src/a.rs", a_rs)]);
            let env = Env {
                rows: vec![],
                ..env_of(&files, &[])
            };
            destinations_hold(&inline, &env)
        };
        // Row deleted, value left in the function: refused.
        let e = gone("fn pick() { let lag = 2; }\n").unwrap_err();
        assert!(e.contains("still holds"), "{e}");
        // ... also when the only trace is in a long function with other numbers.
        let e = gone("fn pick() {\n    let a = 7;\n    let lag = 2;\n}\n").unwrap_err();
        assert!(e.contains("still holds"), "{e}");
        // A mention in a comment is not the literal.
        assert_eq!(gone("fn pick() { let lag = 3; } // was 2\n"), Ok(()));
        // A signature with `[T; N]` still has its body; a declaration with none is not a function.
        let e = gone("fn pick(x: &[f64]) -> [f64; 2] { let lag = 2; [0.0; 2] }\n").unwrap_err();
        assert!(e.contains("still holds"), "{e}");
        let e = gone("trait T { fn pick(&self); }\n").unwrap_err();
        assert!(e.contains("has no fn pick"), "{e}");
        // The function renamed, or the file gone: the place must be updated, not skipped.
        let e = gone("fn pick_it() { let lag = 2; }\n").unwrap_err();
        assert!(e.contains("has no fn pick"), "{e}");
        let files = Mem::new(&[]);
        let env = Env {
            rows: vec![],
            ..env_of(&files, &[])
        };
        let e = destinations_hold(&inline, &env).unwrap_err();
        assert!(e.contains("does not exist"), "{e}");
        // No original function named: refused.
        let files = Mem::new(&[("src/a.rs", "fn pick() { let lag = 3; }\n")]);
        let env = Env {
            rows: vec![],
            ..env_of(&files, &[])
        };
        let no_place = [delete("the lag", "2 frames back", "x")];
        let e = destinations_hold(&no_place, &env).unwrap_err();
        assert!(e.contains("original function"), "{e}");
    }

    #[test]
    fn rule_2_source_and_docs_changed_together_are_still_refused() {
        // The table holds the frozen value and the function; changing the code and the row of
        // PARAMS.md to agree with each other does not agree with the table, and neither does
        // a row dropped after the code changed.
        let table = [pending("the clamp", "clamp(0.05, 1.0)").at("a.rs:`other`")];
        let files = mem();
        let env = env_of(&files, &[]);
        assert_eq!(destinations_hold(&table, &env), Ok(()));
        // Both changed: the code to 0.07 and the cell to say so.
        let changed = Mem::new(&[("src/a.rs", &A_RS.replace("0.05", "0.07"))]);
        let mut env2 = env_of(&changed, &[]);
        env2.rows.iter_mut().for_each(|r| {
            if r.name == "the clamp" {
                r.value = "clamp(0.07, 1.0)".to_string();
            }
        });
        let e = destinations_hold(&table, &env2).unwrap_err();
        assert!(e.contains("the table says"), "{e}");
        // The code changed and the row was dropped from PARAMS.md, the entry still pending.
        let mut env3 = env_of(&changed, &[]);
        env3.rows.retain(|r| r.name != "the clamp");
        let e = destinations_hold(&table, &env3).unwrap_err();
        assert!(e.contains("no row"), "{e}");
        // The code changed and the entry was turned into a deletion while the row stayed.
        let gone = [delete("the clamp", "clamp(0.05, 1.0)", "x").at("a.rs:`other`")];
        let e = destinations_hold(&gone, &env_of(&changed, &[])).unwrap_err();
        assert!(e.contains("row is still"), "{e}");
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
    fn a_living_inline_row_keeps_its_literals_in_its_function() {
        let body = "let a = x.saturating_sub(2); let k = (-0.5 * v * v).exp(); let n = 4.0;";
        assert!(living_row_holds(body, "+-2 frames = 20 ms"));
        assert!(living_row_holds(body, "sigma 0.5 of the half-width"));
        assert!(living_row_holds(body, "4 beats"));
        // A literal that is not there, in the head of the cell (not after the `=`).
        assert!(!living_row_holds(body, "+-3 frames = 20 ms"));
        assert!(!living_row_holds(body, "7 beats"));
    }

    #[test]
    fn rule_6_a_space_after_the_colon_is_an_error_not_a_cell_that_cites_nothing() {
        let file = "fn a() {\n    y(0.4);\n}\n";
        let src = |_: &str| file.to_string();
        let e = inline_cell_holds("a.rs: 2", "0.4", &src).unwrap_err();
        assert!(e.contains("space after the colon"), "{e}");
        assert!(inline_cell_holds("a.rs:2", "0.4", &src).is_ok());
        // The audit reads `a.rs: 4` as the line 4 of `a.rs`.
        assert_eq!(
            place_tokens("src/a.rs: 4, src/b.rs:5"),
            vec![("src/a.rs".to_string(), 4), ("src/b.rs".to_string(), 5)]
        );
    }

    #[test]
    fn rule_6_a_cell_that_shows_a_line_number_it_cannot_parse_is_an_error() {
        let file = "fn a() {\n    x.clamp(0.0, 1.0);\n    y(0.4);\n    z(0.15);\n}\n";
        let src = |_: &str| file.to_string();
        for bad in [
            "a.rs:3-4",
            "a.rs:3, 4",
            "a.rs:3/:x",
            "a.rs:3 (the clamp)",
            "a.rs:3/",
        ] {
            let e = inline_cell_holds(bad, "0.4", &src).unwrap_err();
            assert!(e.contains("not `file:N`"), "{bad}: {e}");
            assert!(try_cited_lines(bad).is_err(), "{bad}");
        }
        assert_eq!(
            try_cited_lines("a.rs:3/:4"),
            Ok(Some(("a.rs".to_string(), vec![3, 4])))
        );
        assert_eq!(try_cited_lines("a.rs:`pick`"), Ok(None));
        assert_eq!(try_cited_lines("chart.rs (`f`)"), Ok(None));
    }

    #[test]
    fn rule_6_comments_signs_and_exponents_are_read_as_the_code_means_them() {
        let src = |t: &'static str| move |_: &str| t.to_string();
        // A number in a comment is not on the line.
        let commented = "fn a() {\n    y(0.4); // was 0.15\n}\n";
        assert!(inline_cell_holds("a.rs:2", "0.4", &src(commented)).is_ok());
        assert!(inline_cell_holds("a.rs:2", "0.15", &src(commented)).is_err());
        assert!(inline_cell_holds("a.rs:2", "0.4, 0.15", &src(commented)).is_err());
        let block = "fn a() {\n    y(/* 0.15 */ 0.4);\n}\n";
        assert!(inline_cell_holds("a.rs:2", "0.15", &src(block)).is_err());
        // Scientific notation is one number, with its sign.
        assert_eq!(literals("1e-9").0, [1e-9]);
        assert_eq!(literals("2E+3, 5e4, 1.5e2").0, [2000.0, 50000.0, 150.0]);
        assert_eq!(literals("1e").0, [1.0]);
        let sci = "fn a() {\n    let floor = 1e-9;\n}\n";
        assert!(inline_cell_holds("a.rs:2", "1e-9", &src(sci)).is_ok());
        assert!(inline_cell_holds("a.rs:2", "9", &src(sci)).is_err());
        assert!(inline_cell_holds("a.rs:2", "1", &src(sci)).is_err());
        assert!(inline_cell_holds("a.rs:2", "1e-8", &src(sci)).is_err());
        // A sign is part of the number; a subtraction is not.
        assert_eq!(literals("x.max(-0.5)").0, [-0.5]);
        assert_eq!(literals("a = -3.0, b = 4").0, [-3.0, 4.0]);
        assert_eq!(literals("(feel - 3) / 4").0, [3.0, 4.0]);
        assert_eq!(literals("x-3 + f(y)-4 + [z]-5").0, [3.0, 4.0, 5.0]);
        assert_eq!(literals("+-2 frames").0, [2.0], "plus or minus");
        let signed = "fn a() {\n    let k = x * 0.5;\n    let m = x.max(-0.5);\n}\n";
        assert!(inline_cell_holds("a.rs:2", "-0.5", &src(signed)).is_err());
        assert!(inline_cell_holds("a.rs:2", "0.5", &src(signed)).is_ok());
        assert!(inline_cell_holds("a.rs:3", "-0.5", &src(signed)).is_ok());
        assert!(inline_cell_holds("a.rs:3", "0.5", &src(signed)).is_err());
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
    fn class_a_and_b_name_a_section_of_p5_sources_that_is_not_empty() {
        let files = mem();
        let env = env_of(&files, &[]);
        for word in ["A", "B"] {
            assert!(new_label_ok(word).is_ok(), "{word}");
            assert!(is_class_for(word, Some(Dest::Class(word))), "{word}");
            let t = |ev: &'static str| [class("CLS", word, "2", ev)];
            assert_eq!(
                evidence_and_labels_hold(&t("anchor:P5-SOURCES.md#hop"), &env),
                Ok(()),
                "{word}"
            );
            let e = evidence_and_labels_hold(&t("commit:abcdef0"), &env).unwrap_err();
            assert!(e.contains("anchor:P5-SOURCES.md"), "{e}");
            // The anchor is in another file: not a source.
            let e = evidence_and_labels_hold(&t("anchor:P5-PARAMS.md#g1"), &env).unwrap_err();
            assert!(e.contains("anchor:P5-SOURCES.md"), "{e}");
            let e = evidence_and_labels_hold(&t("anchor:P5-SOURCES.md#empty"), &env).unwrap_err();
            assert!(e.contains("is empty"), "{e}");
            let e = evidence_and_labels_hold(&t("anchor:P5-SOURCES.md#nothing"), &env).unwrap_err();
            assert!(e.contains("no heading"), "{e}");
        }
        // Not a label of the new classes with a note.
        assert!(new_label_ok("A (library)").is_err());
    }

    #[test]
    fn an_inline_row_can_be_a_structural_or_guard_row() {
        let files = mem();
        let env = env_of(&files, &[]);
        let ok = |t: Migration| assert_eq!(evidence_and_labels_hold(&[t], &env), Ok(()), "{t:?}");
        let bad = |t: Migration, needle: &str| {
            let e = evidence_and_labels_hold(&[t], &env).unwrap_err();
            assert!(e.contains(needle), "{e}");
        };
        let guards = "anchor:P5-PARAMS.md#guards";
        // `the clamp` cites a line of `other`, which `pins_nothing` calls.
        ok(class(
            "the clamp",
            "C (guard: pins_nothing)",
            "clamp(0.05, 1.0)",
            guards,
        ));
        ok(class(
            "the clamp",
            "C (structural: pins_nothing)",
            "clamp(0.05, 1.0)",
            "commit:abcdef0",
        ));
        // `the lag` cites the function `pick`.
        ok(class(
            "the lag",
            "C (structural: pins_lag)",
            "2 frames back",
            "commit:abcdef0",
        ));
        bad(
            class(
                "the clamp",
                "C (structural: pins_cls)",
                "clamp(0.05, 1.0)",
                "commit:abcdef0",
            ),
            "names none of",
        );
        // A guard with no row of its own in the section.
        bad(
            class("the lag", "C (guard: pins_lag)", "2 frames back", guards),
            "has no row for it",
        );
        // The cell must hold at the cited line.
        let mut moved = env_of(&files, &[]);
        moved.rows.iter_mut().for_each(|r| {
            if r.name == "the clamp" {
                r.place = "a.rs:6".to_string();
            }
        });
        let t = class(
            "the clamp",
            "C (structural: pins_nothing)",
            "clamp(0.05, 1.0)",
            "commit:abcdef0",
        );
        let e = evidence_and_labels_hold(&[t], &moved).unwrap_err();
        assert!(e.contains("holds none of the value"), "{e}");
    }

    #[test]
    fn a_guard_or_e_trace_needs_a_table_row_not_a_mention_in_prose() {
        let run = |md: &str, id: &'static str, label: &'static str, ev: &'static str| {
            let files = mem_md(md, "pub const HOP: usize = 220;\n");
            let env = env_of(&files, &[]);
            evidence_and_labels_hold(&[class(id, label, "2", ev)], &env)
        };
        let g = "anchor:P5-PARAMS.md#guards";
        let e = "anchor:P5-PARAMS.md#e-trace";
        // The row is a table row of the section.
        assert_eq!(
            run(
                "## Guards\n\n| `CLS` | 1 |\n",
                "CLS",
                "C (guard: pins_cls)",
                g
            ),
            Ok(())
        );
        assert_eq!(
            run(
                "## E-trace\n\n| CLS | x |\n",
                "CLS",
                "E (pending hand test)",
                e
            ),
            Ok(())
        );
        // The ID in the skeleton's prose: no row.
        for md in [
            "## Guards\n\nRows to come: `CLS`.\n",
            "## Guards\n\nPending: CLS is a guard.\n",
            "## Guards\n\n| name | note |\n|---|---|\n| other | CLS |\n",
            "## Guards\n\n- | CLS | in a list\n",
            "## Guards\n\n```\n| CLS | 1 |\n```\n",
            "## Guards\n\n| CLS_MORE | 1 |\n",
        ] {
            let err = run(md, "CLS", "C (guard: pins_cls)", g).unwrap_err();
            assert!(err.contains("has no row for it"), "{md:?}: {err}");
        }
        let err = run(
            "## E-trace\n\nCLS is traced below.\n",
            "CLS",
            "E (pending hand test)",
            e,
        )
        .unwrap_err();
        assert!(err.contains("has no row for it"), "{err}");
    }

    #[test]
    fn a_compat_v1_contract_needs_a_real_reference_not_its_own_declaration() {
        let run = |f_rs: &str, ev: &'static str| {
            let files = mem_md(PARAMS_MD, f_rs);
            let env = env_of(&files, &[]);
            evidence_and_labels_hold(&[class("HOP", "C (contract: compat_v1)", "220", ev)], &env)
        };
        let commit = "commit:abcdef0";
        // The constant's own declaration, and a comment, are not a reference.
        for f_rs in [
            "pub const HOP: usize = 220;\n",
            "pub const HOP: usize = 220;\n// HOP is read by the extractor\n",
            "pub const HOP: usize = 220; /* HOP */\n",
            "pub(crate) static HOP: usize = 220;\n",
            "fn HOP() {}\n",
        ] {
            let e = run(f_rs, commit).unwrap_err();
            assert!(e.contains("uses HOP"), "{f_rs:?}: {e}");
        }
        // A use in code is one.
        assert_eq!(
            run(
                "pub const HOP: usize = 220;\nfn f() -> usize { HOP * 2 }\n",
                commit
            ),
            Ok(())
        );
        // So is a test that names it.
        assert_eq!(
            run("pub const HOP: usize = 220;\n", "test:pins_hop"),
            Ok(())
        );
        // The declaration may be elsewhere, the file only reads it.
        assert_eq!(run("let h = HOP;\n", commit), Ok(()));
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

    #[test]
    fn rule_w_the_audit_follows_the_effective_table() {
        let files = mem();
        let p5 = [
            pending("KEEP", "1"),
            pending("CLS", "2"),
            pending("GONE", "1"),
        ];
        let ids: Vec<String> = ["KEEP", "CLS", "GONE"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let values = BTreeMap::new();
        let head = "# P5\n\n## Audit\n\n| ID | crate | declared at | consumers | masked |\n|---|---|---|---|---|\n";
        let md = format!(
            "{head}| `KEEP` | c | `src/a.rs:1` | what it does: `src/a.rs:1` (f) | no |\n\
             | `CLS` | c | `src/a.rs:2` | no consumer found | no |\n\
             | `GONE` | c | deleted (was `src/a.rs:9`) | no consumer found | no |\n"
        );
        // A legal dedup of GONE: the audit says `deleted`, which the raw P5 table (still `none`)
        // does not accept, and the effective one does.
        let mut dedup = wave(WaveKind::Dedup, "GONE", Dest::Delete, "");
        dedup.parent = "CLS";
        assert!(audit_holds(&md, &ids, &p5, &values, &files).is_err());
        let eff = effective_migrations(&p5, &[dedup]);
        assert_eq!(audit_holds(&md, &ids, &eff, &values, &files), Ok(()));
        // A legal value change keeps its symbol where the audit says it is declared.
        let change = wave(
            WaveKind::ValueChange,
            "KEEP",
            Dest::KeepNone("no truth: x"),
            "4",
        );
        let eff = effective_migrations(&p5, &[change, dedup]);
        assert_eq!(audit_holds(&md, &ids, &eff, &values, &files), Ok(()));
    }

    fn wave(kind: WaveKind, id: &'static str, dest: Dest, value: &'static str) -> WaveA {
        WaveA {
            id,
            kind,
            dest,
            value,
            parent: "",
            evidence: "test:pins_cls",
            commit: "abcdef0",
        }
    }

    #[test]
    fn rule_w_wave_a_moves_are_declared_and_evidenced() {
        let files = mem();
        let env = env_of(&files, &[]);
        let p5 = [
            pending("CLS", "2"),
            pending("KEEP", "1"),
            pending("REASON", "3"),
        ];
        assert_eq!(
            wave_a_table_holds(&[], &p5, &env),
            Ok(()),
            "an empty table is fine"
        );
        let class_move = wave(
            WaveKind::NewEvidence,
            "CLS",
            Dest::Class("C (structural: pins_cls)"),
            "2",
        );
        assert_eq!(wave_a_table_holds(&[class_move], &p5, &env), Ok(()));
        assert_eq!(wave_a_left_none(&[class_move]), 1);
        // A value change keeps the row `none` and declares the new value.
        let change = wave(
            WaveKind::ValueChange,
            "CLS",
            Dest::KeepNone("no truth: x"),
            "3",
        );
        assert_eq!(wave_a_table_holds(&[change], &p5, &env), Ok(()));
        assert_eq!(
            wave_a_none_values(&[change]),
            [("CLS".to_string(), "3".to_string())]
        );
        assert_eq!(wave_a_left_none(&[change]), 0);
        let same = wave(
            WaveKind::ValueChange,
            "CLS",
            Dest::KeepNone("no truth: x"),
            "2",
        );
        assert!(
            wave_a_table_holds(&[same], &p5, &env).is_err(),
            "no change of value"
        );
        // A dedup folds into a parent that a test names; it is not new evidence.
        let mut dedup = wave(WaveKind::Dedup, "KEEP", Dest::Delete, "");
        dedup.parent = "CLS";
        assert_eq!(wave_a_table_holds(&[dedup], &p5, &env), Ok(()));
        assert_eq!(wave_a_left_none(&[dedup]), 1);
        let mut orphan = dedup;
        orphan.parent = "";
        assert!(
            wave_a_table_holds(&[orphan], &p5, &env).is_err(),
            "a dedup needs a parent"
        );
        // Undeclared or unevidenced moves are refused.
        let unknown = wave(
            WaveKind::NewEvidence,
            "NOPE",
            Dest::Class("C (structural: pins_cls)"),
            "2",
        );
        assert!(
            wave_a_table_holds(&[unknown], &p5, &env)
                .unwrap_err()
                .contains("not an ID")
        );
        let twice = [class_move, class_move];
        assert!(
            wave_a_table_holds(&twice, &p5, &env)
                .unwrap_err()
                .contains("twice")
        );
        let mut no_test = class_move;
        no_test.evidence = "commit:abcdef0";
        assert!(
            wave_a_table_holds(&[no_test], &p5, &env)
                .unwrap_err()
                .contains("names the test")
        );
        let mut bad_test = class_move;
        bad_test.evidence = "test:no_such_test";
        assert!(wave_a_table_holds(&[bad_test], &p5, &env).is_err());
        let mut bad_hash = class_move;
        bad_hash.commit = "xyz";
        assert!(
            wave_a_table_holds(&[bad_hash], &p5, &env)
                .unwrap_err()
                .contains("commit hash")
        );
        let to_none = wave(WaveKind::NewEvidence, "CLS", Dest::Class("none"), "2");
        assert!(
            wave_a_table_holds(&[to_none], &p5, &env).is_err(),
            "a class, not none"
        );
        let mismatched = wave(WaveKind::NewEvidence, "CLS", Dest::Delete, "");
        assert!(
            wave_a_table_holds(&[mismatched], &p5, &env)
                .unwrap_err()
                .contains("does not go with")
        );
        // An ID that left `none` at Phase 5 cannot move again.
        let left = [class(
            "CLS",
            "C (structural: pins_cls)",
            "2",
            "commit:abcdef0",
        )];
        assert!(
            wave_a_table_holds(&[class_move], &left, &env)
                .unwrap_err()
                .contains("already left")
        );
    }

    #[test]
    fn rule_w_the_effective_table_holds_the_code_to_each_wave_a_move() {
        let files = mem();
        let env = env_of(&files, &[]);
        let p5 = [
            pending("CLS", "2"),
            pending("KEEP", "1"),
            pending("REASON", "3"),
            pending("GONE", "1"),
        ];
        // Legal moves of the three kinds: CLS gets a class, REASON changes its declared value
        // (`3` is its row's, so the table says `3` and the row says `3`), and GONE (a symbol and a
        // row that are not there) is folded into the parent CLS.
        let class_move = wave(
            WaveKind::NewEvidence,
            "CLS",
            Dest::Class("C (structural: pins_cls)"),
            "2",
        );
        let mut dedup = wave(WaveKind::Dedup, "GONE", Dest::Delete, "");
        dedup.parent = "CLS";
        let table = [class_move, dedup];
        assert_eq!(wave_a_table_holds(&table, &p5, &env), Ok(()));
        let eff = effective_migrations(&p5, &table);
        assert_eq!(eff.len(), p5.len());
        assert_eq!(
            dest_of(&eff, "CLS"),
            Some(Dest::Class("C (structural: pins_cls)"))
        );
        assert_eq!(dest_of(&eff, "GONE"), Some(Dest::Delete));
        assert_eq!(
            dest_of(&eff, "KEEP"),
            Some(Dest::KeepNone(PENDING)),
            "untouched"
        );
        assert_eq!(destinations_hold(&[eff[0]], &env), Ok(()));
        assert_eq!(destinations_hold(&[eff[3]], &env), Ok(()), "GONE is gone");

        // A dedup that left its row and symbol behind is refused by the code check.
        let mut still = wave(WaveKind::Dedup, "KEEP", Dest::Delete, "");
        still.parent = "CLS";
        let eff = effective_migrations(&p5, &[still]);
        let e = destinations_hold(&[eff[1]], &env).unwrap_err();
        assert!(e.contains("row is still"), "{e}");
        // A new-evidence class that the row does not carry is refused.
        let wrong = wave(
            WaveKind::NewEvidence,
            "KEEP",
            Dest::Class("C (structural: pins_cls)"),
            "1",
        );
        let eff = effective_migrations(&p5, &[wrong]);
        assert!(
            destinations_hold(&[eff[1]], &env).is_err(),
            "KEEP's row says none"
        );
        // A value change whose row still shows the old value is refused; one that shows it holds.
        let change = wave(
            WaveKind::ValueChange,
            "REASON",
            Dest::KeepNone("no truth: x"),
            "4",
        );
        let eff = effective_migrations(&p5, &[change]);
        let e = destinations_hold(&[eff[2]], &env).unwrap_err();
        assert!(e.contains("value cell"), "{e}");
        let same_row = wave(
            WaveKind::ValueChange,
            "REASON",
            Dest::KeepNone("no truth: x"),
            "3",
        );
        assert!(
            wave_a_table_holds(&[same_row], &p5, &env).is_err(),
            "not a change"
        );
        // An undeclared change of a row is not in the table at all: P5's own entry is checked as
        // it was, and a changed row fails it.
        let changed = [pending("KEEP", "9")];
        assert!(destinations_hold(&changed, &env).is_err());
    }

    fn wave_b(id: &'static str, evidence: &'static str) -> WaveB {
        WaveB {
            id,
            from: WAVE_B_FROM,
            dest: Dest::Class(WAVE_B_DEST),
            value: "9",
            evidence,
            commit: "abcdef0",
        }
    }

    #[test]
    fn rule_wb_wave_b_moves_a_policy_frozen_field_to_fit_and_leaves_none_alone() {
        let md = "# P5\n\n## Wave B\n\n### wave-b-field\n\nthe fit\n";
        let files = Mem::new(&[
            ("P5-PARAMS.md", md),
            (
                "tests/t.rs",
                "#[test]\nfn field_is_fit() { assert_eq!(Params::default().field, 9); }\n\
                 #[test]\nfn names_nothing() { other(); }\n",
            ),
        ]);
        let env = Env {
            files: &files,
            rows: vec![],
            declared: BTreeMap::new(),
            contract_compat: &[],
            policy_frozen: &["field"],
            compat_files: &[],
        };
        let frozen = class("Params::field", WAVE_B_FROM, "4", "test:field_is_fit");
        let p5 = [frozen, pending("KEEP", "1")];
        let good = wave_b(
            "Params::field",
            "anchor:P5-PARAMS.md#wave-b-field;test:field_is_fit",
        );
        assert_eq!(wave_b_table_holds(&[good], &p5, &env), Ok(()));
        assert_eq!(wave_b_table_holds(&[], &p5, &env), Ok(()));
        // C to D does not reduce `none`: no matter how many Wave B entries, the count is 0.
        assert_eq!(waves_left_none(&[], &[good], &p5), 0);
        assert_eq!(waves_left_none(&[], &[], &p5), 0);
        let eff = effective_migrations_waves(&p5, &[], &[good]);
        assert_eq!(
            dest_of(&eff, "Params::field"),
            Some(Dest::Class(WAVE_B_DEST))
        );
        assert_eq!(dest_of(&eff, "KEEP"), Some(Dest::KeepNone(PENDING)));
        // A move that leaves `none` is counted (Wave A kind of source), and only that.
        let mut from_none = good;
        from_none.id = "KEEP";
        assert_eq!(waves_left_none(&[], &[from_none], &p5), 1);
        // The anchor is missing, or the test is.
        for ev in [
            "test:field_is_fit",
            "anchor:P5-PARAMS.md#wave-b-field",
            "anchor:P5-PARAMS.md#wave-b-other;test:field_is_fit",
            "pending",
        ] {
            assert!(
                wave_b_table_holds(&[wave_b("Params::field", ev)], &p5, &env).is_err(),
                "{ev}"
            );
        }
        // The anchor names a section that is not there.
        let no_section = Mem::new(&[
            ("P5-PARAMS.md", "# P5\n"),
            (
                "tests/t.rs",
                "#[test]\nfn field_is_fit() { let _ = field; }\n",
            ),
        ]);
        let env2 = Env {
            files: &no_section,
            ..env_of(&files, &[])
        };
        assert!(wave_b_table_holds(&[good], &p5, &env2).is_err());
        // The body of the test does not name the field.
        let e = wave_b_table_holds(
            &[wave_b(
                "Params::field",
                "anchor:P5-PARAMS.md#wave-b-field;test:names_nothing",
            )],
            &p5,
            &env,
        )
        .unwrap_err();
        assert!(e.contains("does not name"), "{e}");
        // The source is not `C (policy-frozen: v1_frozen)`.
        let mut wrong_from = good;
        wrong_from.from = "C (structural: pins_cls)";
        assert!(wave_b_table_holds(&[wrong_from], &p5, &env).is_err());
        let p5_other = [class(
            "Params::field",
            "C (structural: field_is_fit)",
            "4",
            "x",
        )];
        assert!(
            wave_b_table_holds(&[good], &p5_other, &env).is_err(),
            "row is another class"
        );
        assert!(wave_b_table_holds(&[good], &[pending("Params::field", "4")], &env).is_err());
        // The destination is not `D (fit)`, the value does not change, the ID is twice or unknown.
        let mut to_c = good;
        to_c.dest = Dest::Class("C (structural: pins_cls)");
        assert!(wave_b_table_holds(&[to_c], &p5, &env).is_err());
        let mut same = good;
        same.value = "4";
        assert!(wave_b_table_holds(&[same], &p5, &env).is_err());
        assert!(wave_b_table_holds(&[good, good], &p5, &env).is_err());
        let mut unknown = good;
        unknown.id = "Params::nope";
        assert!(wave_b_table_holds(&[unknown], &p5, &env).is_err());
        let mut bad_hash = good;
        bad_hash.commit = "xyz";
        assert!(wave_b_table_holds(&[bad_hash], &p5, &env).is_err());
    }
}
