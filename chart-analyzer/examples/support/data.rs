//! What `eval` evaluates: the tracks of the manifest and of the prototype corpus, their cells, drum
//! tags, truth, and the dev/test split. Everything here is data and rules in code, so that the
//! split and the cells can be regenerated (`eval --make-split FILE`).

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::metrics;

/// Whether a cell's music has drums. Independent of the analyzer: it is what the dataset and the
/// genre say, so that the phantom-drum rate can be read on the cells that have none, and the drum
/// gates on the cells that have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Drums {
    Yes,
    No,
    Unknown,
}

impl Drums {
    pub fn name(self) -> &'static str {
        match self {
            Drums::Yes => "yes",
            Drums::No => "no",
            Drums::Unknown => "unknown",
        }
    }
}

/// The drum tag of a cell, by the cell name's prefix (the first row that matches):
///
/// - GTZAN blues and country: unknown (they hold drumless acoustic tracks; telling them apart
///   would take listening, per track);
/// - GTZAN classical: no drums. Spot check (no listening: the file names carry nothing and the
///   WAV files have no tags, so the check is by Sturm 2013, "The GTZAN dataset: its contents, its
///   faults", arXiv:1306.1461, which lists the artists of the excerpts by index): `classical.00000`
///   and `.00005` are J. S. Bach, `.00012` and `.00025` Mozart, `.00031` Debussy, `.00036` Ravel,
///   `.00040` Dutilleux, `.00065` Schubert, `.00070` Haydn, `.00085` Grainger, `.00092` Vivaldi:
///   orchestral, chamber, keyboard and choral music, with no drum kit;
/// - GTZAN jazz: unknown (brushes, and drumless trios);
/// - GTZAN disco, hiphop, metal, pop, reggae, rock: drums;
/// - Ballroom Waltz and Viennese waltz: unknown (many are string or piano arrangements with no
///   drums); the other Ballroom styles: drums;
/// - ASAP and SMD: solo piano, no drums;
/// - the prototype corpus: built songs have drums, the rubato piano has none, the real songs are
///   not tagged.
const DRUM_TAGS: &[(&str, Drums)] = &[
    ("gtzan/classical", Drums::No),
    ("gtzan/blues", Drums::Unknown),
    ("gtzan/country", Drums::Unknown),
    ("gtzan/jazz", Drums::Unknown),
    ("gtzan/", Drums::Yes),
    ("ballroom/Waltz", Drums::Unknown),
    ("ballroom/VienneseWaltz", Drums::Unknown),
    ("ballroom/", Drums::Yes),
    ("asap/", Drums::No),
    ("smd/", Drums::No),
    ("corpus/built", Drums::Yes),
    ("corpus/rubato", Drums::No),
    ("corpus/real", Drums::Unknown),
];

/// Tracks the owner ruled to have no drums, by listening, though their cell tags them as drum
/// tracks: the path's end under the eval data, the date and the source of each. The manifest is
/// not edited. A later gate reads them as drum = no (`owner_drums`), and they stay in their cells
/// for every other metric.
pub const OWNER_NO_DRUMS: [(&str, &str, &str); 6] = [
    (
        "ballroom/BallroomData/Rumba-Misc/Media-103615.wav",
        "2026-12-08",
        "owner listening",
    ),
    (
        "gtzan/genres/disco/disco.00047.wav",
        "2026-12-08",
        "owner listening",
    ),
    (
        "gtzan/genres/pop/pop.00007.wav",
        "2026-12-08",
        "owner listening",
    ),
    (
        "gtzan/genres/pop/pop.00011.wav",
        "2026-12-08",
        "owner listening",
    ),
    (
        "ballroom/BallroomData/Rumba-Misc/Media-103809.wav",
        "2026-12-08",
        "owner listening",
    ),
    (
        "ballroom/BallroomData/Tango/Media-104808.wav",
        "2026-12-08",
        "owner listening",
    ),
];

/// The drum tag to read from a tag recorded in an earlier run's row or dump: `no` for a track the
/// owner ruled drumless by listening (`OWNER_NO_DRUMS`), the recorded tag for every other. Every
/// reader of a recorded tag goes through it, so that no report counts those six tracks as drum
/// tracks (the loader applies the ruling when a run makes the tag itself).
pub fn recorded_drums<'a>(audio: &str, recorded: &'a str) -> &'a str {
    if owner_drums(audio).is_some() {
        "no"
    } else {
        recorded
    }
}

