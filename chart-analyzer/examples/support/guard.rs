//! The holdout guard of Phase 5 (design §2.1), shared by every runner that reads the evaluation
//! data: `eval` (with `compare` and `select`), `plan_eval`, `perf_gate`, `live_eval`,
//! `rhythm_bench` and `dump_semantic_tone`.
//!
//! A runner takes `--split dev`, the pinned `--split-file` and the frozen `--manifest`, all three
//! (a missing one is an error, not a default), and refuses:
//!
//! - a split other than `dev` (test, excluded, all);
//! - a split file or manifest whose SHA-256 is not the frozen one ([`SPLIT_SHA256`],
//!   [`MANIFEST_SHA256`]);
//! - a track row twice, a row whose track is not a dev track of the split file, and (for a run
//!   that must cover the split) a dev track that has no row;
//! - an artifact (`run_meta.json`) made with another split file or manifest.
//!
//! The only runs on the test split are the one of the final freeze (design §7.2). They need the
//! cargo feature `final-test-confirm` (off by default, in `chart-analyzer` and `visualizer`):
//! without it, `--split test` is refused as above. With it, `--split test` is the one more split
//! a runner may read. The hashes, the 888 tracks (each once, none also a dev one, no file name
//! shared with a dev track) and the identity of each artifact (`"split": "test"`) are checked as
//! for dev.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// SHA-256 of `/Volumes/SSD2T2/rune-eval-data/manifest.json` (1772 tracks), frozen at the start of
/// Phase 5a. A change to the data (design O4) changes this constant in a reviewed commit.
pub const MANIFEST_SHA256: &str =
    "03b1cb1a72722dfc91d59dbbf707ddbce3a31d48e680353720eb50469016dc7c";
/// SHA-256 of `/Volumes/SSD2T2/rune-eval-data/split.json`, frozen with the manifest.
pub const SPLIT_SHA256: &str = "14651092d208e872b95aed48911eadfebdaa00ae2f88fd32c520e8f0e4f1f97e";
/// The dev tracks of the pinned split (the 26 `corpus` tracks included).
pub const DEV_TRACKS: usize = 864;
/// The test tracks of the pinned split. Only a build with `final-test-confirm` reads them.
pub const TEST_TRACKS: usize = 888;

/// Whether this build may read the test split (the feature `final-test-confirm` of the crate
/// that includes this file).
pub const fn test_allowed() -> bool {
    cfg!(feature = "final-test-confirm")
}

/// The SHA-256 of a file, in hex.
pub fn sha256_file(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| path.display().to_string())?;
    Ok(format!("{:x}", Sha256::digest(&bytes)))
}

/// The pinned split: the dev tracks, by audio path as the split file spells it.
#[derive(Debug, Clone)]
pub struct Pinned {
    /// The split the run reads: `dev`, or `test` in a build with `final-test-confirm`.
    split: &'static str,
    /// The tracks of that split (`dev` unless `split` says otherwise).
    dev: BTreeSet<String>,
    all: BTreeMap<String, String>,
    /// The group of each track (`groups` of the split file; the key is `dataset:name`).
    groups: BTreeMap<String, String>,
}

/// Opens the pinned split. `split` is the value of `--split` (it must be `dev`, or `test` in a
/// build with `final-test-confirm`), `split_file` and `manifest` the values of `--split-file` and
/// `--manifest`.
pub fn open(
    split: Option<&str>,
    split_file: Option<&Path>,
    manifest: Option<&Path>,
) -> Result<Pinned> {
    let target = match split {
        None => bail!("--split dev is needed: a runner never defaults its split"),
        Some("dev") => "dev",
        Some("test") if test_allowed() => "test",
        Some(other) => bail!("--split {other} is refused: only dev may be read in this phase"),
    };
    let split_file = split_file.context("--split-file FILE (the pinned split.json) is needed")?;
    let manifest = manifest.context("--manifest FILE (the frozen manifest.json) is needed")?;
    let pinned = open_checked(split_file, manifest, SPLIT_SHA256, MANIFEST_SHA256, target)?;
    if target == "test" {
        pinned.check_test_tracks(TEST_TRACKS)?;
    }
    Ok(pinned)
}

/// [`open`] against the given hashes and split (the tests give their own).
fn open_checked(
    split_file: &Path,
    manifest: &Path,
    split_sha: &str,
    manifest_sha: &str,
    target: &'static str,
) -> Result<Pinned> {
    let got = sha256_file(manifest)?;
    if got != manifest_sha {
        bail!(
            "{} is not the frozen manifest (sha256 {got}, frozen {manifest_sha})",
            manifest.display()
        );
    }
    let got = sha256_file(split_file)?;
    if got != split_sha {
        bail!(
            "{} is not the pinned split (sha256 {got}, pinned {split_sha})",
            split_file.display()
        );
    }
    let doc: Value = serde_json::from_slice(&fs::read(split_file)?)?;
    let all: BTreeMap<String, String> = doc["assignments"]
        .as_object()
        .with_context(|| format!("{} has no assignments", split_file.display()))?
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
        .collect();
    let dev: BTreeSet<String> = all
        .iter()
        .filter(|(_, s)| s.as_str() == target)
        .map(|(k, _)| k.clone())
        .collect();
    let groups: BTreeMap<String, String> = doc
        .get("groups")
        .and_then(Value::as_object)
        .map(|g| {
            g.iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
                .collect()
        })
        .unwrap_or_default();
    Ok(Pinned {
        split: target,
        dev,
        all,
        groups,
    })
}

impl Pinned {
    /// The checks of a test run (design §7.2): `expected` tracks, none also a dev track, no file
    /// name twice among them or shared with a dev track.
    fn check_test_tracks(&self, expected: usize) -> Result<()> {
        if self.dev.len() != expected {
            bail!(
                "the pinned split has {} test tracks, not {expected}",
                self.dev.len()
            );
        }
        let name = |p: &str| {
            Path::new(p)
                .file_name()
                .map_or_else(|| p.to_string(), |n| n.to_string_lossy().into_owned())
        };
        let mut names = BTreeSet::new();
        for t in &self.dev {
            if !names.insert(name(t)) {
                bail!("{t}: the file name is shared by two test tracks");
            }
        }
        for (t, s) in &self.all {
            if s == "dev" && names.contains(&name(t)) {
                bail!("{t}: a dev track has the file name of a test track");
            }
        }
        Ok(())
    }

    /// A split of the given dev tracks, for the tests of a runner that has no files to pin.
    #[cfg(test)]
    pub fn of_dev_tracks(dev: &[&str]) -> Pinned {
        Pinned {
            split: "dev",
            dev: dev.iter().map(|s| s.to_string()).collect(),
            all: dev
                .iter()
                .map(|s| (s.to_string(), "dev".to_string()))
                .collect(),
            groups: BTreeMap::new(),
        }
    }

    /// [`Pinned::of_dev_tracks`] with a group (`dataset:name`) for each track, as `(audio, group)`.
    #[cfg(test)]
    pub fn of_dev_tracks_in_groups(dev: &[(&str, &str)]) -> Pinned {
        let names: Vec<&str> = dev.iter().map(|(a, _)| *a).collect();
        let mut p = Pinned::of_dev_tracks(&names);
        p.groups = dev
            .iter()
            .map(|(a, g)| (a.to_string(), g.to_string()))
            .collect();
        p
    }

    /// The split this guard reads: `dev`, or `test` in a build with `final-test-confirm`.
    pub fn split(&self) -> &str {
        self.split
    }

    /// The group of a track of the split file (`dataset:name`), if the file lists one.
    pub fn group_of(&self, audio: &str) -> Option<&str> {
        self.groups.get(audio).map(String::as_str)
    }

    /// The tracks of the split being read, sorted (the dev tracks, or the test ones).
    pub fn dev(&self) -> impl Iterator<Item = &str> {
        self.dev.iter().map(String::as_str)
    }

    pub fn is_dev(&self, audio: &str) -> bool {
        self.dev.contains(audio)
    }

    /// Whether the rows (one audio path each) are dev tracks of the split, each once. With
    /// `complete`, every dev track must have a row, as a full dev run does.
    pub fn check_rows<'a>(
        &self,
        audios: impl IntoIterator<Item = &'a str>,
        complete: bool,
    ) -> Result<()> {
        let mut seen = BTreeSet::new();
        for audio in audios {
            match self.all.get(audio).map(String::as_str) {
                Some(other) if other == self.split => {}
                Some(other) => bail!("{audio} is {other} in the pinned split, not {}", self.split),
                None => bail!("{audio} is not in the pinned split"),
            }
            if !seen.insert(audio) {
                bail!("{audio} has two rows");
            }
        }
        if complete && seen.len() != self.dev.len() {
            let missing = self
                .dev
                .iter()
                .filter(|d| !seen.contains(d.as_str()))
                .count();
            bail!(
                "{missing} dev tracks have no row ({} of {})",
                seen.len(),
                self.dev.len()
            );
        }
        Ok(())
    }

    /// The identity a run writes into its `run_meta.json`.
    pub fn identity(&self) -> Value {
        json!({
            "split": self.split,
            "split_sha256": SPLIT_SHA256,
            "manifest_sha256": MANIFEST_SHA256,
            "dev_tracks": self.dev.len(),
        })
    }
}

