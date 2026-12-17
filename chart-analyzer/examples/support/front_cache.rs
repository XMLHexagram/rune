//! The `Front` cache of `eval --front-cache DIR`: decode and the front end run once per track, the
//! `Front` is kept on disk, and every later run of `back()` with other `Params` reads it back.
//!
//! The cache is exact: a `Front` is written and read as the bytes of its `f64`s, so a chart made from
//! a cached `Front` is the chart of the normal path to the byte (`analysis_seconds` aside).
//!
//! What can go wrong, and what stops it:
//!
//! - **A sweep of a front-end field.** `front.rs` reads some fields of `Params` (see
//!   [`FRONT_FIELDS`]); a `Front` made with one value cannot serve another. A sweep, a grid or a
//!   run through the cache that moves one of them is refused with an error naming the field
//!   ([`refuse_front_fields`]). `tests::the_front_fields_are_the_ones_front_rs_reads` reads `front.rs`
//!   and fails if it reads a field that is not on the list (or the list names one it does not read).
//! - **A stale cache.** The cache folder holds a key: the hash of the sources that make a `Front`
//!   (`front.rs`, `loudness.rs`, `ndimage.rs`, `np.rs`, `decode.rs`) and of the values of the
//!   front-end fields. A run with another key is an error, never a silent rebuild: use a new folder.
//!
//! The list in `FRONT_FIELDS` is what the owner's rule R2-5 of the stage P design calls the
//! front-end fields never on a cached `Front`.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chart_analyzer::Params;
use chart_analyzer::front::Front;

use super::metrics::fnv1a;

/// The fields of `Params` that `front.rs` reads (through `Hpss::new`, `ChromaTimbreStage::new` and
/// `energy_bins`), one by one. A `Front` made with one value of any of them is valid for that value
/// only.
pub const FRONT_FIELDS: &[&str] = &[
    "median_size",
    "median_bins",
    "compression",
    "flux_max_size",
    "raw_low",
    "raw_mid",
    "raw_high",
    "raw_harmonic",
    "band_low",
    "band_mid",
    "band_high",
    "energy_low_end",
    "energy_mid_end",
    "energy_high_start",
    "chroma_range",
    "chroma_compression",
    "timbre_range",
    "timbre_floor",
    "loud_floor",
    "pitch_silence_db",
    "pitch_inband_min_share",
];

/// An error naming the first front-end field among `names`, if any: a sweep through the cache cannot
/// move it.
pub fn refuse_front_fields<'a>(names: impl IntoIterator<Item = &'a str>) -> Result<()> {
    for n in names {
        if FRONT_FIELDS.contains(&n) {
            bail!(
                "`{n}` is read by the front end (front.rs), so a cached Front cannot serve a sweep of it: \
                 run it without --front-cache (a full run per value)"
            );
        }
    }
    Ok(())
}

/// The values of the front-end fields of `p`, as text (the part of the cache key that comes from
/// `Params`).
pub fn front_values(p: &Params) -> String {
    format!(
        "median_size={:?} median_bins={:?} compression={:?} flux_max_size={:?} raw_low={:?} raw_mid={:?} raw_high={:?} \
         raw_harmonic={:?} band_low={:?} band_mid={:?} band_high={:?} energy_low_end={:?} \
         energy_mid_end={:?} energy_high_start={:?} chroma_range={:?} chroma_compression={:?} \
         timbre_range={:?} timbre_floor={:?} loud_floor={:?} pitch_silence_db={:?} \
         pitch_inband_min_share={:?}",
        p.median_size,
        p.median_bins,
        p.compression,
        p.flux_max_size,
        p.raw_low,
        p.raw_mid,
        p.raw_high,
        p.raw_harmonic,
        p.band_low,
        p.band_mid,
        p.band_high,
        p.energy_low_end,
        p.energy_mid_end,
        p.energy_high_start,
        p.chroma_range,
        p.chroma_compression,
        p.timbre_range,
        p.timbre_floor,
        p.loud_floor,
        p.pitch_silence_db,
        p.pitch_inband_min_share,
    )
}

