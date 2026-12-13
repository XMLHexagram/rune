//! What the session keeps of the semantic prior of the playing file, and the generation that tells
//! a stale feed analysis from the current one.
//!
//! The prior of a file is resolved from the catalog (a SQLite query, later maybe a decode), so it
//! is done once for a file and kept: a status report arrives every progress tick and must not
//! query again. It is resolved again when the item changes (another path), when the set of
//! attached controllers changes (a controller that attaches now gets the chart the file would
//! get now, with the semantic row a scan or the CLI made meanwhile), and when asked to.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use uuid::Uuid;
use visualizer::SemanticPrior;

/// A resolved prior and the key that names what it depends on (empty: the signal alone, and the
/// content unknown).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ResolvedPrior {
    pub prior: Option<SemanticPrior>,
    pub prior_key: String,
}

/// The resolved prior of one file of one library.
#[derive(Default)]
pub(super) struct PriorCache {
    entry: Option<(Uuid, PathBuf, ResolvedPrior)>,
}

impl PriorCache {
    /// The kept prior of `path` in `library`, unless `refresh` asks for a new one.
    pub fn get(&self, library: Uuid, path: &Path, refresh: bool) -> Option<&ResolvedPrior> {
        if refresh {
            return None;
        }
        self.entry
            .as_ref()
            .filter(|(l, p, _)| *l == library && p == path)
            .map(|(_, _, resolved)| resolved)
    }

    pub fn put(&mut self, library: Uuid, path: &Path, resolved: ResolvedPrior) {
        self.entry = Some((library, path.to_path_buf(), resolved));
    }
}

/// A counter shared with the analyses in flight: an analysis made for generation `g` may deliver
/// its chart only while `g` is still the current one.
#[derive(Clone, Default)]
pub(super) struct FeedGeneration(Arc<AtomicU64>);

impl FeedGeneration {
    /// A new generation: everything started before it is stale. Returns it.
    pub fn next(&self) -> u64 {
        self.0.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub fn is_current(&self, generation: u64) -> bool {
        self.0.load(Ordering::Acquire) == generation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(key: &str) -> ResolvedPrior {
        ResolvedPrior {
            prior: None,
            prior_key: key.to_owned(),
        }
    }

    #[test]
    fn a_prior_is_kept_for_its_file_and_not_for_another() {
        let lib = Uuid::from_u128(1);
        let mut cache = PriorCache::default();
        assert!(cache.get(lib, Path::new("a.flac"), false).is_none());
        cache.put(lib, Path::new("a.flac"), resolved("t3|h|1"));
        assert_eq!(
            cache.get(lib, Path::new("a.flac"), false),
            Some(&resolved("t3|h|1"))
        );
        // Another file, or the same path in another library: not the kept one.
        assert!(cache.get(lib, Path::new("b.flac"), false).is_none());
        assert!(
            cache
                .get(Uuid::from_u128(2), Path::new("a.flac"), false)
                .is_none()
        );
    }

    #[test]
    fn a_refresh_ignores_what_is_kept_and_a_new_put_replaces_it() {
        let lib = Uuid::from_u128(1);
        let mut cache = PriorCache::default();
        cache.put(lib, Path::new("a.flac"), resolved("t3|h|1"));
        assert!(cache.get(lib, Path::new("a.flac"), true).is_none());
        // The semantic row came after the cold resolve: the controller attach resolves again.
        cache.put(lib, Path::new("a.flac"), resolved("t1|h|1|full_285d"));
        assert_eq!(
            cache.get(lib, Path::new("a.flac"), false),
            Some(&resolved("t1|h|1|full_285d"))
        );
    }

    #[test]
    fn an_analysis_of_an_older_generation_is_stale() {
        let generation = FeedGeneration::default();
        let cold = generation.next();
        assert!(generation.is_current(cold));
        // Cold task still running when the upgraded prior starts a second one.
        let upgraded = generation.next();
        assert!(!generation.is_current(cold) && generation.is_current(upgraded));
        // The cold task finishing first or last, it never delivers; the upgraded one does.
        let shared = generation.clone();
        assert!(shared.is_current(upgraded) && !shared.is_current(cold));
        // An item change (a bump with nothing started) makes both stale.
        generation.next();
        assert!(!generation.is_current(upgraded));
    }
}
