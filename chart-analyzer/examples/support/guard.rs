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