/// The key of a cache made with `p`: the sources that make a `Front` and the front-end values.
pub fn cache_key(p: &Params) -> u64 {
    let mut text = String::new();
    for src in [
        include_str!("../../src/front.rs"),
        include_str!("../../src/loudness.rs"),
        include_str!("../../src/ndimage.rs"),
        include_str!("../../src/np.rs"),
        include_str!("../../src/decode.rs"),
        include_str!("../../src/simd.rs"),
    ] {
        text.push_str(src);
        text.push('\u{0}');
    }
    // Which lane-parallel kernels run: a Front made with other kernels is never reused.
    text.push_str(&chart_analyzer::simd_config());
    text.push('\u{0}');
    text.push_str(&front_values(p));
    fnv1a(text.as_bytes())
}

const MAGIC: &[u8; 8] = b"RFRONT03";

fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_f64s(out: &mut Vec<u8>, v: &[f64]) {
    put_u64(out, v.len() as u64);
    for x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
}

fn put_rows<const K: usize>(out: &mut Vec<u8>, v: &[[f64; K]]) {
    put_u64(out, v.len() as u64);
    for row in v {
        for x in row {
            out.extend_from_slice(&x.to_le_bytes());
        }
    }
}

fn put_u8s(out: &mut Vec<u8>, v: &[u8]) {
    put_u64(out, v.len() as u64);
    out.extend_from_slice(v);
}

fn put_rows_f32<const K: usize>(out: &mut Vec<u8>, v: &[[f32; K]]) {
    put_u64(out, v.len() as u64);
    for row in v {
        for x in row {
            out.extend_from_slice(&x.to_le_bytes());
        }
    }
}

/// The little-endian `f64`s in `raw` (its length a multiple of 8).
fn f64s_of(raw: &[u8]) -> Vec<f64> {
    raw.as_chunks::<8>()
        .0
        .iter()
        .map(|c| f64::from_le_bytes(*c))
        .collect()
}

/// A reader over the bytes of a cache file.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.bytes.len());
        let end = end.context("the cache file is cut short")?;
        let s = &self.bytes[self.at..end];
        self.at = end;
        Ok(s)
    }

    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into()?))
    }

    fn f64s(&mut self) -> Result<Vec<f64>> {
        let n = usize::try_from(self.u64()?)?;
        let raw = self.take(n.checked_mul(8).context("a length is too big")?)?;
        Ok(f64s_of(raw))
    }

    fn u8s(&mut self) -> Result<Vec<u8>> {
        let n = usize::try_from(self.u64()?)?;
        Ok(self.take(n)?.to_vec())
    }

    fn rows_f32<const K: usize>(&mut self) -> Result<Vec<[f32; K]>> {
        let n = usize::try_from(self.u64()?)?;
        let raw = self.take(n.checked_mul(4 * K).context("a length is too big")?)?;
        let values: Vec<f32> = raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect();
        Ok(values.as_chunks::<K>().0.to_vec())
    }

    fn rows<const K: usize>(&mut self) -> Result<Vec<[f64; K]>> {
        let n = usize::try_from(self.u64()?)?;
        let raw = self.take(n.checked_mul(8 * K).context("a length is too big")?)?;
        Ok(f64s_of(raw).as_chunks::<K>().0.to_vec())
    }
}

/// `front` as bytes, under `key`. Every field of `Front` is named here: a field added to `Front` is
/// a compile error until it is written and read.
pub fn encode(front: &Front, key: u64) -> Vec<u8> {
    let Front {
        samples,
        raw_low,
        raw_mid,
        raw_high,
        raw_harmonic,
        band_low,
        band_mid,
        band_high,
        flux,
        chroma,
        timbre,
        loud,
        cent,
        k_power,
        energy_p,
        energy_h,
        share_low,
        share_mid,
        share_high,
        h_low,
        h_mid,
        h_high,
        dominant_pitch,
        dominant_octave,
        band6,
        band12,
    } = front;
    let mut out = Vec::with_capacity(16 + 8 * (raw_low.len() * 16 + chroma.len() * 28));
    out.extend_from_slice(MAGIC);
    put_u64(&mut out, key);
    put_u64(&mut out, *samples as u64);
    for v in [
        raw_low,
        raw_mid,
        raw_high,
        raw_harmonic,
        band_low,
        band_mid,
        band_high,
        flux,
    ] {
        put_f64s(&mut out, v);
    }
    put_rows(&mut out, chroma);
    put_rows(&mut out, timbre);
    for v in [
        loud, cent, k_power, energy_p, energy_h, share_low, share_mid, share_high, h_low, h_mid,
        h_high,
    ] {
        put_f64s(&mut out, v);
    }
    put_u8s(&mut out, dominant_pitch);
    put_u8s(&mut out, dominant_octave);
    put_rows_f32(&mut out, band6);
    put_rows_f32(&mut out, band12);
    out
}

