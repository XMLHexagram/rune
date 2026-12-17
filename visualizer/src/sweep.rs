//! The note and level constants of the visualizer made sweepable for Phase 5d (design 5.3 and 5.4,
//! V3 and L4) and Wave C C2d, and the live onset constants of Wave C C2e. Each is read through
//! [`knob`] (or [`knob32`]) with its own value as the default.
//!
//! In every normal build the two functions are `#[inline(always)]` and return the default: the
//! compiled code is the constant's. With the cargo feature `sweep-literals` (only `note_eval` is
//! built with it) a process-wide override can be set by [`set`] before a run; it is read, never
//! written, while a replay runs, so the sweep sets it between runs. The feature is off in the
//! player.

/// The constant a call site reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    /// `CHART_NOTE_MIN` (`scene/signals.rs`): the weakest onset of the chart's harmonic stream that is a note.
    ChartNoteMin,
    /// `NOTE_GAP` (`scene/signals.rs`): the least time between two notes, chart or live.
    NoteGap,
    /// `NOTE_RISE` (`scene/signals.rs`): the rise of `mids` above its slow average that is a live note.
    NoteRise,
    /// `NOTE_SLOW` (`scene/signals.rs`): the time constant of that slow average.
    NoteSlow,
    /// `LEVEL_ATTACK` (`scene/audio.rs`): the attack time constant of a band's level.
    LevelAttack,
    /// `LEVEL_RELEASE` (`scene/audio.rs`): its release time constant.
    LevelRelease,
    /// `LEVEL_AVERAGE` (`scene/audio.rs`): the time constant of the level's own average.
    LevelAverage,
    /// `LIVE_HIT_MIN` (`scene/signals.rs`): the live onset a hit must rise above (Wave C C2e).
    LiveHitMin,
    /// `FLUX_AVERAGE_SECONDS` (`rhythm.rs`): the time constant of a band's average flux.
    FluxAverage,
    /// `ONSET_DECAY_SECONDS` (`rhythm.rs`): the decay of the band onsets handed out.
    OnsetDecay,
    /// `PEAK_DECAY_SECONDS` (`rhythm.rs`): the decay of their peak.
    PeakDecay,
    /// `MIN_PEAK` (`rhythm.rs`): the least peak, in units of the band's average flux.
    MinPeak,
    /// The edge of `rhythm.rs::BANDS` between the kick band and the snare band (160 Hz).
    BandKickHigh,
    /// The upper edge of the snare band of `rhythm.rs::BANDS` (4000 Hz).
    BandSnareHigh,
    /// The lower edge of the hat band of `rhythm.rs::BANDS` (5000 Hz).
    BandHatLow,
}

/// The names `set` knows, in the order of [`Knob`].
pub const NAMES: [&str; 15] = [
    "CHART_NOTE_MIN",
    "NOTE_GAP",
    "NOTE_RISE",
    "NOTE_SLOW",
    "LEVEL_ATTACK",
    "LEVEL_RELEASE",
    "LEVEL_AVERAGE",
    "LIVE_HIT_MIN",
    "FLUX_AVERAGE_SECONDS",
    "ONSET_DECAY_SECONDS",
    "PEAK_DECAY_SECONDS",
    "MIN_PEAK",
    "BAND_KICK_HIGH",
    "BAND_SNARE_HIGH",
    "BAND_HAT_LOW",
];

#[cfg(not(feature = "sweep-literals"))]
#[inline(always)]
pub(crate) fn knob(_which: Knob, default: f64) -> f64 {
    default
}

#[cfg(not(feature = "sweep-literals"))]
#[inline(always)]
pub(crate) fn knob32(_which: Knob, default: f32) -> f32 {
    default
}

#[cfg(feature = "sweep-literals")]
mod active {
    use super::{Knob, NAMES};
    use std::sync::atomic::{AtomicU64, Ordering};

    const UNSET: u64 = u64::MAX;
    /// The bits of an override, or [`UNSET`].
    static CELLS: [AtomicU64; 15] = [const { AtomicU64::new(UNSET) }; 15];

    pub fn get(which: Knob, default: f64) -> f64 {
        match CELLS[which as usize].load(Ordering::Relaxed) {
            UNSET => default,
            bits => f64::from_bits(bits),
        }
    }

    pub fn set(name: &str, value: Option<f64>) -> bool {
        let Some(i) = NAMES.iter().position(|n| *n == name) else {
            return false;
        };
        CELLS[i].store(value.map_or(UNSET, f64::to_bits), Ordering::Relaxed);
        true
    }
}

#[cfg(feature = "sweep-literals")]
pub(crate) fn knob(which: Knob, default: f64) -> f64 {
    active::get(which, default)
}

#[cfg(feature = "sweep-literals")]
pub(crate) fn knob32(which: Knob, default: f32) -> f32 {
    active::get(which, f64::from(default)) as f32
}

/// Override the constant called `name` (one of [`NAMES`]) with `value`, or restore it with `None`.
/// False for a name it does not know. Only a build with the feature `sweep-literals` has it.
#[cfg(feature = "sweep-literals")]
pub fn set(name: &str, value: Option<f64>) -> bool {
    active::set(name, value)
}

#[cfg(all(test, feature = "sweep-literals"))]
mod tests {
    use super::*;

    #[test]
    fn an_override_is_read_and_restored() {
        assert_eq!(knob(Knob::NoteGap, 0.1), 0.1);
        assert!(set("NOTE_GAP", Some(0.2)));
        assert_eq!(knob(Knob::NoteGap, 0.1), 0.2);
        assert_eq!(knob32(Knob::NoteGap, 0.1), 0.2);
        // The others are not touched.
        assert_eq!(knob(Knob::NoteRise, 0.35), 0.35);
        assert!(set("NOTE_GAP", None));
        assert_eq!(knob(Knob::NoteGap, 0.1), 0.1);
        assert!(!set("NOT_A_KNOB", Some(1.0)));
    }
}