/// Whether the identity of an artifact (`run_meta.json`, or the head of a dump) is the pinned one.
/// With `required`, an artifact with none is refused too (a strict comparison wants it).
pub fn check_identity(meta: Option<&Value>, required: bool) -> Result<()> {
    let Some(meta) = meta else {
        if required {
            bail!("the artifact has no identity (split_sha256, manifest_sha256): it is an old one");
        }
        return Ok(());
    };
    for (key, want) in [
        ("split_sha256", SPLIT_SHA256),
        ("manifest_sha256", MANIFEST_SHA256),
    ] {
        match meta.get(key).and_then(Value::as_str) {
            Some(got) if got == want => {}
            Some(got) => bail!("the artifact was made with another {key}: {got}, not {want}"),
            None if required => bail!("the artifact does not say its {key}: it is an old one"),
            None => {}
        }
    }
    if let Some(split) = meta.get("split").and_then(Value::as_str)
        && split != "dev"
        && !(split == "test" && test_allowed())
    {
        bail!("the artifact was made on split {split}, not dev");
    }
    Ok(())
}

/// [`check_identity`] for a command that reads one split. For `test` the identity is always
/// required, whatever `required` says: the artifact must exist, carry both frozen hashes and say
/// `"split": "test"` (a `dev` identity does not pass for a test read). Other splits use
/// `check_identity` unchanged.
pub fn check_identity_for_split(
    meta: Option<&Value>,
    required: bool,
    split: Option<&str>,
) -> Result<()> {
    if split != Some("test") {
        return check_identity(meta, required);
    }
    let Some(meta) = meta else {
        bail!(
            "a test read needs the identity of the artifact (split, split_sha256, manifest_sha256)"
        );
    };
    check_identity(Some(meta), true)?;
    match meta.get("split").and_then(Value::as_str) {
        Some("test") => Ok(()),
        Some(other) => bail!("the artifact was made on split {other}, not test"),
        None => {
            bail!("the artifact does not say its split: a test read needs `\"split\": \"test\"`")
        }
    }
}

/// The `run_meta.json` that sits beside a `tracks.jsonl` (or in a run folder), if any.
pub fn meta_beside(rows_or_folder: &Path) -> Option<Value> {
    let folder = if rows_or_folder.is_dir() {
        rows_or_folder
    } else {
        rows_or_folder.parent()?
    };
    serde_json::from_slice(&fs::read(folder.join("run_meta.json")).ok()?).ok()
}

// ---- The aux guard (Wave C C0, design §5.2): the public L1 corpora, apart from the frozen split ----
//
// Everything above is the frozen guard of Phase 5 and does not change. The aux corpus is another
// object with its own hashes: a runner that reads it opens it with [`open_aux`] (never [`open`]),
// every artifact it writes says `"corpus": "aux"` and is read back by [`check_aux_identity`]. The
// two sides exclude each other: the frozen guard knows only the tracks of `manifest.json`, the aux
// guard refuses a row whose track key is one of that manifest, a row of a licence that is not L1
// (L2 only for a dataset an owner-approved list names, which is empty by default), the artifact
// that is not `"corpus": "aux"` and a read of `aux-holdout` in a build without `final-test-confirm`.
// No function here prints or returns the name of a test track: [`frozen_test_count`] is an integer.

/// SHA-256 of `aux-manifest.json` (in the aux root), pinned at Wave C C0.
pub const AUX_MANIFEST_SHA256: &str =
    "d81f2c455c17ceef2f73ba1d7365d415f045e247bcc2fd3af0f167eeab19a42f";
/// SHA-256 of `aux-split.json`, pinned with the aux manifest.
pub const AUX_SPLIT_SHA256: &str =
    "d26b5c9aaac41317cd9ff895ce6ee94bc914dffd4e20a7d15cea80dfe671a3a1";
/// SHA-256 of `aux-annot.json` (the annotation-only corpus of S5 and S7), pinned with the others.
pub const AUX_ANNOT_SHA256: &str =
    "695bbc1c0f6f964f0074793dfbcfeb69b46224da80dfd06c85bfbd6458de6745";
/// SHA-256 of `aux-licenses.json` (the licence of each dataset, with its tier and SPDX name),
/// pinned with the others; the annotation corpus is read only with it.
pub const AUX_LICENSES_SHA256: &str =
    "d8cac51b24e2dc7d130e99ee94b92e60a8d89e771e05f75099e9f44a59624a98";
/// The datasets of licence tier L2 (non-commercial, or no clear licence) that the owner has
/// approved (design R4). Empty: R4 is "L1 only", and a row of any other tier is refused.
pub const AUX_L2_WHITELIST: [&str; 0] = [];
/// The aux split a runner reads by default.
pub const AUX_DEV: &str = "aux-dev";
/// The aux split that only a build with `final-test-confirm` reads (the one run of C3).
pub const AUX_HOLDOUT: &str = "aux-holdout";

/// The hashes an aux open is held to (the tests give their own).
#[derive(Debug, Clone, Copy)]
pub struct AuxHashes<'a> {
    pub manifest: &'a str,
    pub split: &'a str,
    pub frozen_manifest: &'a str,
}

/// The pinned hashes of this build.
pub const AUX_PINNED: AuxHashes<'static> = AuxHashes {
    manifest: AUX_MANIFEST_SHA256,
    split: AUX_SPLIT_SHA256,
    frozen_manifest: MANIFEST_SHA256,
};

/// The key two files of one recording share: the file name without its extension, lower case,
/// every run of other characters one `_` (`Genre.00012.wav` and `genre_00012` are `genre_00012`).
pub fn track_key(name: &str) -> String {
    // The extension goes only when it is one of a file kind: `genre.00012` has none.
    const EXTENSIONS: [&str; 14] = [
        "wav", "flac", "mp3", "ogg", "m4a", "aif", "aiff", "mid", "midi", "beats", "json", "txt",
        "jams", "csv",
    ];
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = match base.rsplit_once('.') {
        Some((stem, ext)) if EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) => stem,
        _ => base,
    };
    let mut out = String::new();
    for c in stem.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

/// One track of the aux manifest.
#[derive(Debug, Clone)]
pub struct AuxRow {
    /// `dataset:name`, unique in the manifest.
    pub key: String,
    pub dataset: String,
    /// The audio file, relative to the aux root.
    pub audio: String,
    /// The truth files by task (`onsets`, `beats`, ...), relative to the aux root.
    pub truth: BTreeMap<String, String>,
    /// The SHA-256 of each truth file, by task as `truth`: the manifest pins what the truth says.
    pub truth_sha256: BTreeMap<String, String>,
    pub group: String,
    /// `L1`, or `L2` for a dataset of [`AUX_L2_WHITELIST`].
    pub license_tier: String,
    /// `human`, `exact-synth` or `constructed`.
    pub truth_kind: String,
}

/// The aux split a runner reads: its tracks, with their groups and folds.
#[derive(Debug, Clone)]
pub struct AuxPinned {
    split: &'static str,
    rows: Vec<AuxRow>,
    all: BTreeMap<String, String>,
    folds: BTreeMap<String, u8>,
    split_sha256: String,
    manifest_sha256: String,
}

fn aux_target(split: Option<&str>) -> Result<&'static str> {
    match split {
        None => bail!("--split aux-dev is needed: a runner never defaults its split"),
        Some("aux-dev") => Ok(AUX_DEV),
        Some("aux-holdout") if test_allowed() => Ok(AUX_HOLDOUT),
        Some(other) => bail!(
            "--split {other} is refused: only aux-dev may be read here (aux-holdout needs final-test-confirm, the frozen splits go through guard::open)"
        ),
    }
}

/// Opens the aux split. `split` is the value of `--split` (`aux-dev`, or `aux-holdout` in a build
/// with `final-test-confirm`), `aux_split` and `aux_manifest` the aux files, `frozen_manifest` the
/// frozen `manifest.json` that the aux tracks must not be in.
pub fn open_aux(
    split: Option<&str>,
    aux_split: Option<&Path>,
    aux_manifest: Option<&Path>,
    frozen_manifest: Option<&Path>,
) -> Result<AuxPinned> {
    let target = aux_target(split)?;
    let aux_split = aux_split.context("--aux-split FILE (the pinned aux-split.json) is needed")?;
    let aux_manifest =
        aux_manifest.context("--aux-manifest FILE (the pinned aux-manifest.json) is needed")?;
    let frozen_manifest =
        frozen_manifest.context("--manifest FILE (the frozen manifest.json) is needed")?;
    open_aux_checked(aux_split, aux_manifest, frozen_manifest, AUX_PINNED, target)
}