/// The `Front` in `bytes`, which must have been made under `key`.
pub fn decode(bytes: &[u8], key: u64) -> Result<Front> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(MAGIC.len())? != MAGIC {
        bail!("not a Front cache file");
    }
    if r.u64()? != key {
        bail!("the Front was made under another key (other sources or other front-end values)");
    }
    let samples = usize::try_from(r.u64()?)?;
    let raw_low = r.f64s()?;
    let raw_mid = r.f64s()?;
    let raw_high = r.f64s()?;
    let raw_harmonic = r.f64s()?;
    let band_low = r.f64s()?;
    let band_mid = r.f64s()?;
    let band_high = r.f64s()?;
    let flux = r.f64s()?;
    let chroma = r.rows()?;
    let timbre = r.rows()?;
    let loud = r.f64s()?;
    let cent = r.f64s()?;
    let k_power = r.f64s()?;
    let energy_p = r.f64s()?;
    let energy_h = r.f64s()?;
    let share_low = r.f64s()?;
    let share_mid = r.f64s()?;
    let share_high = r.f64s()?;
    let h_low = r.f64s()?;
    let h_mid = r.f64s()?;
    let h_high = r.f64s()?;
    let dominant_pitch = r.u8s()?;
    let dominant_octave = r.u8s()?;
    let band6 = r.rows_f32()?;
    let band12 = r.rows_f32()?;
    if r.at != bytes.len() {
        bail!("the cache file has bytes after the Front");
    }
    let frames = loud.len();
    for (name, len) in [
        ("dominant_pitch", dominant_pitch.len()),
        ("dominant_octave", dominant_octave.len()),
        ("band6", band6.len()),
        ("band12", band12.len()),
    ] {
        if len != frames {
            bail!("the cache file has {len} rows of {name} for {frames} coarse frames");
        }
    }
    Ok(Front {
        samples,
        raw_low,
        raw_mid,
        raw_high,
        raw_harmonic,
        band_low,
        band_mid,
        band_high,
        flux,
        chroma,
        timbre,
        loud,
        cent,
        k_power,
        energy_p,
        energy_h,
        share_low,
        share_mid,
        share_high,
        h_low,
        h_mid,
        h_high,
        dominant_pitch,
        dominant_octave,
        band6,
        band12,
    })
}

/// A folder of cached `Front`s, one file per track (named by the hash of its audio path).
#[derive(Debug, Clone)]
pub struct FrontCache {
    dir: PathBuf,
    key: u64,
}

impl FrontCache {
    /// The cache in `dir` for runs with `params`: made when the folder is new, an error when it was
    /// made under another key.
    pub fn open(dir: &Path, params: &Params) -> Result<FrontCache> {
        fs::create_dir_all(dir)?;
        let key = cache_key(params);
        let key_file = dir.join("key.txt");
        let want = format!("{key:016x}\n{}\n", front_values(params));
        match fs::read_to_string(&key_file) {
            Ok(have) => {
                if have.lines().next() != want.lines().next() {
                    bail!(
                        "the Front cache {} was made under another key (the sources of the front end or the \
                         front-end values changed): use a new folder.\nit has: {}\nthis run: {}",
                        dir.display(),
                        have.lines().nth(1).unwrap_or("?"),
                        front_values(params)
                    );
                }
            }
            Err(_) => fs::write(&key_file, want)?,
        }
        Ok(FrontCache {
            dir: dir.to_path_buf(),
            key,
        })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.front"))
    }