/// The owner's ruling on a track's drums (`OWNER_NO_DRUMS`), by the end of its audio path.
pub fn owner_drums(audio: &str) -> Option<Drums> {
    OWNER_NO_DRUMS
        .iter()
        .any(|(end, _, _)| audio.ends_with(end))
        .then_some(Drums::No)
}

pub fn drum_tag(cell: &str, tags: &[String]) -> Drums {
    // A tag in the manifest wins over the table.
    if tags.iter().any(|t| t == "no-drums") {
        return Drums::No;
    }
    if tags.iter().any(|t| t == "drums") {
        return Drums::Yes;
    }
    DRUM_TAGS
        .iter()
        .find(|(prefix, _)| cell.starts_with(prefix))
        .map_or(Drums::Unknown, |&(_, d)| d)
}

/// Where a track's truth is, read when the track is scored.
#[derive(Clone, Debug)]
pub enum Truth {
    None,
    /// A Beat This! `.beats` file: `time beat-number` per line; number 1 is a downbeat.
    BeatsFile(PathBuf),
    /// A prototype `*.truth.json`: `beats: [{t, pos}]` (pos 0 is a downbeat; none for rubato) and
    /// `sections: [{start, end, label}]`.
    CorpusJson(PathBuf),
    /// An SMD `csv`: `Start;Duration;Pitch;...`.
    OnsetsCsv(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Track {
    pub dataset: String,
    /// The gating cell.
    pub cell: String,
    /// An information-only sub-cell (the ASAP composer), reported but never gating.
    pub sub: Option<String>,
    pub audio: PathBuf,
    pub truth: Truth,
    pub drums: Drums,
    /// `dev`, `test` or `excluded`.
    pub split: &'static str,
    /// What must not be split between dev and test (see [`group_of`]).
    pub group: String,
}

pub fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn file_stem(p: &Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn parent_name(p: &Path) -> String {
    p.parent().map(file_name).unwrap_or_default()
}

/// The cell of a manifest entry, from its path, and its information-only sub-cell: the GTZAN genre
/// folder, the Ballroom style folder, `asap/piano-classical` (all ASAP pooled, so that the cell is
/// big enough to gate; the composer is the sub-cell) and `smd/piano-onsets`.
fn cell_of(dataset: &str, audio: &Path) -> (String, Option<String>) {
    match dataset {
        "gtzan" | "ballroom" => (format!("{dataset}/{}", parent_name(audio)), None),
        "asap" => {
            let name = file_name(audio);
            let composer = name.split('_').next().unwrap_or("unknown");
            (
                "asap/piano-classical".to_string(),
                Some(format!("asap/piano-classical/{composer}")),
            )
        }
        "smd" => ("smd/piano-onsets".to_string(), None),
        other => (format!("{other}/all"), None),
    }
}

/// The piece of an ASAP file name (`Composer_Piece_..._PerformerNNM`): the performer is the last
/// word (and, for `LEE_K04M`, an upper-case word before it), so that the performances of one piece
/// have one key.
fn asap_piece(stem: &str) -> String {
    let mut parts: Vec<&str> = stem.split('_').collect();
    parts.pop();
    if parts
        .last()
        .is_some_and(|p| p.len() >= 2 && p.chars().all(|c| c.is_ascii_uppercase()))
    {
        parts.pop();
    }
    parts.join("_")
}

/// What must stay on one side of the split, so that a sweep on dev is not scored on a copy of
/// what it was tuned on:
///
/// - ASAP: the piece (several pianists play it);
/// - Ballroom: the album, `Albums-<name>-NN` without its track number (the `Media-*` excerpts
///   have no album and are their own groups);
/// - the corpus built songs: the loop pack, the song name without its tempo (`built_Beat_Tape_82`
///   and `_84` share their loops);
/// - everything else: the file. (GTZAN is split by artist from the fault-filtered lists instead,
///   see [`assign_splits`].)
pub fn group_of(dataset: &str, cell: &str, audio: &Path) -> String {
    let stem = file_stem(audio);
    let digits_end = |s: &str| -> String {
        let t = s.trim_end_matches(|c: char| c.is_ascii_digit());
        t.strip_suffix(['-', '_']).unwrap_or(s).to_string()
    };
    let group = match (dataset, cell) {
        ("asap", _) => asap_piece(&stem),
        ("ballroom", _) if stem.starts_with("Albums-") => digits_end(&stem),
        (_, "corpus/built") => digits_end(stem.strip_prefix("built_").unwrap_or(&stem)),
        _ => stem,
    };
    format!("{dataset}:{group}")
}

pub fn load_manifest(path: &Path) -> Result<Vec<Track>> {
    let list: Value =
        serde_json::from_slice(&fs::read(path).with_context(|| path.display().to_string())?)?;
    let mut out = vec![];
    for e in list.as_array().context("the manifest is not a list")? {
        let text = |k: &str| e.get(k).and_then(Value::as_str);
        let dataset = text("dataset")
            .context("an entry has no dataset")?
            .to_string();
        let audio = PathBuf::from(text("audio").context("an entry has no audio")?);
        let tags: Vec<String> = e
            .get("tags")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|t| t.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let truth = match (text("beats"), text("onsets_csv")) {
            (Some(b), _) => Truth::BeatsFile(b.into()),
            (None, Some(c)) => Truth::OnsetsCsv(c.into()),
            _ => Truth::None,
        };
        let (cell, sub) = cell_of(&dataset, &audio);
        let drums = owner_drums(&audio.to_string_lossy()).unwrap_or_else(|| drum_tag(&cell, &tags));
        let group = group_of(&dataset, &cell, &audio);
        out.push(Track {
            dataset,
            cell,
            sub,
            audio,
            truth,
            drums,
            split: "test",
            group,
        });
    }
    Ok(out)
}

/// The prototype corpus: `songs/built_*.wav` (cell `corpus/built`), `songs/rubato_*.wav`
/// (`corpus/rubato`, truth with sections and no beats) and `real/*` (`corpus/real`, no truth).
pub fn load_corpus(dir: &Path) -> Result<Vec<Track>> {
    let mut out = vec![];
    let list = |sub: &str, ext: &str| -> Result<Vec<PathBuf>> {
        let mut v: Vec<PathBuf> = fs::read_dir(dir.join(sub))
            .with_context(|| dir.join(sub).display().to_string())?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| ext.is_empty() || p.extension().is_some_and(|x| x == ext))
            .collect();
        v.sort();
        Ok(v)
    };
    for audio in list("songs", "wav")? {
        let cell = if file_name(&audio).starts_with("rubato_") {
            "corpus/rubato"
        } else {
            "corpus/built"
        };
        let truth = Truth::CorpusJson(audio.with_extension("truth.json"));
        out.push(Track {
            dataset: "corpus".into(),
            cell: cell.into(),
            sub: None,
            drums: drum_tag(cell, &[]),
            group: group_of("corpus", cell, &audio),
            audio,
            truth,
            split: "test",
        });
    }
    for audio in list("real", "")? {
        out.push(Track {
            dataset: "corpus".into(),
            cell: "corpus/real".into(),
            sub: None,
            drums: Drums::Unknown,
            group: group_of("corpus", "corpus/real", &audio),
            audio,
            truth: Truth::None,
            split: "test",
        });
    }
    Ok(out)
}

/// The fault-filtered partition of GTZAN of Kereliuk, Sturm and Larsen 2015 ("Deep learning and
/// music adversaries", IEEE Trans. Multimedia 17(11)), as the lists `train_filtered.txt`,
/// `valid_filtered.txt` and `test_filtered.txt` (lines such as `blues/blues.00029.wav`) of
/// <https://github.com/coreyker/dnn-mgr/tree/master/gtzan>. It leaves out the 70 excerpts with
/// faults (Sturm 2013: duplicates, mislabelings, distortion), and its three parts are made so that
/// no artist is in two of them (that is the filter's purpose; the lists carry no artist names, so
/// that is taken from the paper, not checked here).
pub struct GtzanFilter {
    part: HashMap<String, &'static str>,
}

impl GtzanFilter {
    pub fn load(dir: &Path) -> Result<GtzanFilter> {
        let mut part = HashMap::new();
        for (file, side) in [
            ("train_filtered.txt", "dev"),
            ("valid_filtered.txt", "test"),
            ("test_filtered.txt", "test"),
        ] {
            let p = dir.join(file);
            for l in fs::read_to_string(&p)
                .with_context(|| p.display().to_string())?
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
            {
                part.insert(l.to_string(), side);
            }
        }
        Ok(GtzanFilter { part })
    }

    fn side(&self, audio: &Path) -> &'static str {
        let key = format!("{}/{}", parent_name(audio), file_name(audio));
        self.part.get(&key).copied().unwrap_or("excluded")
    }
}

/// The split rule, over all tracks before any filter:
///
/// - **GTZAN**, with the fault-filtered lists: `train_filtered` is dev (443), `valid_filtered` and
///   `test_filtered` are test (197 + 290); the 69 excerpts of the manifest that the lists leave out
///   are `excluded` (neither dev nor test, in the `all` subset only). Without the lists: each file
///   is its own group (the artists leak; the split file says which was used).
/// - **Everything else**, per cell: a cell of fewer than 4 tracks goes wholly to test. Otherwise
///   the groups (see [`group_of`]) are visited in the order of the FNV-1a 64 hash of their key
///   (then the key) and each goes to the side that leaves the cells it touches more even (ties by
///   the parity of the hash), so that a group is never split and the halves of each cell are as
///   equal as the groups allow. A group that touches a cell of fewer than 4 tracks goes to test.
pub fn assign_splits(tracks: &mut [Track], gtzan: Option<&GtzanFilter>) {
    let mut rest: Vec<usize> = vec![];
    for (i, t) in tracks.iter_mut().enumerate() {
        match (t.dataset.as_str(), gtzan) {
            ("gtzan", Some(f)) => t.split = f.side(&t.audio),
            _ => rest.push(i),
        }
    }
    let mut cell_size: BTreeMap<String, usize> = BTreeMap::new();
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for &i in &rest {
        *cell_size.entry(tracks[i].cell.clone()).or_default() += 1;
        groups.entry(tracks[i].group.clone()).or_default().push(i);
    }
    let mut order: Vec<(u64, String)> = groups
        .keys()
        .map(|k| (metrics::fnv1a(k.as_bytes()), k.clone()))
        .collect();
    order.sort();
    let mut balance: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for (hash, key) in order {
        let idx = &groups[&key];
        let mut touched: BTreeMap<&str, i64> = BTreeMap::new();
        for &i in idx {
            *touched.entry(tracks[i].cell.as_str()).or_default() += 1;
        }
        let side = if touched.keys().any(|c| cell_size[*c] < 4) {
            "test"
        } else {
            let cost = |to_dev: bool| -> i64 {
                touched
                    .iter()
                    .map(|(c, &n)| {
                        let (d, t) = balance.get(*c).copied().unwrap_or((0, 0));
                        if to_dev {
                            (d + n - t).abs()
                        } else {
                            (d - t - n).abs()
                        }
                    })
                    .sum()
            };
            match cost(true).cmp(&cost(false)) {
                std::cmp::Ordering::Less => "dev",
                std::cmp::Ordering::Greater => "test",
                std::cmp::Ordering::Equal => {
                    if hash % 2 == 0 {
                        "dev"
                    } else {
                        "test"
                    }
                }
            }
        };
        for (c, n) in touched {
            let e = balance.entry(c.to_string()).or_default();
            if side == "dev" {
                e.0 += n;
            } else {
                e.1 += n;
            }
        }
        for &i in idx {
            tracks[i].split = side;
        }
    }
}

pub fn write_split(path: &Path, tracks: &[Track], gtzan_lists: bool) -> Result<()> {
    let mut counts: BTreeMap<&str, [u32; 3]> = BTreeMap::new();
    let (mut assignments, mut groups) = (BTreeMap::new(), BTreeMap::new());
    for t in tracks {
        let c = counts.entry(&t.cell).or_default();
        c[match t.split {
            "dev" => 0,
            "test" => 1,
            _ => 2,
        }] += 1;
        assignments.insert(t.audio.display().to_string(), t.split);
        groups.insert(t.audio.display().to_string(), t.group.clone());
    }
    let counts: BTreeMap<&str, Value> = counts
        .into_iter()
        .map(|(k, [d, t, x])| (k, json!({"dev": d, "test": t, "excluded": x})))
        .collect();
    let doc = json!({
        "rule": "see assign_splits in chart-analyzer/examples/support/data.rs (regenerate with \
                 eval --make-split FILE): groups (ASAP piece, Ballroom album, corpus loop pack) \
                 are never split; per cell, under 4 tracks all test, else groups are balanced \
                 between dev and test; GTZAN follows the fault-filtered artist partition",
        "gtzan": if gtzan_lists {
            "Kereliuk, Sturm and Larsen 2015 fault-filtered lists (coreyker/dnn-mgr gtzan/*_filtered.txt): train=dev, valid+test=test, others excluded"
        } else {
            "lists not found: each file is its own group (artists may leak)"
        },
        "counts": counts,
        "assignments": assignments,
        "groups": groups,
    });
    fs::write(path, serde_json::to_vec_pretty(&doc)?)?;
    Ok(())
}

pub struct BeatTruth {
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
    /// Section starts (corpus truth only).
    pub sections: Vec<f64>,
}

pub fn read_beats_file(path: &Path) -> Result<BeatTruth> {
    let (mut beats, mut downbeats) = (vec![], vec![]);
    for line in fs::read_to_string(path)?.lines() {
        let mut it = line.split_whitespace();
        let Some(t) = it.next() else { continue };
        let t: f64 = t
            .parse()
            .with_context(|| format!("{}: {line}", path.display()))?;
        beats.push(t);
        if it.next().and_then(|n| n.parse::<f64>().ok()) == Some(1.0) {
            downbeats.push(t);
        }
    }
    Ok(BeatTruth {
        beats,
        downbeats,
        sections: vec![],
    })
}

pub fn read_corpus_truth(path: &Path) -> Result<BeatTruth> {
    let v: Value = serde_json::from_slice(&fs::read(path)?)?;
    let (mut beats, mut downbeats) = (vec![], vec![]);
    for b in v
        .get("beats")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let t = b
            .get("t")
            .and_then(Value::as_f64)
            .context("a beat has no t")?;
        beats.push(t);
        if b.get("pos").and_then(Value::as_i64) == Some(0) {
            downbeats.push(t);
        }
    }
    let sections = v
        .get("sections")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| s.get("start").and_then(Value::as_f64))
        .collect();
    Ok(BeatTruth {
        beats,
        downbeats,
        sections,
    })
}