/// The keys (`track_key` of the audio file name) of every track of a frozen manifest, whatever its
/// split: the ones an aux track may not have.
fn frozen_keys(frozen_manifest: &Path) -> Result<BTreeSet<String>> {
    let doc: Value = serde_json::from_slice(&fs::read(frozen_manifest)?)?;
    let rows = doc.as_array().context("the frozen manifest is a list")?;
    Ok(rows
        .iter()
        .filter_map(|r| r.get("audio").and_then(Value::as_str))
        .map(track_key)
        .collect())
}

fn check_hash(path: &Path, want: &str, what: &str) -> Result<String> {
    let got = sha256_file(path)?;
    if got != want {
        bail!(
            "{} is not the pinned {what} (sha256 {got}, pinned {want})",
            path.display()
        );
    }
    Ok(got)
}

fn require_aux_corpus(doc: &Value, what: &str) -> Result<()> {
    match doc.get("corpus").and_then(Value::as_str) {
        Some("aux") => Ok(()),
        Some(other) => bail!("{what} is of corpus {other:?}, not \"aux\""),
        None => bail!("{what} does not say \"corpus\": \"aux\""),
    }
}

/// [`open_aux`] against the given hashes and split (the tests give their own).
pub fn open_aux_checked(
    aux_split: &Path,
    aux_manifest: &Path,
    frozen_manifest: &Path,
    hashes: AuxHashes,
    target: &'static str,
) -> Result<AuxPinned> {
    check_hash(
        frozen_manifest,
        hashes.frozen_manifest,
        "frozen manifest (the aux tracks are checked against it)",
    )?;
    let manifest_sha256 = check_hash(aux_manifest, hashes.manifest, "aux manifest")?;
    let split_sha256 = check_hash(aux_split, hashes.split, "aux split")?;
    let frozen = frozen_keys(frozen_manifest)?;
    let manifest: Value = serde_json::from_slice(&fs::read(aux_manifest)?)?;
    require_aux_corpus(&manifest, "the aux manifest")?;
    let split: Value = serde_json::from_slice(&fs::read(aux_split)?)?;
    require_aux_corpus(&split, "the aux split")?;
    let mut seen = BTreeSet::new();
    let mut parsed = vec![];
    for r in manifest["rows"]
        .as_array()
        .context("the aux manifest has no rows")?
    {
        let text = |k: &str| -> Result<String> {
            r.get(k)
                .and_then(Value::as_str)
                .map(str::to_string)
                .with_context(|| format!("an aux row has no {k}"))
        };
        let row = AuxRow {
            key: text("key")?,
            dataset: text("dataset")?,
            audio: text("audio")?,
            truth: r
                .get("truth")
                .and_then(Value::as_object)
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
                        .collect()
                })
                .unwrap_or_default(),
            truth_sha256: r
                .get("truth_sha256")
                .and_then(Value::as_object)
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
                        .collect()
                })
                .unwrap_or_default(),
            group: text("group")?,
            license_tier: text("license_tier")?,
            truth_kind: text("truth_kind")?,
        };
        if !seen.insert(row.key.clone()) {
            bail!("{}: the aux manifest has the key twice", row.key);
        }
        let Some((dataset, name)) = row.key.split_once(':') else {
            bail!("{}: an aux key is `dataset:name`", row.key);
        };
        if dataset != row.dataset || name.is_empty() {
            bail!("{}: the key is not `{}:name`", row.key, row.dataset);
        }
        // R4: the tier is L1, or L2 for a dataset an owner-approved list names.
        match row.license_tier.as_str() {
            "L1" => {}
            "L2" if AUX_L2_WHITELIST.contains(&row.dataset.as_str()) => {}
            tier => bail!(
                "{}: licence tier {tier:?} of dataset {} is refused (L1 only; the L2 list is {:?})",
                row.key,
                row.dataset,
                AUX_L2_WHITELIST
            ),
        }
        if !["human", "exact-synth", "constructed"].contains(&row.truth_kind.as_str()) {
            bail!("{}: truth_kind {:?} is not known", row.key, row.truth_kind);
        }
        if frozen.contains(&track_key(name)) || frozen.contains(&track_key(&row.audio)) {
            bail!(
                "{}: the track is one of the frozen manifest: an aux row never is",
                row.key
            );
        }
        parsed.push(row);
    }
    let all: BTreeMap<String, String> = split["assignments"]
        .as_object()
        .context("the aux split has no assignments")?
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
        .collect();
    if all.len() != parsed.len() || parsed.iter().any(|r| !all.contains_key(&r.key)) {
        bail!("the aux split and the aux manifest do not hold the same tracks");
    }
    if let Some((k, s)) = all
        .iter()
        .find(|(_, s)| ![AUX_DEV, AUX_HOLDOUT].contains(&s.as_str()))
    {
        bail!("{k}: the aux split says {s:?}, not {AUX_DEV} or {AUX_HOLDOUT}");
    }
    let folds: BTreeMap<String, u8> = split
        .get("folds")
        .and_then(Value::as_object)
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| Some((k.clone(), u8::try_from(v.as_u64()?).ok()?)))
                .collect()
        })
        .unwrap_or_default();
    parsed.retain(|r| all.get(&r.key).map(String::as_str) == Some(target));
    parsed.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(AuxPinned {
        split: target,
        rows: parsed,
        all,
        folds,
        split_sha256,
        manifest_sha256,
    })
}

impl AuxPinned {
    /// The aux split this guard reads: `aux-dev`, or `aux-holdout` with `final-test-confirm`.
    pub fn split(&self) -> &str {
        self.split
    }

    /// The tracks of the split being read, sorted by key.
    pub fn rows(&self) -> &[AuxRow] {
        &self.rows
    }

    pub fn is_member(&self, key: &str) -> bool {
        self.rows.iter().any(|r| r.key == key)
    }

    /// The fold (0 to 4) of an `aux-holdout` track, if the split file gives one.
    pub fn fold_of(&self, key: &str) -> Option<u8> {
        self.folds.get(key).copied()
    }

    /// Whether the rows (one key each) are tracks of the split being read, each once. With
    /// `complete`, every track of the split must have a row.
    pub fn check_rows<'a>(
        &self,
        keys: impl IntoIterator<Item = &'a str>,
        complete: bool,
    ) -> Result<()> {
        let mut seen = BTreeSet::new();
        for key in keys {
            match self.all.get(key).map(String::as_str) {
                Some(s) if s == self.split => {}
                Some(other) => bail!("{key} is {other} in the aux split, not {}", self.split),
                None => bail!("{key} is not in the aux split"),
            }
            if !seen.insert(key) {
                bail!("{key} has two rows");
            }
        }
        if complete && seen.len() != self.rows.len() {
            bail!(
                "{} tracks of {} have no row ({} of {})",
                self.rows.len() - seen.len(),
                self.split,
                seen.len(),
                self.rows.len()
            );
        }
        Ok(())
    }

    /// The identity an aux run writes into its `run_meta.json`.
    pub fn identity(&self) -> Value {
        json!({
            "corpus": "aux",
            "split": self.split,
            "aux_split_sha256": self.split_sha256,
            "aux_manifest_sha256": self.manifest_sha256,
            "tracks": self.rows.len(),
        })
    }
}

/// Whether the identity of an aux artifact is the pinned one: `"corpus": "aux"`, both aux hashes,
/// and a split that is `aux-dev` (or `aux-holdout` in a build that may read it). An artifact of the
/// frozen splits has no `corpus` and is refused whether or not an identity is `required`. With
/// `required`, an artifact with none is refused too.
pub fn check_aux_identity(meta: Option<&Value>, required: bool) -> Result<()> {
    check_aux_identity_against(meta, required, AUX_PINNED)
}

/// [`check_aux_identity`] against the given hashes (the tests give their own).
pub fn check_aux_identity_against(
    meta: Option<&Value>,
    required: bool,
    hashes: AuxHashes,
) -> Result<()> {
    let Some(meta) = meta else {
        if required {
            bail!(
                "the artifact has no aux identity (corpus, aux_split_sha256, aux_manifest_sha256)"
            );
        }
        return Ok(());
    };
    require_aux_corpus(meta, "the artifact")?;
    for (key, want) in [
        ("aux_split_sha256", hashes.split),
        ("aux_manifest_sha256", hashes.manifest),
    ] {
        match meta.get(key).and_then(Value::as_str) {
            Some(got) if got == want => {}
            Some(got) => bail!("the artifact was made with another {key}: {got}, not {want}"),
            None => bail!("the artifact does not say its {key}"),
        }
    }
    match meta.get("split").and_then(Value::as_str) {
        Some(AUX_DEV) => Ok(()),
        Some(AUX_HOLDOUT) if test_allowed() => Ok(()),
        Some(other) => bail!("the artifact was made on split {other}, not {AUX_DEV}"),
        None => bail!("the artifact does not say its split"),
    }
}

