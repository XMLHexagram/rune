//! The four literals of the tempo code that are not `Params` fields, made sweepable for Phase 5c
//! (design 5.2, G4, G5, G7 and G8). Each is read through [`lit`] with its own value as the default.
//!
//! In every normal build [`lit`] is `#[inline(always)]` and returns its default: the compiled code is
//! the literal's. With the cargo feature `sweep-literals` (only `eval --sweep` is built with it) a
//! process-wide override can be set by [`set`] before a run; it is read, never written, while an
//! analysis runs, so the sweep sets it between runs. The feature is off in the player.

use std::ops::Range;

/// The literal a call site reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lit {
    /// `tempo lag window`: beats of the slowest tempo that the autocorrelation keeps (4).
    Lag,
    /// `multiple search half-width`: the share of `m - 1` that a search around a multiple reaches (0.5).
    Half,
    /// `clarity peak half-width`: frames around the period, its half and its double (2).
    Peak,
    /// `beat tail`: periods at the end of the song in which the beat path may end (2).
    Tail,
}

/// The names `set` knows, in the order of [`Lit`].
pub const NAMES: [&str; 4] = [
    "tempo_lag_window",
    "multiple_search_half_width",
    "clarity_peak_half_width",
    "beat_tail",
];

#[cfg(not(feature = "sweep-literals"))]
#[inline(always)]
pub(crate) fn lit(_which: Lit, default: f64) -> f64 {
    default
}

#[cfg(feature = "sweep-literals")]
mod active {
    use super::Lit;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// The bits of an override, or [`UNSET`].
    static CELLS: [AtomicU64; 4] = [
        AtomicU64::new(UNSET),
        AtomicU64::new(UNSET),
        AtomicU64::new(UNSET),
        AtomicU64::new(UNSET),
    ];
    const UNSET: u64 = u64::MAX;

    pub fn get(which: Lit, default: f64) -> f64 {
        match CELLS[which as usize].load(Ordering::Relaxed) {
            UNSET => default,
            bits => f64::from_bits(bits),
        }
    }

    pub fn put(which: Lit, value: Option<f64>) {
        CELLS[which as usize].store(value.map_or(UNSET, f64::to_bits), Ordering::Relaxed);
    }
}

#[cfg(feature = "sweep-literals")]
#[inline]
pub(crate) fn lit(which: Lit, default: f64) -> f64 {
    active::get(which, default)
}

/// Sets (or, with `None`, clears) the override of the literal named `name` (one of [`NAMES`]).
#[cfg(feature = "sweep-literals")]
pub fn set(name: &str, value: Option<f64>) -> Result<(), String> {
    let which = match NAMES.iter().position(|n| *n == name) {
        Some(0) => Lit::Lag,
        Some(1) => Lit::Half,
        Some(2) => Lit::Peak,
        Some(3) => Lit::Tail,
        _ => return Err(format!("{name:?} is not one of {NAMES:?}")),
    };
    if let Some(v) = value
        && !(v.is_finite() && v >= 0.0)
    {
        return Err(format!("{name} = {v} is not a finite number of at least 0"));
    }
    active::put(which, value);
    Ok(())
}

/// `tempo lag window` (4 by default): beats of the slowest tempo the autocorrelation keeps.
#[inline(always)]
pub(crate) fn lag(default: f64) -> f64 {
    lit(Lit::Lag, default)
}

/// `multiple search half-width` (0.5 by default): the share of `m - 1` a search around a multiple reaches.
#[inline(always)]
pub(crate) fn half(default: f64) -> f64 {
    lit(Lit::Half, default)
}

/// `beat tail` (2 by default): periods at the end of the song in which the beat path may end.
#[inline(always)]
pub(crate) fn tail(default: f64) -> f64 {
    lit(Lit::Tail, default)
}

/// The largest multiple of the lag that is searched, but at least [`lag`] of `floor` (`acf_lags`).
#[inline]
pub(crate) fn floor_of(multiples: &[(f64, f64)], floor: f64) -> f64 {
    multiples.iter().map(|&(m, _)| m).fold(lag(floor), f64::max)
}

/// The slice of an autocorrelation row `len` long that holds the lag `l` and `half` frames each
/// side of it (`clarity peak half-width`): `l - half ..= l + half`, cut to the row.
#[inline]
pub(crate) fn peak(l: usize, len: usize, half: usize) -> Range<usize> {
    let half = lit(Lit::Peak, half as f64) as usize;
    l.saturating_sub(half).min(len)..(l + half + 1).min(len)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without the feature (the normal build) every literal is its default, and `peak` is the
    /// range `tempo.rs` always read: `l - 2 .. l + 3`.
    #[cfg(not(feature = "sweep-literals"))]
    #[test]
    fn a_normal_build_reads_the_literals() {
        for which in [Lit::Lag, Lit::Half, Lit::Peak, Lit::Tail] {
            assert_eq!(lit(which, 3.25), 3.25);
        }
        for (l, len) in [
            (0, 10),
            (1, 10),
            (2, 10),
            (5, 10),
            (8, 10),
            (9, 10),
            (12, 10),
        ] {
            assert_eq!(
                peak(l, len, 2),
                l.saturating_sub(2).min(len)..(l + 3).min(len),
                "l {l} len {len}"
            );
        }
    }

    /// With the feature, `set` changes what `lit` and `peak` read, refuses a bad name or value, and
    /// `None` restores the default. (One test: the override is process-wide.)
    #[cfg(feature = "sweep-literals")]
    #[test]
    fn an_override_changes_the_reading_until_it_is_cleared() {
        assert_eq!(lit(Lit::Lag, 4.0), 4.0);
        set("tempo_lag_window", Some(6.0)).unwrap();
        assert_eq!(lit(Lit::Lag, 4.0), 6.0);
        assert_eq!(lit(Lit::Tail, 2.0), 2.0, "the others stay");
        set("clarity_peak_half_width", Some(4.0)).unwrap();
        assert_eq!(peak(10, 100, 2), 6..15);
        assert!(set("nope", Some(1.0)).is_err());
        assert!(set("beat_tail", Some(f64::NAN)).is_err());
        assert!(set("beat_tail", Some(-1.0)).is_err());
        for name in NAMES {
            set(name, None).unwrap();
        }
        assert_eq!(lit(Lit::Lag, 4.0), 4.0);
        assert_eq!(peak(10, 100, 2), 8..13);
    }
}
