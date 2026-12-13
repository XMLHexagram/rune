//! `eval --priors FILE` and `--split-file FILE`: the semantic priors of the tracks, and the pinned
//! dev/test split a prior run must use.
//!
//! A priors file is JSON lines, `{"audio": KEY, "prior": SemanticPrior}`. `KEY` is the track's audio
//! path as the manifest has it, or the hash of that path (the name of its chart in a dump), or the
//! end of the path (`Ballroom/ChaChaCha/Albums-Cafe_Paradiso-05.wav` or just the file name when
//! that is unique among the keys). A track with no line is analysed with no prior (`prior_mode`
//! `none` in its row), and a key that names no track of the run is an error: a prior run must say
//! what it did not use.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use chart_analyzer::SemanticPrior;
use serde::Deserialize;

use super::data::Track;

#[derive(Deserialize)]
struct Line {
    audio: String,
    prior: SemanticPrior,
}

/// The priors of a run, by key.
pub struct PriorTable {
    by_key: HashMap<String, SemanticPrior>,
}

impl PriorTable {
    pub fn load(path: &Path) -> Result<PriorTable> {
        let text = fs::read_to_string(path).with_context(|| path.display().to_string())?;
        Self::parse(&text).with_context(|| path.display().to_string())
    }

    pub fn parse(text: &str) -> Result<PriorTable> {
        let mut by_key = HashMap::new();
        for (i, line) in text
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty())
        {
            let l: Line = serde_json::from_str(line).with_context(|| format!("line {}", i + 1))?;
            if by_key.insert(l.audio.clone(), l.prior).is_some() {
                bail!("line {}: {:?} is there twice", i + 1, l.audio);
            }
        }
        Ok(PriorTable { by_key })
    }

    pub fn len(&self) -> usize {
        self.by_key.len()
    }

    /// The key of the table that names `audio`: the path as given, its hash, or the end of it.
    fn key_of(&self, audio: &str, hash: &str) -> Option<&str> {
        if let Some((k, _)) = self.by_key.get_key_value(audio) {
            return Some(k);
        }
        if let Some((k, _)) = self.by_key.get_key_value(hash) {
            return Some(k);
        }
        let mut ends = self
            .by_key
            .keys()
            .filter(|k| !k.starts_with('/') && audio.ends_with(&format!("/{k}")));
        let first = ends.next()?;
        // A key that ends several paths names none of them by itself: that is the caller's check.
        Some(first.as_str())
    }

    /// The prior of the track, if the table has one.
    pub fn get(&self, t: &Track, hash: &str) -> Option<&SemanticPrior> {
        let audio = t.audio.display().to_string();
        self.key_of(&audio, hash).and_then(|k| self.by_key.get(k))
    }

    /// Every key must name exactly one of `tracks`, and no two keys the same track.
    pub fn check_against(&self, tracks: &[Track], hash: impl Fn(&str) -> String) -> Result<()> {
        let mut used: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for t in tracks {
            let audio = t.audio.display().to_string();
            if let Some(k) = self.key_of(&audio, &hash(&audio)) {
                used.entry(k.to_string()).or_default().push(audio);
            }
        }
        let unused: Vec<&String> = self
            .by_key
            .keys()
            .filter(|k| !used.contains_key(k.as_str()))
            .collect();
        if !unused.is_empty() {
            bail!(
                "{} prior keys name no track (first: {:?})",
                unused.len(),
                unused.first()
            );
        }
        if let Some((k, audios)) = used.iter().find(|(_, a)| a.len() > 1) {
            bail!("the prior key {k:?} names {} tracks", audios.len());
        }
        Ok(())
    }
}

/// `prior_mode` of a row: `none` (no prior given to the run), `some` (a prior for this track) or
/// `absent` (a priors file, none for this track).
pub fn mode(table: Option<&PriorTable>, prior: Option<&SemanticPrior>) -> &'static str {
    match (table, prior) {
        (None, _) => "none",
        (Some(_), Some(_)) => "some",
        (Some(_), None) => "absent",
    }
}

/// The pinned split: the dev tracks of `split.json` (its `assignments`) must be exactly the tracks
/// the code's rule (`assign_splits`) puts in dev, the GTZAN fault-filtered lists must have been
/// used (otherwise GTZAN would be split by file, not by artist), and no pinned track may be
/// missing from the run. A track the file has not seen is an error as well.
pub fn check_pinned_split(path: &Path, tracks: &[Track], gtzan_lists: bool) -> Result<()> {
    if !gtzan_lists {
        bail!("the GTZAN fault-filtered lists are missing: the split cannot be the pinned one");
    }
    let doc: serde_json::Value =
        serde_json::from_slice(&fs::read(path).with_context(|| path.display().to_string())?)?;
    let pinned: BTreeMap<String, String> = doc["assignments"]
        .as_object()
        .with_context(|| format!("{} has no assignments", path.display()))?
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
        .collect();
    let dev = |it: &mut dyn Iterator<Item = (&str, &str)>| -> BTreeSet<String> {
        it.filter(|&(_, s)| s == "dev")
            .map(|(k, _)| k.to_string())
            .collect()
    };
    let want = dev(&mut pinned.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    let got = dev(&mut tracks
        .iter()
        .map(|t| (t.audio.to_str().unwrap_or(""), t.split)));
    if want != got {
        let missing = want.difference(&got).count();
        let extra = got.difference(&want).count();
        bail!(
            "the dev tracks differ from {}: {missing} pinned dev tracks are not dev here, \
             {extra} dev tracks are not pinned ({} pinned, {} here)",
            path.display(),
            want.len(),
            got.len()
        );
    }
    for t in tracks {
        let audio = t.audio.display().to_string();
        match pinned.get(&audio) {
            Some(s) if s == t.split => {}
            Some(s) => bail!("{audio} is {s} in {} and {} here", path.display(), t.split),
            None => bail!("{audio} is not in {}", path.display()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_reads_lines_and_refuses_a_key_twice() {
        let t = PriorTable::parse(
            "{\"audio\":\"a.wav\",\"prior\":{\"beatless_hint\":{\"value\":0.5,\"confidence\":0.9}}}\n\n\
             {\"audio\":\"b.wav\",\"prior\":{}}\n",
        )
        .unwrap();
        assert_eq!(t.len(), 2);
        assert!(
            PriorTable::parse("{\"audio\":\"a\",\"prior\":{}}\n{\"audio\":\"a\",\"prior\":{}}")
                .is_err()
        );
        assert!(PriorTable::parse("{\"audio\":\"a\"}").is_err());
    }

    #[test]
    fn a_key_is_a_path_a_hash_or_the_end_of_a_path() {
        let t = PriorTable::parse(
            "{\"audio\":\"/x/y/a.wav\",\"prior\":{}}\n{\"audio\":\"h1\",\"prior\":{}}\n{\"audio\":\"d/b.wav\",\"prior\":{}}",
        )
        .unwrap();
        assert!(t.key_of("/x/y/a.wav", "zz").is_some());
        assert!(t.key_of("/q/a.wav", "h1").is_some());
        assert!(t.key_of("/q/r/d/b.wav", "zz").is_some());
        assert!(t.key_of("/q/r/c/b.wav", "zz").is_none());
        assert_eq!(mode(None, None), "none");
        assert_eq!(mode(Some(&t), None), "absent");
        assert_eq!(mode(Some(&t), Some(&SemanticPrior::default())), "some");
    }
}