/// [`check_aux_identity`] for a command that reads one split. For `aux-holdout` the identity is
/// always required and must say `"split": "aux-holdout"` (an `aux-dev` identity does not pass for a
/// holdout read), as `check_identity_for_split` does for `test`.
pub fn check_aux_identity_for_split(
    meta: Option<&Value>,
    required: bool,
    split: Option<&str>,
) -> Result<()> {
    if split != Some(AUX_HOLDOUT) {
        return check_aux_identity(meta, required);
    }
    let Some(meta) = meta else {
        bail!("an aux-holdout read needs the identity of the artifact");
    };
    check_aux_identity(Some(meta), true)?;
    match meta.get("split").and_then(Value::as_str) {
        Some(AUX_HOLDOUT) => Ok(()),
        Some(other) => bail!("the artifact was made on split {other}, not {AUX_HOLDOUT}"),
        None => bail!("the artifact does not say its split"),
    }
}

/// How many tracks of `dataset` the frozen split puts in `test`: an integer, never a name. The
/// frozen files must be the pinned ones. The annotation generator compares the number of
/// annotations it drops with it (design §5.2).
pub fn frozen_test_count(split_file: &Path, manifest: &Path, dataset: &str) -> Result<usize> {
    frozen_test_count_checked(split_file, manifest, SPLIT_SHA256, MANIFEST_SHA256, dataset)
}

/// [`frozen_test_count`] against the given hashes (the tests give their own).
pub fn frozen_test_count_checked(
    split_file: &Path,
    manifest: &Path,
    split_sha: &str,
    manifest_sha: &str,
    dataset: &str,
) -> Result<usize> {
    check_hash(manifest, manifest_sha, "frozen manifest")?;
    check_hash(split_file, split_sha, "frozen split")?;
    let rows: Value = serde_json::from_slice(&fs::read(manifest)?)?;
    let dataset_of: BTreeMap<&str, &str> = rows
        .as_array()
        .context("the frozen manifest is a list")?
        .iter()
        .filter_map(|r| Some((r.get("audio")?.as_str()?, r.get("dataset")?.as_str()?)))
        .collect();
    let split: Value = serde_json::from_slice(&fs::read(split_file)?)?;
    Ok(split["assignments"]
        .as_object()
        .context("the frozen split has no assignments")?
        .iter()
        .filter(|(audio, s)| {
            s.as_str() == Some("test") && dataset_of.get(audio.as_str()) == Some(&dataset)
        })
        .count())
}

/// The `track_key` of every test track of the frozen split, by dataset. Private: the guard
/// compares with it and says how many matched, never which.
fn frozen_test_keys(
    split_file: &Path,
    manifest: &Path,
) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let rows: Value = serde_json::from_slice(&fs::read(manifest)?)?;
    let dataset_of: BTreeMap<&str, &str> = rows
        .as_array()
        .context("the frozen manifest is a list")?
        .iter()
        .filter_map(|r| Some((r.get("audio")?.as_str()?, r.get("dataset")?.as_str()?)))
        .collect();
    let split: Value = serde_json::from_slice(&fs::read(split_file)?)?;
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (audio, s) in split["assignments"]
        .as_object()
        .context("the frozen split has no assignments")?
    {
        if s.as_str() == Some("test")
            && let Some(dataset) = dataset_of.get(audio.as_str())
        {
            out.entry((*dataset).to_string())
                .or_default()
                .insert(track_key(audio));
        }
    }
    Ok(out)
}

/// One recording of the annotation-only corpus (`aux-annot.json`).
#[derive(Debug, Clone)]
pub struct AnnotEntry {
    pub key: String,
    pub dataset: String,
    pub group: String,
    /// The licence tier of the entry (`L1`; another only for a dataset of [`AUX_L2_WHITELIST`]).
    pub license_tier: String,
    /// The entry as the file has it (the beats, the segments, ...).
    pub body: Value,
}

/// The annotation-only corpus of one aux split.
#[derive(Debug, Clone)]
pub struct AuxAnnot {
    split: &'static str,
    entries: Vec<AnnotEntry>,
}

impl AuxAnnot {
    pub fn split(&self) -> &str {
        self.split
    }
    pub fn entries(&self) -> &[AnnotEntry] {
        &self.entries
    }
}

/// Opens `aux-annot.json` for one aux split. The file must be the pinned one, `"corpus": "aux"`,
/// every entry must say `"license_tier": "L1"` (R4: a row of another tier is refused unless its
/// dataset is in [`AUX_L2_WHITELIST`], which is empty) with the dataset in the pinned
/// `aux-licenses.json` that lies beside it (tier L1 and the same SPDX licence), and its `excluded_test` (the number of annotations dropped for each dataset) must equal the
/// number of tracks the frozen split has in `test` for that dataset ([`frozen_test_count`]): an
/// annotation of an 888-test track can have no entry that survives.
pub fn open_aux_annot(
    split: Option<&str>,
    annot: Option<&Path>,
    split_file: Option<&Path>,
    manifest: Option<&Path>,
) -> Result<AuxAnnot> {
    let target = aux_target(split)?;
    let annot = annot.context("--aux-annot FILE (the pinned aux-annot.json) is needed")?;
    let split_file = split_file.context("--split-file FILE (the pinned split.json) is needed")?;
    let manifest = manifest.context("--manifest FILE (the frozen manifest.json) is needed")?;
    open_aux_annot_checked(
        target,
        annot,
        split_file,
        manifest,
        AnnotHashes {
            annot: AUX_ANNOT_SHA256,
            licenses: AUX_LICENSES_SHA256,
            split: SPLIT_SHA256,
            manifest: MANIFEST_SHA256,
        },
    )
}

/// The datasets of `aux-licenses.json` with their tier and SPDX licence, after the file is checked
/// against its pinned hash. A dataset of another tier than L1 is refused unless it is whitelisted.
fn read_aux_licenses(path: &Path, sha: &str) -> Result<BTreeMap<String, (String, String)>> {
    check_hash(path, sha, "aux licence file")?;
    let doc: Value = serde_json::from_slice(&fs::read(path)?)?;
    let approved: Vec<&str> = doc["approved_l2"]
        .as_array()
        .context("the aux licence file has no approved_l2 list")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    if approved.iter().any(|d| !AUX_L2_WHITELIST.contains(d)) {
        bail!("the aux licence file approves an L2 dataset that the build does not whitelist");
    }
    let mut out = BTreeMap::new();
    for (ds, e) in doc["datasets"]
        .as_object()
        .context("the aux licence file has no datasets")?
    {
        let tier = e["tier"].as_str().unwrap_or("").to_string();
        if tier != "L1" && !AUX_L2_WHITELIST.contains(&ds.as_str()) {
            bail!("{ds}: licence tier {tier:?} is refused (R4: L1 only)");
        }
        let spdx = e["license"]
            .as_str()
            .filter(|l| !l.is_empty())
            .with_context(|| format!("{ds}: the aux licence file gives no licence"))?;
        out.insert(ds.clone(), (tier, spdx.to_string()));
    }
    Ok(out)
}

/// The hashes an annotation open is held to: the annotation file, the aux licence file beside it,
/// and the frozen split and manifest the exclusion count is read from (the tests give their own).
#[derive(Debug, Clone, Copy)]
pub struct AnnotHashes<'a> {
    pub annot: &'a str,
    pub licenses: &'a str,
    pub split: &'a str,
    pub manifest: &'a str,
}

/// [`open_aux_annot`] against the given hashes (the tests give their own).
pub fn open_aux_annot_checked(
    target: &'static str,
    annot: &Path,
    split_file: &Path,
    manifest: &Path,
    hashes: AnnotHashes,
) -> Result<AuxAnnot> {
    let AnnotHashes {
        annot: annot_sha,
        licenses: licenses_sha,
        split: split_sha,
        manifest: manifest_sha,
    } = hashes;
    check_hash(annot, annot_sha, "aux annotation file")?;
    let licenses = read_aux_licenses(&annot.with_file_name("aux-licenses.json"), licenses_sha)?;
    let doc: Value = serde_json::from_slice(&fs::read(annot)?)?;
    require_aux_corpus(&doc, "the aux annotation file")?;
    let excluded = doc["excluded_test"]
        .as_object()
        .context("the aux annotation file has no excluded_test counts")?;
    for (dataset, n) in excluded {
        let want =
            frozen_test_count_checked(split_file, manifest, split_sha, manifest_sha, dataset)?;
        if n.as_u64() != Some(want as u64) {
            bail!(
                "{dataset}: the annotation file dropped {n} annotations, the frozen split has {want} test tracks"
            );
        }
    }
    let test_keys = frozen_test_keys(split_file, manifest)?;
    let mut leaked = 0usize;
    let mut entries = vec![];
    let mut seen = BTreeSet::new();
    for e in doc["entries"]
        .as_array()
        .context("the aux annotation file has no entries")?
    {
        let text = |k: &str| -> Result<String> {
            e.get(k)
                .and_then(Value::as_str)
                .map(str::to_string)
                .with_context(|| format!("an annotation entry has no {k}"))
        };
        let (key, dataset, group, entry_split) = (
            text("key")?,
            text("dataset")?,
            text("group")?,
            text("split")?,
        );
        if !seen.insert(key.clone()) {
            bail!("{key}: the annotation file has the key twice");
        }
        if !excluded.contains_key(&dataset) {
            bail!("{key}: its dataset {dataset} has no excluded_test count");
        }
        if ![AUX_DEV, AUX_HOLDOUT].contains(&entry_split.as_str()) {
            bail!("{key}: the split {entry_split:?} is not an aux split");
        }
        // R4: every entry says its tier, and it is L1 (or its dataset is whitelisted); its dataset
        // is in the licence file with the same licence.
        let tier = text("license_tier")?;
        if tier != "L1" && !AUX_L2_WHITELIST.contains(&dataset.as_str()) {
            bail!("{key}: licence tier {tier:?} is refused (R4: L1 only)");
        }
        let Some((_, spdx)) = licenses.get(&dataset) else {
            bail!("{key}: its dataset {dataset} is not in the aux licence file");
        };
        if text("license")? != *spdx {
            bail!("{key}: its licence is not the {spdx} of the aux licence file");
        }
        // No surviving annotation is of a test track: counted, never named.
        if let Some((_, name)) = key.split_once(':')
            && test_keys
                .get(&dataset)
                .is_some_and(|keys| keys.contains(&track_key(name)))
        {
            leaked += 1;
        }
        if entry_split == target {
            entries.push(AnnotEntry {
                key,
                dataset,
                group,
                license_tier: tier,
                body: e.clone(),
            });
        }
    }
    if leaked > 0 {
        bail!("{leaked} annotation entries are of tracks of the frozen test split");
    }
    entries.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(AuxAnnot {
        split: target,
        entries,
    })
}