    /// The cached `Front` named `name`, if the file exists.
    pub fn load(&self, name: &str) -> Result<Option<Front>> {
        let path = self.path(name);
        match fs::read(&path) {
            Ok(bytes) => Ok(Some(
                decode(&bytes, self.key).with_context(|| path.display().to_string())?,
            )),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| path.display().to_string()),
        }
    }

    /// Writes `front` as `name`, by a rename so that a reader never sees half a file.
    pub fn store(&self, name: &str, front: &Front) -> Result<()> {
        let path = self.path(name);
        let tmp = self
            .dir
            .join(format!("{name}.front.{}.tmp", std::process::id()));
        fs::write(&tmp, encode(front, self.key))?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chart_analyzer::front::front_with;
    use std::f32::consts::TAU;

    /// Two seconds of a plucked tone and a click train: enough to fill every vector of the `Front`.
    fn signal() -> Vec<f32> {
        (0..44100)
            .map(|i| {
                let t = i as f32 / 22050.0;
                let click = if i % 11025 < 200 { 0.5 } else { 0.0 };
                0.3 * (440.0 * TAU * t).sin() * (-3.0 * (t % 0.5)).exp() + click
            })
            .collect()
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("front-cache-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_front_survives_the_cache_to_the_bit() {
        let params = Params::default();
        let front = front_with(&signal(), &params);
        assert!(!front.raw_low.is_empty() && !front.chroma.is_empty());
        assert!(front.dominant_pitch.iter().any(|&p| p < 12) && !front.band12.is_empty());
        let key = cache_key(&params);
        let back = decode(&encode(&front, key), key).expect("decodes");
        // `encode` of the decoded one is the same bytes, so every field survived exactly.
        assert_eq!(encode(&back, key), encode(&front, key));
        assert_eq!(back.samples, front.samples);
        assert_eq!(back.k_power, front.k_power);
        assert_eq!(back.chroma, front.chroma);
        assert_eq!(back.timbre, front.timbre);
        // Another key, a cut file and a file with extra bytes are errors.
        assert!(decode(&encode(&front, key), key ^ 1).is_err());
        let bytes = encode(&front, key);
        // RFRONT03: Phase 1's `is_flat` changed the `dominant_pitch` of constant frames. The key
        // already hashes `front.rs`, which changed with it, so an old cache is refused twice over:
        // by its key and, belt and braces, by its magic.
        assert_eq!(&bytes[..8], b"RFRONT03");
        let mut old = bytes.clone();
        old[..8].copy_from_slice(b"RFRONT02");
        assert!(decode(&old, key).is_err());
        assert!(decode(&bytes[..bytes.len() - 3], key).is_err());
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(decode(&longer, key).is_err());
    }

    #[test]
    fn the_cache_refuses_another_key_and_keeps_what_it_stores() {
        let dir = scratch("keys");
        let params = Params::default();
        let cache = FrontCache::open(&dir, &params).expect("new folder");
        assert!(cache.load("a").expect("reads").is_none());
        let front = front_with(&signal(), &params);
        cache.store("a", &front).expect("stores");
        let again = FrontCache::open(&dir, &params).expect("same key");
        let got = again.load("a").expect("reads").expect("is there");
        assert_eq!(got.raw_mid, front.raw_mid);
        let mut other = Params::default();
        other.median_size += 2;
        let e = FrontCache::open(&dir, &other).expect_err("other front-end value");
        assert!(e.to_string().contains("another key"), "{e}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sweep_of_a_front_end_field_is_refused_by_name() {
        for f in FRONT_FIELDS {
            let e = refuse_front_fields([*f]).expect_err(f);
            assert!(e.to_string().contains(&format!("`{f}`")), "{e}");
        }
        assert!(refuse_front_fields(["prior_bpm", "pick_gaps", "clarity_from"]).is_ok());
        let e = refuse_front_fields(["prior_bpm", "chroma_range"]).expect_err("the second");
        assert!(e.to_string().contains("`chroma_range`"), "{e}");
    }

    /// The names after `params.` in `src`.
    fn reads_of(src: &str) -> std::collections::BTreeSet<String> {
        let mut out = std::collections::BTreeSet::new();
        let mut rest = src;
        while let Some(i) = rest.find("params.") {
            let after = &rest[i + "params.".len()..];
            let name: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            // A method call (`params.validate()`) is no field.
            if !name.is_empty() && !after[name.len()..].starts_with('(') {
                out.insert(name);
            }
            rest = after;
        }
        out
    }

    #[test]
    fn the_front_fields_are_the_ones_front_rs_reads() {
        let reads = reads_of(include_str!("../../src/front.rs"));
        let listed: std::collections::BTreeSet<String> =
            FRONT_FIELDS.iter().map(|s| (*s).to_string()).collect();
        let unlisted: Vec<_> = reads.difference(&listed).collect();
        assert!(
            unlisted.is_empty(),
            "front.rs reads fields that are not in FRONT_FIELDS (a cached Front would be wrong for a \
             sweep of them): {unlisted:?}"
        );
        let unread: Vec<_> = listed.difference(&reads).collect();
        assert!(
            unread.is_empty(),
            "FRONT_FIELDS lists fields that front.rs does not read: {unread:?}"
        );
        // What front.rs calls reads no `Params` at all (so that the list is the whole front end).
        for (file, src) in [
            ("loudness.rs", include_str!("../../src/loudness.rs")),
            ("ndimage.rs", include_str!("../../src/ndimage.rs")),
            ("np.rs", include_str!("../../src/np.rs")),
        ] {
            assert!(
                !src.contains("Params") && !src.contains("params."),
                "{file} reads Params: add its fields to FRONT_FIELDS"
            );
        }
        // Every name on the list is a field of `Params` (the cache key reads each of them).
        let defaults = format!("{:#?}", Params::default());
        for f in FRONT_FIELDS {
            assert!(
                defaults.contains(&format!("    {f}: ")),
                "{f} is no Params field"
            );
        }
        // `front_values` names each of them.
        let values = front_values(&Params::default());
        for f in FRONT_FIELDS {
            assert!(
                values.contains(&format!("{f}=")),
                "{f} is not in the cache key"
            );
        }
    }

    #[test]
    fn the_scan_finds_what_a_source_reads_and_the_params_are_always_called_params() {
        let reads =
            reads_of("let a = params.energy_low_end; params.validate(); self.params.new_field.0");
        assert!(reads.contains("energy_low_end") && reads.contains("new_field"));
        assert!(!reads.contains("validate"));
        // The scan looks for `params.`: a `Params` argument under another name would hide a read.
        let src = include_str!("../../src/front.rs");
        for (i, _) in src.match_indices(": &Params") {
            assert!(
                src[..i].ends_with("params"),
                "front.rs takes a Params under another name than `params`: {}",
                &src[i.saturating_sub(30)..i + 10]
            );
        }
    }

    #[test]
    fn the_values_in_the_key_follow_the_params() {
        let a = Params::default();
        let mut b = Params::default();
        b.raw_low.lag += 1;
        assert_ne!(cache_key(&a), cache_key(&b));
        // The four fields of Wave B (`P5-PARAMS.md#wave-b`) each move the key on their own.
        type Set = fn(&mut Params);
        let moves: [(&str, Set); 4] = [
            ("compression", |p| p.compression += 1.0),
            ("raw_mid.lag", |p| p.raw_mid.lag += 1),
            ("raw_harmonic.lag", |p| p.raw_harmonic.lag += 1),
            ("chroma_compression", |p| p.chroma_compression += 1.0),
        ];
        for (name, set) in moves {
            let mut d = Params::default();
            set(&mut d);
            assert_ne!(cache_key(&a), cache_key(&d), "{name} is in the key");
        }
        let mut c = Params::default();
        c.prior_bpm += 1.0;
        assert_eq!(
            cache_key(&a),
            cache_key(&c),
            "a back-end value is not in the key"
        );
    }
}