/// The note onsets of an SMD csv (the `Start` column), with those closer than 30 ms merged
/// (single linkage, at their mean): a chord is one onset.
pub fn read_onsets_csv(path: &Path) -> Result<Vec<f64>> {
    let starts: Vec<f64> = fs::read_to_string(path)?
        .lines()
        .skip(1)
        .filter_map(|l| l.split(';').next()?.trim().parse().ok())
        .collect();
    Ok(metrics::merge_close(&starts, 0.03))
}

/// A file or directory of the evaluation data: `rel` under the directory `RUNE_EVAL_DATA` names.
/// There is no default place for the data, so a run without the variable stops here.
pub fn eval_data(rel: &str) -> PathBuf {
    let Some(root) = std::env::var_os("RUNE_EVAL_DATA") else {
        eprintln!("set RUNE_EVAL_DATA to the directory of the evaluation data (or give the path)");
        std::process::exit(2);
    };
    PathBuf::from(root).join(rel)
}

/// `given` when a path was given on the command line (it is not empty), else `rel` of the
/// evaluation data ([`eval_data`]).
#[allow(dead_code)] // read by `diag_pulse` only
pub fn manifest_or(given: &Path, rel: &str) -> PathBuf {
    if given.as_os_str().is_empty() {
        eval_data(rel)
    } else {
        given.to_path_buf()
    }
}