#[cfg(test)]
mod guard_tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("guard-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn pinned_of(dir: &Path) -> Pinned {
        let manifest = dir.join("manifest.json");
        let split = dir.join("split.json");
        fs::write(&manifest, b"[]").unwrap();
        fs::write(
            &split,
            br#"{"assignments": {"a.wav": "dev", "b.wav": "dev", "c.wav": "test", "d.wav": "excluded"}}"#,
        )
        .unwrap();
        open_checked(
            &split,
            &manifest,
            &sha256_file(&split).unwrap(),
            &sha256_file(&manifest).unwrap(),
            "dev",
        )
        .unwrap()
    }

    #[test]
    fn a_missing_flag_or_another_split_is_refused() {
        let dir = Path::new("/nonexistent");
        assert!(open(None, Some(dir), Some(dir)).is_err());
        let refused: &[&str] = if test_allowed() {
            &["all", "excluded", ""]
        } else {
            &["test", "all", "excluded", ""]
        };
        for s in refused {
            let e = open(Some(s), Some(dir), Some(dir)).unwrap_err().to_string();
            assert!(e.contains("refused"), "{s}: {e}");
        }
        assert!(
            open(Some("dev"), None, Some(dir))
                .unwrap_err()
                .to_string()
                .contains("--split-file")
        );
        assert!(
            open(Some("dev"), Some(dir), None)
                .unwrap_err()
                .to_string()
                .contains("--manifest")
        );
    }

    #[test]
    fn a_file_with_another_hash_is_refused() {
        let dir = scratch("hash");
        let manifest = dir.join("manifest.json");
        let split = dir.join("split.json");
        fs::write(&manifest, b"[]").unwrap();
        fs::write(&split, br#"{"assignments": {}}"#).unwrap();
        // Neither is the frozen file.
        assert!(open(Some("dev"), Some(&split), Some(&manifest)).is_err());
        let (m, s) = (
            sha256_file(&manifest).unwrap(),
            sha256_file(&split).unwrap(),
        );
        assert!(open_checked(&split, &manifest, &s, &m, "dev").is_ok());
        assert!(open_checked(&split, &manifest, &s, "0", "dev").is_err());
        assert!(open_checked(&split, &manifest, "0", &m, "dev").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rows_must_be_dev_unique_and_complete_when_asked() {
        let dir = scratch("rows");
        let p = pinned_of(&dir);
        assert_eq!(p.dev().count(), 2);
        assert!(p.check_rows(["a.wav", "b.wav"], true).is_ok());
        assert!(p.check_rows(["a.wav"], false).is_ok());
        assert!(
            p.check_rows(["a.wav"], true)
                .unwrap_err()
                .to_string()
                .contains("no row")
        );
        assert!(
            p.check_rows(["a.wav", "a.wav"], false)
                .unwrap_err()
                .to_string()
                .contains("two rows")
        );
        assert!(
            p.check_rows(["c.wav"], false)
                .unwrap_err()
                .to_string()
                .contains("test")
        );
        assert!(p.check_rows(["d.wav"], false).is_err());
        assert!(p.check_rows(["z.wav"], false).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_artifact_of_another_split_or_manifest_is_refused() {
        let ok = json!({"split": "dev", "split_sha256": SPLIT_SHA256, "manifest_sha256": MANIFEST_SHA256});
        assert!(check_identity(Some(&ok), true).is_ok());
        assert!(check_identity(None, false).is_ok());
        assert!(check_identity(None, true).is_err());
        let mut other = ok.clone();
        other["manifest_sha256"] = json!("0");
        assert!(check_identity(Some(&other), false).is_err());
        let mut other = ok.clone();
        other["split_sha256"] = json!("0");
        assert!(check_identity(Some(&other), false).is_err());
        let mut other = ok.clone();
        other["split"] = json!("test");
        // The test split is an identity only in a build that may read it.
        assert_eq!(check_identity(Some(&other), false).is_ok(), test_allowed());
        other["split"] = json!("excluded");
        assert!(check_identity(Some(&other), false).is_err());
        // A legacy identity without the hashes passes unless one is required.
        let legacy = json!({"prior_mode": "none"});
        assert!(check_identity(Some(&legacy), false).is_ok());
        assert!(check_identity(Some(&legacy), true).is_err());
    }

    #[test]
    fn a_test_read_needs_the_whole_test_identity() {
        let ok = json!({"split": "test", "split_sha256": SPLIT_SHA256, "manifest_sha256": MANIFEST_SHA256});
        let t = Some("test");
        assert_eq!(
            check_identity_for_split(Some(&ok), false, t).is_ok(),
            test_allowed()
        );
        // Missing identity, a missing field, a wrong hash and a dev identity are all refused.
        assert!(check_identity_for_split(None, false, t).is_err());
        for key in ["split", "split_sha256", "manifest_sha256"] {
            let mut m = ok.clone();
            m.as_object_mut().unwrap().remove(key);
            assert!(
                check_identity_for_split(Some(&m), false, t).is_err(),
                "{key}"
            );
        }
        for key in ["split_sha256", "manifest_sha256"] {
            let mut m = ok.clone();
            m[key] = json!("0");
            assert!(
                check_identity_for_split(Some(&m), false, t).is_err(),
                "{key}"
            );
        }
        let mut dev = ok.clone();
        dev["split"] = json!("dev");
        assert!(check_identity_for_split(Some(&dev), false, t).is_err());
        // Dev reads are as before.
        assert!(check_identity_for_split(Some(&dev), true, Some("dev")).is_ok());
        assert!(check_identity_for_split(None, false, Some("dev")).is_ok());
    }

    fn test_split_dir(name: &str, tests: &[&str], devs: &[&str]) -> (std::path::PathBuf, Pinned) {
        let dir = scratch(name);
        let manifest = dir.join("manifest.json");
        let split = dir.join("split.json");
        fs::write(&manifest, b"[]").unwrap();
        let mut a = serde_json::Map::new();
        for t in tests {
            a.insert(t.to_string(), json!("test"));
        }
        for d in devs {
            a.insert(d.to_string(), json!("dev"));
        }
        fs::write(&split, json!({"assignments": a}).to_string()).unwrap();
        let p = open_checked(
            &split,
            &manifest,
            &sha256_file(&split).unwrap(),
            &sha256_file(&manifest).unwrap(),
            "test",
        )
        .unwrap();
        (dir, p)
    }

    #[test]
    fn a_test_split_reads_test_rows_only_and_names_itself() {
        let (dir, p) = test_split_dir("test-rows", &["/x/t1.wav", "/x/t2.wav"], &["/y/d1.wav"]);
        assert_eq!(p.dev().count(), 2);
        assert!(p.check_rows(["/x/t1.wav", "/x/t2.wav"], true).is_ok());
        assert!(p.check_rows(["/x/t1.wav"], true).is_err());
        assert!(
            p.check_rows(["/y/d1.wav"], false)
                .unwrap_err()
                .to_string()
                .contains("not test")
        );
        assert_eq!(p.identity()["split"], "test");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_test_split_has_the_count_and_no_name_twice_or_shared_with_dev() {
        let (dir, p) = test_split_dir("test-names", &["/x/t1.wav", "/x/t2.wav"], &["/y/d1.wav"]);
        assert!(p.check_test_tracks(2).is_ok());
        assert!(
            p.check_test_tracks(3)
                .unwrap_err()
                .to_string()
                .contains("not 3")
        );
        let _ = fs::remove_dir_all(&dir);
        let (dir, p) = test_split_dir("test-twice", &["/x/t.wav", "/z/t.wav"], &[]);
        assert!(
            p.check_test_tracks(2)
                .unwrap_err()
                .to_string()
                .contains("two test tracks")
        );
        let _ = fs::remove_dir_all(&dir);
        let (dir, p) = test_split_dir("test-leak", &["/x/t.wav"], &["/y/t.wav"]);
        assert!(
            p.check_test_tracks(1)
                .unwrap_err()
                .to_string()
                .contains("dev track has the file name")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// Without the feature `final-test-confirm`, `open` refuses `--split test` before it reads a file.
    #[cfg(not(feature = "final-test-confirm"))]
    #[test]
    fn the_default_build_refuses_the_test_split() {
        assert!(!test_allowed());
        let e = open(
            Some("test"),
            Some(Path::new("/nonexistent")),
            Some(Path::new("/nonexistent")),
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("refused"), "{e}");
    }

    /// With the feature, `--split test` gets as far as the hashes of the frozen files.
    #[cfg(feature = "final-test-confirm")]
    #[test]
    fn the_confirm_build_opens_test_and_still_checks_the_frozen_hashes() {
        assert!(test_allowed());
        let dir = scratch("confirm");
        let manifest = dir.join("manifest.json");
        let split = dir.join("split.json");
        fs::write(&manifest, b"[]").unwrap();
        fs::write(&split, br#"{"assignments": {}}"#).unwrap();
        let e = open(Some("test"), Some(&split), Some(&manifest))
            .unwrap_err()
            .to_string();
        assert!(e.contains("not the frozen manifest"), "{e}");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod aux_guard_tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("guard-aux-{name}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A frozen manifest with two dev tracks and two test tracks of `gtzan` and `ballroom`, and its
    /// split file.
    fn frozen(dir: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
        let manifest = dir.join("manifest.json");
        let split = dir.join("split.json");
        fs::write(
            &manifest,
            json!([
                {"audio": "/d/gtzan/genre.00001.wav", "dataset": "gtzan"},
                {"audio": "/d/gtzan/genre.00002.wav", "dataset": "gtzan"},
                {"audio": "/d/ballroom/Albums-Cafe_Paradiso-05.wav", "dataset": "ballroom"},
                {"audio": "/d/ballroom/Albums-Latin-02.wav", "dataset": "ballroom"},
            ])
            .to_string(),
        )
        .unwrap();
        fs::write(
            &split,
            json!({"assignments": {
                "/d/gtzan/genre.00001.wav": "dev",
                "/d/gtzan/genre.00002.wav": "test",
                "/d/ballroom/Albums-Cafe_Paradiso-05.wav": "test",
                "/d/ballroom/Albums-Latin-02.wav": "test",
            }})
            .to_string(),
        )
        .unwrap();
        (manifest, split)
    }

    fn row(key: &str, tier: &str) -> Value {
        let (dataset, name) = key.split_once(':').unwrap();
        json!({
            "key": key, "dataset": dataset, "audio": format!("{dataset}/{name}.wav"),
            "truth": {"beats": format!("{dataset}/{name}.beats")},
            "group": format!("{dataset}:g{}", name.len() % 2),
            "license_tier": tier, "truth_kind": "human",
        })
    }

    struct Aux {
        dir: std::path::PathBuf,
        frozen_manifest: std::path::PathBuf,
        manifest: std::path::PathBuf,
        split: std::path::PathBuf,
        hashes: (String, String, String),
    }

    impl Aux {
        fn hashes(&self) -> AuxHashes<'_> {
            AuxHashes {
                manifest: &self.hashes.0,
                split: &self.hashes.1,
                frozen_manifest: &self.hashes.2,
            }
        }
        fn open(&self, target: &'static str) -> Result<AuxPinned> {
            open_aux_checked(
                &self.split,
                &self.manifest,
                &self.frozen_manifest,
                self.hashes(),
                target,
            )
        }
    }

    /// Builds an aux corpus from `(row, split)` pairs; `corpus` is the value of each file's
    /// `corpus` field.
    fn aux(name: &str, rows: &[(Value, &str)], corpus: Option<&str>) -> Aux {
        let dir = scratch(name);
        let (frozen_manifest, _) = frozen(&dir);
        let manifest = dir.join("aux-manifest.json");
        let split = dir.join("aux-split.json");
        let mut m = json!({"rows": rows.iter().map(|(r, _)| r.clone()).collect::<Vec<_>>()});
        let mut s = json!({
            "assignments": rows.iter().map(|(r, s)| (r["key"].as_str().unwrap().to_string(), json!(s))).collect::<serde_json::Map<_, _>>(),
            "folds": {"slakh:t1": 3},
        });
        if let Some(c) = corpus {
            m["corpus"] = json!(c);
            s["corpus"] = json!(c);
        }
        fs::write(&manifest, m.to_string()).unwrap();
        fs::write(&split, s.to_string()).unwrap();
        let hashes = (
            sha256_file(&manifest).unwrap(),
            sha256_file(&split).unwrap(),
            sha256_file(&frozen_manifest).unwrap(),
        );
        Aux {
            dir,
            frozen_manifest,
            manifest,
            split,
            hashes,
        }
    }

    fn good() -> Aux {
        aux(
            "good",
            &[
                (row("slakh:t1", "L1"), "aux-holdout"),
                (row("slakh:t2", "L1"), "aux-dev"),
                (row("guitarset:p1", "L1"), "aux-dev"),
            ],
            Some("aux"),
        )
    }

    #[test]
    fn the_aux_dev_split_opens_with_its_rows_and_identity() {
        let a = good();
        let p = a.open(AUX_DEV).unwrap();
        assert_eq!(p.split(), "aux-dev");
        let keys: Vec<&str> = p.rows().iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, ["guitarset:p1", "slakh:t2"]);
        assert!(p.is_member("slakh:t2") && !p.is_member("slakh:t1"));
        let id = p.identity();
        assert_eq!(id["corpus"], "aux");
        assert_eq!(id["split"], "aux-dev");
        assert_eq!(id["tracks"], 2);
        assert_eq!(id["aux_manifest_sha256"], a.hashes.0);
        assert!(check_aux_identity_against(Some(&id), true, a.hashes()).is_ok());
        let h = a.open(AUX_HOLDOUT).unwrap();
        assert_eq!(h.rows().len(), 1);
        assert_eq!(h.fold_of("slakh:t1"), Some(3));
        let _ = fs::remove_dir_all(&a.dir);
    }

    #[test]
    fn a_missing_flag_or_a_split_other_than_aux_dev_is_refused() {
        let dir = Path::new("/nonexistent");
        assert!(open_aux(None, Some(dir), Some(dir), Some(dir)).is_err());
        // The frozen splits never go through the aux guard, and the holdout needs the feature.
        let refused: &[&str] = if test_allowed() {
            &["dev", "test", "all", ""]
        } else {
            &["dev", "test", "aux-holdout", "all", ""]
        };
        for s in refused {
            let e = open_aux(Some(s), Some(dir), Some(dir), Some(dir))
                .unwrap_err()
                .to_string();
            assert!(e.contains("refused"), "{s}: {e}");
        }
        for (a, b, c, what) in [
            (None, Some(dir), Some(dir), "--aux-split"),
            (Some(dir), None, Some(dir), "--aux-manifest"),
            (Some(dir), Some(dir), None, "--manifest"),
        ] {
            let e = open_aux(Some("aux-dev"), a, b, c).unwrap_err().to_string();
            assert!(e.contains(what), "{e}");
        }
    }

    #[test]
    fn a_file_with_another_hash_is_refused() {
        let a = good();
        let wrong = |m: &str, s: &str, f: &str| {
            open_aux_checked(
                &a.split,
                &a.manifest,
                &a.frozen_manifest,
                AuxHashes {
                    manifest: m,
                    split: s,
                    frozen_manifest: f,
                },
                AUX_DEV,
            )
        };
        assert!(wrong(&a.hashes.0, &a.hashes.1, &a.hashes.2).is_ok());
        assert!(wrong("0", &a.hashes.1, &a.hashes.2).is_err());
        assert!(wrong(&a.hashes.0, "0", &a.hashes.2).is_err());
        assert!(wrong(&a.hashes.0, &a.hashes.1, "0").is_err());
        // The pinned build is not any of these files.
        assert!(
            open_aux(
                Some("aux-dev"),
                Some(&a.split),
                Some(&a.manifest),
                Some(&a.frozen_manifest)
            )
            .is_err()
        );
        let _ = fs::remove_dir_all(&a.dir);
    }

    #[test]
    fn a_file_that_is_not_corpus_aux_is_refused() {
        for corpus in [None, Some("frozen"), Some("")] {
            let a = aux("corpus", &[(row("slakh:t1", "L1"), "aux-dev")], corpus);
            let e = a.open(AUX_DEV).unwrap_err().to_string();
            assert!(e.contains("corpus"), "{corpus:?}: {e}");
            let _ = fs::remove_dir_all(&a.dir);
        }
    }

    #[test]
    fn a_track_that_is_in_the_frozen_manifest_is_refused_by_key_or_audio() {
        // The name of a dev or test track of the frozen manifest, in any spelling, in the key or
        // in the audio file.
        for key in [
            "gtzan:genre_00001",
            "gtzan:Genre.00002",
            "ballroom:albums-cafe_paradiso-05",
        ] {
            let a = aux("frozen-key", &[(row(key, "L1"), "aux-dev")], Some("aux"));
            let e = a.open(AUX_DEV).unwrap_err().to_string();
            assert!(e.contains("frozen manifest"), "{key}: {e}");
            let _ = fs::remove_dir_all(&a.dir);
        }
        let mut r = row("slakh:t9", "L1");
        r["audio"] = json!("elsewhere/Albums-Latin-02.flac");
        let a = aux("frozen-audio", &[(r, "aux-dev")], Some("aux"));
        assert!(a.open(AUX_DEV).unwrap_err().to_string().contains("frozen"));
        let _ = fs::remove_dir_all(&a.dir);
        assert_eq!(track_key("/x/Genre.00012.wav"), "genre_00012");
        assert_eq!(track_key("Albums-Latin-02"), "albums_latin_02");
    }

    #[test]
    fn a_row_of_another_tier_than_l1_is_refused_and_the_l2_list_is_empty() {
        assert!(AUX_L2_WHITELIST.is_empty());
        for tier in ["L2", "NC", "", "l1"] {
            let a = aux(
                "tier",
                &[(row("medleydb:m1", tier), "aux-dev")],
                Some("aux"),
            );
            let e = a.open(AUX_DEV).unwrap_err().to_string();
            assert!(e.contains("refused"), "{tier}: {e}");
            let _ = fs::remove_dir_all(&a.dir);
        }
        let mut r = row("slakh:t1", "L1");
        r["truth_kind"] = json!("guessed");
        let a = aux("kind", &[(r, "aux-dev")], Some("aux"));
        assert!(a.open(AUX_DEV).is_err());
        let _ = fs::remove_dir_all(&a.dir);
    }

    #[test]
    fn the_manifest_and_the_split_hold_the_same_tracks_once_each() {
        let twice = aux(
            "twice",
            &[
                (row("slakh:t1", "L1"), "aux-dev"),
                (row("slakh:t1", "L1"), "aux-dev"),
            ],
            Some("aux"),
        );
        assert!(
            twice
                .open(AUX_DEV)
                .unwrap_err()
                .to_string()
                .contains("twice")
        );
        let bad_split = aux("bad-split", &[(row("slakh:t1", "L1"), "test")], Some("aux"));
        assert!(bad_split.open(AUX_DEV).is_err(), "no frozen split name");
        let a = good();
        let mut s: Value = serde_json::from_slice(&fs::read(&a.split).unwrap()).unwrap();
        s["assignments"].as_object_mut().unwrap().remove("slakh:t2");
        fs::write(&a.split, s.to_string()).unwrap();
        let h = (
            a.hashes.0.clone(),
            sha256_file(&a.split).unwrap(),
            a.hashes.2.clone(),
        );
        let e = open_aux_checked(
            &a.split,
            &a.manifest,
            &a.frozen_manifest,
            AuxHashes {
                manifest: &h.0,
                split: &h.1,
                frozen_manifest: &h.2,
            },
            AUX_DEV,
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("same tracks"), "{e}");
        let mut r = row("slakh:t1", "L1");
        r["key"] = json!("t1");
        let a2 = aux("key-shape", &[(r, "aux-dev")], Some("aux"));
        assert!(
            a2.open(AUX_DEV)
                .unwrap_err()
                .to_string()
                .contains("dataset:name")
        );
        let _ = fs::remove_dir_all(&a.dir);
    }

    #[test]
    fn rows_must_be_of_the_split_unique_and_complete_when_asked() {
        let a = good();
        let p = a.open(AUX_DEV).unwrap();
        assert!(p.check_rows(["slakh:t2", "guitarset:p1"], true).is_ok());
        assert!(p.check_rows(["slakh:t2"], false).is_ok());
        assert!(
            p.check_rows(["slakh:t2"], true)
                .unwrap_err()
                .to_string()
                .contains("no row")
        );
        assert!(
            p.check_rows(["slakh:t2", "slakh:t2"], false)
                .unwrap_err()
                .to_string()
                .contains("two rows")
        );
        assert!(
            p.check_rows(["slakh:t1"], false)
                .unwrap_err()
                .to_string()
                .contains("aux-holdout")
        );
        assert!(p.check_rows(["slakh:zz"], false).is_err());
        let _ = fs::remove_dir_all(&a.dir);
    }

    #[test]
    fn an_aux_artifact_says_corpus_aux_and_its_hashes_and_split() {
        let a = good();
        let h = a.hashes();
        let ok = json!({"corpus": "aux", "split": "aux-dev", "aux_split_sha256": a.hashes.1, "aux_manifest_sha256": a.hashes.0});
        assert!(check_aux_identity_against(Some(&ok), true, h).is_ok());
        assert!(check_aux_identity_against(None, false, h).is_ok());
        assert!(check_aux_identity_against(None, true, h).is_err());
        // No corpus, or a frozen identity: refused whether or not one is required.
        for meta in [
            json!({"split": "aux-dev", "aux_split_sha256": a.hashes.1, "aux_manifest_sha256": a.hashes.0}),
            json!({"corpus": "frozen", "split": "dev", "split_sha256": SPLIT_SHA256, "manifest_sha256": MANIFEST_SHA256}),
            json!({"split": "dev", "split_sha256": SPLIT_SHA256, "manifest_sha256": MANIFEST_SHA256}),
            json!({"prior_mode": "none"}),
        ] {
            assert!(
                check_aux_identity_against(Some(&meta), false, h).is_err(),
                "{meta}"
            );
        }
        for key in ["aux_split_sha256", "aux_manifest_sha256", "split", "corpus"] {
            let mut m = ok.clone();
            m.as_object_mut().unwrap().remove(key);
            assert!(
                check_aux_identity_against(Some(&m), false, h).is_err(),
                "{key}"
            );
        }
        for key in ["aux_split_sha256", "aux_manifest_sha256"] {
            let mut m = ok.clone();
            m[key] = json!("0");
            assert!(
                check_aux_identity_against(Some(&m), false, h).is_err(),
                "{key}"
            );
        }
        for split in ["dev", "test", "all"] {
            let mut m = ok.clone();
            m["split"] = json!(split);
            assert!(
                check_aux_identity_against(Some(&m), false, h).is_err(),
                "{split}"
            );
        }
        let mut holdout = ok.clone();
        holdout["split"] = json!("aux-holdout");
        assert_eq!(
            check_aux_identity_against(Some(&holdout), false, h).is_ok(),
            test_allowed()
        );
        let _ = fs::remove_dir_all(&a.dir);
    }

    #[test]
    fn the_pinned_aux_identity_is_not_a_frozen_one_and_the_other_way_round() {
        // An aux identity written by a pinned build passes the pinned aux check only; the frozen
        // check, which the aux files do not satisfy, is left as it is.
        let aux_id = json!({"corpus": "aux", "split": "aux-dev", "aux_split_sha256": AUX_SPLIT_SHA256, "aux_manifest_sha256": AUX_MANIFEST_SHA256});
        assert!(check_aux_identity(Some(&aux_id), true).is_ok());
        assert!(
            check_identity(Some(&aux_id), true).is_err(),
            "no frozen hashes"
        );
        let frozen_id = json!({"split": "dev", "split_sha256": SPLIT_SHA256, "manifest_sha256": MANIFEST_SHA256});
        assert!(check_identity(Some(&frozen_id), true).is_ok());
        assert!(check_aux_identity(Some(&frozen_id), false).is_err());
        assert!(check_aux_identity(None, true).is_err());
    }

    #[test]
    fn an_aux_holdout_read_needs_the_whole_holdout_identity() {
        let a = good();
        let _ = &a;
        let ok = json!({"corpus": "aux", "split": "aux-holdout", "aux_split_sha256": AUX_SPLIT_SHA256, "aux_manifest_sha256": AUX_MANIFEST_SHA256});
        let h = Some("aux-holdout");
        assert_eq!(
            check_aux_identity_for_split(Some(&ok), false, h).is_ok(),
            test_allowed()
        );
        assert!(check_aux_identity_for_split(None, false, h).is_err());
        let mut dev = ok.clone();
        dev["split"] = json!("aux-dev");
        assert!(check_aux_identity_for_split(Some(&dev), false, h).is_err());
        assert!(check_aux_identity_for_split(Some(&dev), true, Some("aux-dev")).is_ok());
        assert!(check_aux_identity_for_split(None, false, Some("aux-dev")).is_ok());
        let _ = fs::remove_dir_all(&a.dir);
    }

    #[test]
    fn the_default_build_refuses_the_aux_holdout() {
        if !test_allowed() {
            let e = open_aux(Some("aux-holdout"), None, None, None)
                .unwrap_err()
                .to_string();
            assert!(
                e.contains("refused") && e.contains("final-test-confirm"),
                "{e}"
            );
        } else {
            // With the feature the holdout gets as far as the missing files.
            let e = open_aux(Some("aux-holdout"), None, None, None)
                .unwrap_err()
                .to_string();
            assert!(e.contains("--aux-split"), "{e}");
        }
    }

    #[test]
    fn the_frozen_test_count_is_an_integer_of_the_dataset() {
        let dir = scratch("count");
        let (manifest, split) = frozen(&dir);
        let (m, s) = (
            sha256_file(&manifest).unwrap(),
            sha256_file(&split).unwrap(),
        );
        let count = |d: &str| frozen_test_count_checked(&split, &manifest, &s, &m, d);
        assert_eq!(count("gtzan").unwrap(), 1);
        assert_eq!(count("ballroom").unwrap(), 2);
        assert_eq!(count("smd").unwrap(), 0);
        assert!(frozen_test_count_checked(&split, &manifest, "0", &m, "gtzan").is_err());
        assert!(frozen_test_count_checked(&split, &manifest, &s, "0", "gtzan").is_err());
        // The pinned build refuses a file that is not the frozen one.
        assert!(frozen_test_count(&split, &manifest, "gtzan").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    fn annot_doc(excluded: Value, entries: Vec<Value>) -> Value {
        json!({"corpus": "aux", "kind": "annot", "excluded_test": excluded, "entries": entries})
    }

    fn annot_entry(key: &str, split: &str) -> Value {
        json!({"key": key, "dataset": key.split_once(':').unwrap().0, "group": key, "split": split, "license_tier": "L1", "license": "CC0-1.0", "beats": [0.5, 1.0]})
    }

    fn open_annot(
        name: &str,
        doc: &Value,
        target: &'static str,
    ) -> (Result<AuxAnnot>, std::path::PathBuf) {
        let dir = scratch(name);
        let (manifest, split) = frozen(&dir);
        let annot = dir.join("aux-annot.json");
        fs::write(&annot, doc.to_string()).unwrap();
        let licenses = dir.join("aux-licenses.json");
        let datasets: serde_json::Map<String, Value> = ["gtzan", "ballroom", "salami"]
            .iter()
            .map(|d| {
                (
                    (*d).to_string(),
                    json!({"tier": "L1", "license": "CC0-1.0"}),
                )
            })
            .collect();
        fs::write(
            &licenses,
            json!({"approved_l2": [], "datasets": datasets}).to_string(),
        )
        .unwrap();
        let r = open_aux_annot_checked(
            target,
            &annot,
            &split,
            &manifest,
            AnnotHashes {
                annot: &sha256_file(&annot).unwrap(),
                licenses: &sha256_file(&licenses).unwrap(),
                split: &sha256_file(&split).unwrap(),
                manifest: &sha256_file(&manifest).unwrap(),
            },
        );
        (r, dir)
    }

    #[test]
    fn an_annotation_of_another_tier_or_licence_is_refused() {
        let mut entry = annot_entry("salami:s1", "aux-dev");
        entry["license_tier"] = json!("L2");
        let (r, dir) = open_annot(
            "annot-l2",
            &annot_doc(json!({"salami": 0}), vec![entry]),
            AUX_DEV,
        );
        assert!(r.unwrap_err().to_string().contains("R4"));
        let _ = fs::remove_dir_all(&dir);
        // No tier at all, another licence than the file's, a dataset the file does not know.
        let mut no_tier = annot_entry("salami:s1", "aux-dev");
        no_tier.as_object_mut().unwrap().remove("license_tier");
        let mut other = annot_entry("salami:s1", "aux-dev");
        other["license"] = json!("CC-BY-NC-4.0");
        let unknown = annot_entry("rwc:r1", "aux-dev");
        for (entry, ds, what) in [
            (no_tier, "salami", "license_tier"),
            (other, "salami", "CC0-1.0"),
            (unknown, "rwc", "licence file"),
        ] {
            let (r, dir) = open_annot(
                "annot-lic",
                &annot_doc(json!({ds: 0}), vec![entry]),
                AUX_DEV,
            );
            let e = r.unwrap_err().to_string();
            assert!(e.contains(what), "{what}: {e}");
            let _ = fs::remove_dir_all(&dir);
        }
        // The licence file is the pinned one, and has no L2 dataset and no approved L2 list.
        let (r, dir) = open_annot(
            "annot-lic-ok",
            &annot_doc(json!({"salami": 0}), vec![]),
            AUX_DEV,
        );
        assert!(r.is_ok());
        let licenses = dir.join("aux-licenses.json");
        let annot = dir.join("aux-annot.json");
        let (manifest, split) = (dir.join("manifest.json"), dir.join("split.json"));
        let open = |sha: &str| {
            open_aux_annot_checked(
                AUX_DEV,
                &annot,
                &split,
                &manifest,
                AnnotHashes {
                    annot: &sha256_file(&annot).unwrap(),
                    licenses: sha,
                    split: &sha256_file(&split).unwrap(),
                    manifest: &sha256_file(&manifest).unwrap(),
                },
            )
        };
        assert!(open("0").unwrap_err().to_string().contains("licence file"));
        for bad in [
            json!({"approved_l2": ["rwc"], "datasets": {"salami": {"tier": "L1", "license": "CC0-1.0"}}}),
            json!({"approved_l2": [], "datasets": {"rwc": {"tier": "L2", "license": "unclear"}}}),
        ] {
            fs::write(&licenses, bad.to_string()).unwrap();
            let e = open(&sha256_file(&licenses).unwrap())
                .unwrap_err()
                .to_string();
            assert!(e.contains("L2") || e.contains("R4"), "{e}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_annotation_corpus_drops_exactly_the_test_tracks_of_each_dataset() {
        let doc = annot_doc(
            json!({"gtzan": 1, "ballroom": 2, "salami": 0}),
            vec![
                annot_entry("gtzan:genre_00001", "aux-dev"),
                annot_entry("ballroom:albums_other_01", "aux-holdout"),
                annot_entry("salami:s100", "aux-dev"),
            ],
        );
        let (r, dir) = open_annot("annot-ok", &doc, AUX_DEV);
        let a = r.unwrap();
        assert_eq!(a.split(), "aux-dev");
        let keys: Vec<&str> = a.entries().iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["gtzan:genre_00001", "salami:s100"]);
        let _ = fs::remove_dir_all(&dir);
        // The count of one dataset is wrong: too few dropped (a leak), or too many (a mapping that
        // matched too much).
        for excluded in [
            json!({"gtzan": 0, "ballroom": 2}),
            json!({"gtzan": 2, "ballroom": 2}),
            json!({"gtzan": 1, "ballroom": 1}),
        ] {
            let doc = annot_doc(excluded, vec![annot_entry("gtzan:genre_00001", "aux-dev")]);
            let (r, dir) = open_annot("annot-count", &doc, AUX_DEV);
            let e = r.unwrap_err().to_string();
            assert!(e.contains("frozen split has"), "{e}");
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn an_annotation_of_a_test_track_is_counted_and_never_named() {
        // `genre.00002` and `Albums-Latin-02` are test tracks: an entry with their key survives
        // only if the generator failed, and the error says how many, not which.
        let doc = annot_doc(
            json!({"gtzan": 1, "ballroom": 2}),
            vec![
                annot_entry("gtzan:genre_00002", "aux-dev"),
                annot_entry("ballroom:Albums-Latin-02", "aux-dev"),
                annot_entry("gtzan:genre_00001", "aux-dev"),
            ],
        );
        let (r, dir) = open_annot("annot-leak", &doc, AUX_DEV);
        let e = r.unwrap_err().to_string();
        assert!(e.contains("2 annotation entries"), "{e}");
        assert!(
            !e.contains("genre_00002") && !e.to_lowercase().contains("latin"),
            "{e}"
        );
        let _ = fs::remove_dir_all(&dir);
        // A dataset with no excluded count, another corpus, a duplicate key, a foreign split.
        for (doc, what) in [
            (
                annot_doc(
                    json!({"gtzan": 1}),
                    vec![annot_entry("salami:s1", "aux-dev")],
                ),
                "excluded_test",
            ),
            (
                json!({"corpus": "frozen", "excluded_test": {}, "entries": []}),
                "corpus",
            ),
            (
                annot_doc(
                    json!({"salami": 0}),
                    vec![
                        annot_entry("salami:s1", "aux-dev"),
                        annot_entry("salami:s1", "aux-dev"),
                    ],
                ),
                "twice",
            ),
            (
                annot_doc(json!({"salami": 0}), vec![annot_entry("salami:s1", "test")]),
                "not an aux split",
            ),
        ] {
            let (r, dir) = open_annot("annot-bad", &doc, AUX_DEV);
            let e = r.unwrap_err().to_string();
            assert!(e.contains(what), "{what}: {e}");
            let _ = fs::remove_dir_all(&dir);
        }
        // The pinned build refuses a file that is not the pinned one, and the default build the
        // holdout.
        assert!(
            open_aux_annot(Some("aux-dev"), Some(Path::new("/nonexistent")), None, None).is_err()
        );
        if !test_allowed() {
            assert!(open_aux_annot(Some("aux-holdout"), None, None, None).is_err());
        }
    }
}