/// `rel` under the directory `RUNE_SCRATCH` names for the output of a run; without the variable,
/// `rel` itself (a place under the working directory).
#[allow(dead_code)] // read by `eval` only
pub fn scratch_dir(rel: &str) -> PathBuf {
    match std::env::var_os("RUNE_SCRATCH") {
        Some(root) => PathBuf::from(root).join(rel),
        None => PathBuf::from(rel),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asap_pieces_ignore_the_performer() {
        assert_eq!(
            asap_piece("Chopin_Ballades_4_Kociuban07M"),
            asap_piece("Chopin_Ballades_4_Levitsky18M")
        );
        assert_eq!(
            asap_piece("Schubert_Impromptu_op.90_D.899_3_Kociuban10M"),
            asap_piece("Schubert_Impromptu_op.90_D.899_3_LEE_K04M")
        );
        assert_ne!(
            asap_piece("Bach_Fugue_bwv_857_Lisiecki04M"),
            asap_piece("Bach_Fugue_bwv_860_TuanS01M")
        );
    }

    #[test]
    fn groups_follow_the_rules_in_the_doc() {
        let g = |d: &str, c: &str, p: &str| group_of(d, c, Path::new(p));
        assert_eq!(
            g(
                "ballroom",
                "ballroom/Samba",
                "x/Albums-AnaBelen_Veneo-02.wav"
            ),
            g(
                "ballroom",
                "ballroom/Rumba-International",
                "y/Albums-AnaBelen_Veneo-03.wav"
            )
        );
        assert_ne!(
            g("ballroom", "ballroom/Samba", "x/Media-100601.wav"),
            g("ballroom", "ballroom/Samba", "x/Media-100602.wav")
        );
        assert_eq!(
            g("corpus", "corpus/built", "s/built_Beat_Tape_82.wav"),
            g("corpus", "corpus/built", "s/built_Beat_Tape_84.wav")
        );
        assert_ne!(
            g("corpus", "corpus/built", "s/built_Beat_Tape_82.wav"),
            g("corpus", "corpus/built", "s/built_8-Bit_Legends_82.wav")
        );
    }

    fn track(dataset: &str, cell: &str, group: &str, name: &str) -> Track {
        Track {
            dataset: dataset.into(),
            cell: cell.into(),
            sub: None,
            audio: PathBuf::from(format!(
                "/data/{}/{name}.wav",
                cell.rsplit('/').next().unwrap_or(cell)
            )),
            truth: Truth::None,
            drums: Drums::Unknown,
            split: "test",
            group: format!("{dataset}:{group}"),
        }
    }

    #[test]
    fn splits_keep_groups_whole_and_cells_even() {
        // 12 tracks in 6 groups of 2 in one cell; 3 in another cell, which is too small to gate.
        let mut tracks: Vec<Track> = (0..12)
            .map(|k| track("x", "x/big", &format!("g{}", k / 2), &format!("t{k}")))
            .collect();
        tracks.extend((0..3).map(|k| track("x", "x/small", &format!("s{k}"), &format!("s{k}"))));
        assign_splits(&mut tracks, None);
        for pair in tracks[..12].chunks(2) {
            assert_eq!(pair[0].split, pair[1].split, "a group was split");
        }
        let dev = tracks[..12].iter().filter(|t| t.split == "dev").count();
        assert_eq!(dev, 6);
        assert!(tracks[12..].iter().all(|t| t.split == "test"));
        // The same split in another order.
        let mut again: Vec<Track> = tracks.iter().rev().cloned().collect();
        again.iter_mut().for_each(|t| t.split = "test");
        assign_splits(&mut again, None);
        for t in &again {
            let before = tracks.iter().find(|u| u.audio == t.audio).map(|u| u.split);
            assert_eq!(Some(t.split), before);
        }
    }

    #[test]
    fn drum_tags_follow_the_table() {
        let tag = |c: &str| drum_tag(c, &[]);
        assert_eq!(tag("ballroom/Waltz"), Drums::Unknown);
        assert_eq!(tag("ballroom/VienneseWaltz"), Drums::Unknown);
        assert_eq!(tag("ballroom/Samba"), Drums::Yes);
        assert_eq!(tag("gtzan/blues"), Drums::Unknown);
        assert_eq!(tag("gtzan/country"), Drums::Unknown);
        assert_eq!(tag("gtzan/classical"), Drums::No);
        assert_eq!(tag("gtzan/rock"), Drums::Yes);
        assert_eq!(tag("asap/piano-classical"), Drums::No);
    }

    #[test]
    fn a_recorded_tag_reads_as_the_owner_ruled_and_every_reader_of_one_goes_through_it() {
        let owner = "<root>/gtzan/genres/pop/pop.00007.wav";
        let other = "<root>/gtzan/genres/pop/pop.00008.wav";
        assert_eq!(recorded_drums(owner, "yes"), "no");
        assert_eq!(recorded_drums(owner, "unknown"), "no");
        assert_eq!(recorded_drums(other, "yes"), "yes");
        assert_eq!(recorded_drums("piano_then_drums", "yes"), "yes");
        // The readers of a tag that an earlier run recorded: `eval` and `compare` (`drums_of`),
        // `diag_report`, `diag_sim`, `diag_pulse_report` and the measure report of `diag_measure`.
        // Each read of the `drums` key of a row goes through `recorded_drums`.
        for (file, src) in [
            ("eval.rs", include_str!("../eval.rs")),
            ("diag_report.rs", include_str!("../diag_report.rs")),
            ("diag_sim.rs", include_str!("../diag_sim.rs")),
            (
                "support/measure_report.rs",
                include_str!("measure_report.rs"),
            ),
        ] {
            let mut reads = 0;
            for (i, _) in src.match_indices("\"drums\")") {
                let before = &src[i.saturating_sub(120)..i];
                // A `row.insert("drums".into(), ...)` writes the tag, it does not read one.
                if before.contains("recorded_drums(") {
                    reads += 1;
                } else {
                    assert!(
                        !(before.contains("str_of(") || before.contains("str_field(")),
                        "{file} reads a recorded drum tag without `recorded_drums`"
                    );
                }
            }
            assert!(
                reads >= 1,
                "{file} does not read the tag through recorded_drums"
            );
        }
        assert!(
            include_str!("../diag_pulse_report.rs").contains("data::recorded_drums(&d.audio"),
            "diag_pulse_report reads the dumps' tag without `recorded_drums`"
        );
    }

    #[test]
    fn the_owners_ruling_makes_six_tracks_drum_no_and_leaves_the_rest() {
        let root = "<root>/";
        for end in [
            "ballroom/BallroomData/Rumba-Misc/Media-103615.wav",
            "gtzan/genres/disco/disco.00047.wav",
            "gtzan/genres/pop/pop.00007.wav",
            "gtzan/genres/pop/pop.00011.wav",
            "ballroom/BallroomData/Rumba-Misc/Media-103809.wav",
            "ballroom/BallroomData/Tango/Media-104808.wav",
        ] {
            assert_eq!(
                owner_drums(&format!("{root}{end}")),
                Some(Drums::No),
                "{end}"
            );
        }
        // Another track of the same cell, and a name that only ends alike, are not touched.
        assert_eq!(
            owner_drums(&format!("{root}gtzan/genres/pop/pop.00008.wav")),
            None
        );
        assert_eq!(
            owner_drums(&format!("{root}gtzan/genres/pop/xpop.00007.wav.bak")),
            None
        );
        assert!(
            OWNER_NO_DRUMS
                .iter()
                .all(|(_, date, source)| *date == "2026-12-08" && *source == "owner listening")
        );
    }

    #[test]
    fn asap_is_one_cell_with_the_composer_as_sub_cell() {
        let (cell, sub) = cell_of("asap", Path::new("/a/Chopin_Ballades_4_Kociuban07M.wav"));
        assert_eq!(cell, "asap/piano-classical");
        assert_eq!(sub.as_deref(), Some("asap/piano-classical/Chopin"));
    }

    #[test]
    fn gtzan_follows_the_lists() {
        let f = GtzanFilter {
            part: HashMap::from([
                ("blues/blues.00001.wav".to_string(), "dev"),
                ("blues/blues.00002.wav".to_string(), "test"),
            ]),
        };
        let mut tracks = vec![
            track("gtzan", "gtzan/blues", "a", "blues.00001"),
            track("gtzan", "gtzan/blues", "b", "blues.00002"),
            track("gtzan", "gtzan/blues", "c", "blues.00003"),
        ];
        assign_splits(&mut tracks, Some(&f));
        let sides: Vec<&str> = tracks.iter().map(|t| t.split).collect();
        assert_eq!(sides, ["dev", "test", "excluded"]);
    }

    #[test]
    fn rubato_truth_has_sections_and_no_beats() {
        let path = std::env::temp_dir().join("eval_data_rubato.truth.json");
        fs::write(
            &path,
            r#"{"beats": [], "sections": [{"start": 0.0, "end": 9.0, "label": "a"}, {"start": 9.0, "end": 20.0, "label": "b"}]}"#,
        )
        .unwrap();
        let t = read_corpus_truth(&path).unwrap();
        assert!(t.beats.is_empty());
        assert_eq!(t.sections, [0.0, 9.0]);
    }
}
