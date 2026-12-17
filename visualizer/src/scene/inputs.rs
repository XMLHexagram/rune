//! What a scene hears: `struct Music`, filled from the song's chart when it has one and from the
//! live onset tracker and spectrum otherwise, with the events since the last frame counted so
//! that a slow frame never loses a beat.
//!
//! A scene is only told of a beat when there is one to trust ([`crate::chart::trusted_rhythm`],
//! [`beat_trusted`]); for music without a beat it gets `hits` instead, the moments when
//! something audible happens ([`HitCounter`]). On top of those it fills in the signals scenes
//! are meant to read ([`Signals`]).

use std::time::Instant;

use crate::chart::ChartState;
use crate::rhythm::Rhythm;

use super::signals::{HitCounter, HitInput, SignalInput, Signals};

/// A 4-byte field of a uniform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Word {
    F(f32),
    U(u32),
}

/// Live levels from the spectrum, about 1 on average.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Levels {
    pub bass: f32,
    pub mids: f32,
    pub treble: f32,
    /// How fast it sounds now and over the song so far (Hz, 0 until measured).
    pub feel: f32,
    pub song_feel: f32,
}

/// The values of `struct Music`. What each one means is written in `docs/music.md` (the
/// reference, written in a later step); the fields after `hit` are the signals of
/// [`Signals`], which built-in scenes read instead of `bpm`, `feel` and `energy`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MusicValues {
    pub song_time: f32,
    pub playing: u32,
    pub bpm: f32,
    pub beat: f32,
    pub beat_confidence: f32,
    pub beats_per_bar: f32,
    pub bar: f32,
    pub meter_confidence: f32,
    pub beats: u32,
    pub bars: u32,
    pub sections: u32,
    pub section: f32,
    pub section_label: f32,
    pub section_repeat: f32,
    pub section_energy: f32,
    pub next_label: f32,
    pub next_energy: f32,
    pub section_time: f32,
    pub section_left: f32,
    pub section_confidence: f32,
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub harmonic: f32,
    pub phrase: f32,
    pub lead: f32,
    pub lead_onset: f32,
    pub loudness: f32,
    pub brightness: f32,
    pub percussive: f32,
    pub pulse: f32,
    pub bass: f32,
    pub mids: f32,
    pub treble: f32,
    pub energy: f32,
    pub has_chart: u32,
    pub feel: f32,
    pub song_feel: f32,
    /// How many hits (moments to move on) since the last frame, and an envelope that is the
    /// hit's strength when one happens and fades after.
    pub hits: u32,
    pub hit: f32,
    /// Tempo in bpm (never 0) and a beat clock in beats that always runs; how long a bar is in
    /// those beats (`meter`: the beats to the bar of 4/4, 3.5 for 7/8 and 4.5 for 9/8, whose
    /// beat is an eighth and a dotted quarter), how sure the beat is (0 to 1), and the slow and
    /// the faster energy of the music (0 to 1). `tempo`, `clock` and `meter` count quarter notes.
    pub tempo: f32,
    pub clock: f32,
    pub meter: f32,
    pub locked: f32,
    pub drive: f32,
    pub intensity: f32,
    /// Big moments since the last frame, the envelope of the last one, and the seconds to the
    /// next section (-1 without a chart).
    pub cues: u32,
    pub cue: f32,
    pub cue_in: f32,
    /// Melody notes since the last frame and their envelope.
    pub notes: u32,
    pub note: f32,
    /// The bass, mids and treble smoothed (quick to rise, slow to fall).
    pub band_low: f32,
    pub band_mid: f32,
    pub band_high: f32,
    /// Hard hits inside a section since the last frame and their envelope.
    pub impacts: u32,
    pub impact: f32,
    /// A phase in beats that moves on as much as the music does (MilkDrop's way of moving with
    /// `bass_att`), for motion that needs no beat.
    pub flow: f32,
    /// How high the section is in the song, 0 to 1: half its loudness, half its rank among the
    /// song's sections (see `scene::signals`).
    pub level: f32,
    /// How long a beat is, in bpm (never 0): the grid's tempo while the beat is followed, else
    /// what `feel` says (as `tempo`). Durations in beats and everything in phase with `clock` take it. Where the
    /// motion octave is 0 it equals `tempo`.
    pub beat_tempo: f32,
    /// How strongly the next section's start is being announced, 0 to 1: it rises over the last
    /// seconds before a section that comes in hard and falls to 0 where the section starts. 0
    /// without a chart. Since phase 4.
    pub build: f32,
    /// How widely the loudness of this song moves, 0 to 1 (from the chart's loudness range; 0.5
    /// where it is not known). A property of the song, not of the moment. Since phase 4.
    pub dynamics: f32,
    /// How much is heard, 0 to 1: the loudness against the song's 10th percentile above the gate
    /// (a chart's, or the live tracker's), so that a fade-out and silence read 0 whatever the
    /// song's level. Since Wave C.
    pub audible: f32,
}

impl MusicValues {
    /// How many beats the bar has on the meter's own grid, which `beats` and `bars` count (2 to
    /// 7): `beats_per_bar` of the chart, else `meter` rounded.
    pub fn grid_meter(&self) -> f32 {
        if self.beats_per_bar.is_finite() && self.beats_per_bar >= 1.0 {
            self.beats_per_bar.round().clamp(2.0, 7.0)
        } else {
            self.meter.round().max(1.0)
        }
    }

    /// The bars the song has run with the phase in the bar as the fraction (`bar_clock`): with a
    /// chart its own bar, which holds across a change of meter (where `clock / meter` does not: the
    /// clock counts quarter notes and the bars have changed length); else the clock in bars.
    pub fn bar_position(&self) -> f32 {
        if self.has_chart != 0 && self.beats_per_bar >= 1.0 {
            self.bar
        } else {
            self.clock / self.meter.max(1.0)
        }
    }

    /// How long a beat of the grid is in the quarter notes `clock` counts: 1 where the beat is
    /// a quarter note, 1/2 for an eighth, 3/2 for a dotted quarter.
    pub fn beat_quarters(&self) -> f32 {
        self.meter.max(1.0) / self.grid_meter()
    }

    /// Name and value of every field, in the order of `struct Music`. New fields go at the end.
    pub fn fields(&self) -> [(&'static str, Word); 62] {
        use Word::{F, U};
        [
            ("song_time", F(self.song_time)),
            ("playing", U(self.playing)),
            ("bpm", F(self.bpm)),
            ("beat", F(self.beat)),
            ("beat_confidence", F(self.beat_confidence)),
            ("beats_per_bar", F(self.beats_per_bar)),
            ("bar", F(self.bar)),
            ("meter_confidence", F(self.meter_confidence)),
            ("beats", U(self.beats)),
            ("bars", U(self.bars)),
            ("sections", U(self.sections)),
            ("section", F(self.section)),
            ("section_label", F(self.section_label)),
            ("section_repeat", F(self.section_repeat)),
            ("section_energy", F(self.section_energy)),
            ("next_label", F(self.next_label)),
            ("next_energy", F(self.next_energy)),
            ("section_time", F(self.section_time)),
            ("section_left", F(self.section_left)),
            ("section_confidence", F(self.section_confidence)),
            ("low", F(self.low)),
            ("mid", F(self.mid)),
            ("high", F(self.high)),
            ("harmonic", F(self.harmonic)),
            ("phrase", F(self.phrase)),
            ("lead", F(self.lead)),
            ("lead_onset", F(self.lead_onset)),
            ("loudness", F(self.loudness)),
            ("brightness", F(self.brightness)),
            ("percussive", F(self.percussive)),
            ("pulse", F(self.pulse)),
            ("bass", F(self.bass)),
            ("mids", F(self.mids)),
            ("treble", F(self.treble)),
            ("energy", F(self.energy)),
            ("has_chart", U(self.has_chart)),
            ("feel", F(self.feel)),
            ("song_feel", F(self.song_feel)),
            ("hits", U(self.hits)),
            ("hit", F(self.hit)),
            ("tempo", F(self.tempo)),
            ("clock", F(self.clock)),
            ("meter", F(self.meter)),
            ("locked", F(self.locked)),
            ("drive", F(self.drive)),
            ("intensity", F(self.intensity)),
            ("cues", U(self.cues)),
            ("cue", F(self.cue)),
            ("cue_in", F(self.cue_in)),
            ("notes", U(self.notes)),
            ("note", F(self.note)),
            ("band_low", F(self.band_low)),
            ("band_mid", F(self.band_mid)),
            ("band_high", F(self.band_high)),
            ("impacts", U(self.impacts)),
            ("impact", F(self.impact)),
            ("flow", F(self.flow)),
            ("level", F(self.level)),
            ("beat_tempo", F(self.beat_tempo)),
            ("build", F(self.build)),
            ("dynamics", F(self.dynamics)),
            ("audible", F(self.audible)),
        ]
    }

    /// Export all 62 fields as `f32` values in the exact order of `struct Music`.
    pub fn to_floats(self) -> Vec<f32> {
        self.fields()
            .into_iter()
            .map(|(_, word)| match word {
                Word::F(v) => v,
                Word::U(v) => v as f32,
            })
            .collect()
    }

    /// The uniform's bytes, padded to a multiple of 16.
    pub fn bytes(&self) -> Vec<u8> {
        let mut bytes: Vec<u8> = self
            .fields()
            .iter()
            .flat_map(|(_, word)| match *word {
                Word::F(v) => v.to_le_bytes(),
                Word::U(v) => v.to_le_bytes(),
            })
            .collect();
        bytes.resize(bytes.len().next_multiple_of(16), 0);
        bytes
    }
}

/// Counts how many whole beats, bars and sections went by between frames, and the hits. A jump
/// backwards (a seek, a new song) counts nothing and starts over from there; so does a jump of
/// more than [`EventCounter::MAX_JUMP`] (a seek forwards), which would otherwise fire a burst.
#[derive(Clone, Debug, Default)]
pub struct EventCounter {
    last: Option<(f64, f64, f64)>,
    /// Whether the last frame had a chart: the beat, bar and section of a chart and of the live
    /// tracker are unrelated numbers, so a change of source is a jump.
    chart: Option<bool>,
    /// The hits made of onsets, when there is no beat.
    hits: HitCounter,
    /// The signals made of the raw values.
    signals: Signals,
}

/// The wall seconds between frames, which `hit` and the music's signals move on by (see
/// [`music`]): a paused song still fades them. Not cut: the signals take at most [`MAX_WALL_DT`]
/// of a frame for their fades and all of it for what counts time.
#[derive(Debug, Default)]
pub struct WallClock {
    /// When the last frame was.
    last: Option<Instant>,
}

impl WallClock {
    /// Wall seconds from the last call to `now` (0 on the first). `now`
    /// is the frame's wall time (see `FrameInput::wall`), once per frame: asking again would give
    /// the time since this very call.
    pub fn tick(&mut self, now: Instant) -> f64 {
        let dt = self.last.map_or(0.0, |before| {
            now.saturating_duration_since(before).as_secs_f64()
        });
        self.last = Some(now);
        dt
    }
}

impl EventCounter {
    const MAX_JUMP: f64 = 8.0;

    /// The crossings since the last call, for the beat, bar and section counters now.
    pub fn tick(&mut self, beat: f64, bar: f64, section: f64) -> (u32, u32, u32) {
        let crossed = |before: f64, now: f64| {
            let n = now.floor() - before.floor();
            if (1.0..=Self::MAX_JUMP).contains(&n) {
                n as u32
            } else {
                0
            }
        };
        let counts = match self.last {
            Some((b, r, s)) => (crossed(b, beat), crossed(r, bar), crossed(s, section)),
            None => (0, 0, 0),
        };
        self.last = Some((beat, bar, section));
        counts
    }

    /// Tells whether this frame has a chart; when that changes, the counting starts over.
    fn follow(&mut self, chart: bool) {
        if self.chart.is_some_and(|before| before != chart) {
            self.last = None;
        }
        self.chart = Some(chart);
    }
}

/// Whether the beats of `rhythm` (as [`trusted_rhythm`] left it) are to be told to scenes: those
/// of a chart with beats always are. The live tracker has no tempo (its `bpm` is 0, and
/// `trusted_rhythm` gives a tempo only from a chart), so without a chart there is no beat to trust.
pub fn beat_trusted(rhythm: &Rhythm) -> bool {
    rhythm.bpm > 0.0
}

/// `struct Music` for this frame. `song` is the song time and whether it plays; `wall_dt` the
/// wall seconds since the last frame, which the signals move on by (the caller's clock, or a fixed
/// step for a song played ahead of time).
pub fn music(
    rhythm: &Rhythm,
    chart: Option<&ChartState>,
    levels: Levels,
    song: (f64, bool),
    events: &mut EventCounter,
    wall_dt: f64,
) -> MusicValues {
    events.follow(chart.is_some());
    let mut m = MusicValues {
        song_time: song.0 as f32,
        playing: u32::from(song.1),
        bpm: rhythm.bpm as f32,
        beat: rhythm.beat as f32,
        beat_confidence: rhythm.confidence as f32,
        bass: levels.bass,
        mids: levels.mids,
        treble: levels.treble,
        energy: rhythm.energy as f32,
        lead: -1.0,
        feel: levels.feel,
        song_feel: levels.song_feel,
        ..Default::default()
    };
    let (bar, section) = match chart {
        Some(c) => {
            m.has_chart = 1;
            m.beats_per_bar = c.beats_per_bar as f32;
            m.bar = c.bar as f32;
            m.meter_confidence = c.meter_confidence as f32;
            m.section = c.section as f32;
            m.section_label = c.section_label as f32;
            m.section_repeat = c.section_repeat as f32;
            m.section_energy = c.section_energy as f32;
            m.next_label = c.next_label as f32;
            m.next_energy = c.next_energy as f32;
            m.section_time = c.section_time as f32;
            m.section_left = c.section_left as f32;
            m.section_confidence = c.section_confidence as f32;
            m.low = c.events[0] as f32;
            m.mid = c.events[1] as f32;
            m.high = c.events[2] as f32;
            m.harmonic = c.events[3] as f32;
            m.phrase = c.events[4] as f32;
            // The chart counts streams from 1 with 0 for none.
            m.lead = c.lead as f32 - 1.0;
            m.lead_onset = c.lead_event as f32;
            m.loudness = c.loudness as f32;
            m.audible = c.audible as f32;
            m.brightness = c.brightness as f32;
            m.percussive = c.percussive as f32;
            m.pulse = c.pulse as f32;
            // The chart heard the whole song; older charts lack it, and the live measure stays.
            if c.feel > 0.0 {
                m.feel = c.feel as f32;
                m.song_feel = c.song_feel as f32;
            }
            (c.bar, c.section)
        }
        None => {
            // Without a chart (no tempo, so no beats): bars of four, one long section, and
            // levels from what plays now.
            m.beats_per_bar = 4.0;
            m.bar = (rhythm.beat / 4.0) as f32;
            m.low = rhythm.kick as f32;
            m.mid = rhythm.snare as f32;
            m.high = rhythm.hat as f32;
            m.loudness = (rhythm.energy as f32 / 2.0).clamp(0.0, 1.0);
            m.audible = rhythm.audible as f32;
            m.section_energy = m.loudness;
            m.next_energy = m.loudness;
            m.pulse = rhythm.confidence as f32;
            (rhythm.beat / 4.0, 0.0)
        }
    };
    // The beats counted are those of the meter's grid (every eighth of 7/8, every dotted quarter
    // of 9/8), where the ear takes them; `beat` and `clock` are in quarter notes. A state that
    // `Chart::at` did not make (no `bar_quarters`) counts by its beat.
    let counted = match chart {
        Some(c) if c.bar_quarters > 0.0 => c.grid_beat,
        _ => rhythm.beat,
    };
    let beat = if rhythm.bpm > 0.0 { counted } else { 0.0 };
    (m.beats, m.bars, m.sections) = events.tick(beat, bar, section);
    // Beats and bars only count where there is a beat to trust; the counters ran on regardless,
    // so that a beat found later does not fire what went by. Nor is an untrusted tempo shown:
    // a scene reads `bpm > 0` as "there is a beat" and takes its speeds from `feel` otherwise.
    // A chart's beats run on through a silent end or gap, but nothing is heard there to follow.
    let trusted = beat_trusted(rhythm) && !chart.is_some_and(|c| c.silent);
    if !trusted {
        (m.beats, m.bars, m.bpm) = (0, 0, 0.0);
    }
    let input = HitInput {
        beats: m.beats,
        trusted,
        chart,
        rhythm,
        song_time: song.0,
        wall_dt,
    };
    (m.hits, m.hit) = events.hits.tick(&input);
    // The signals read the finished raw values, so they come last.
    let input = SignalInput {
        trusted,
        chart,
        rhythm,
        song_time: song.0,
        wall_dt,
    };
    events.signals.tick(&input, &mut m);
    m
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::signals::{MAX_WALL_DT, decays};
    use super::*;
    use crate::chart::trusted_rhythm;

    /// One stretch of a song in a meter, for [`grid_song`]: bars, beats to the bar, the length of a
    /// beat in quarter notes (num, den) and the meter's name.
    #[derive(Clone, Copy)]
    struct Stretch {
        bars: u32,
        beats_per_bar: u32,
        quarter: (u16, u16),
        name: (u32, u32),
    }

    const FOUR_FOUR: Stretch = Stretch {
        bars: 8,
        beats_per_bar: 4,
        quarter: (1, 1),
        name: (4, 4),
    };
    const SEVEN_EIGHT: Stretch = Stretch {
        bars: 12,
        beats_per_bar: 7,
        quarter: (1, 2),
        name: (7, 8),
    };
    const NINE_EIGHT: Stretch = Stretch {
        bars: 12,
        beats_per_bar: 3,
        quarter: (3, 2),
        name: (9, 8),
    };

    /// A song of these stretches at 120 quarter notes a minute from 1 s, as the bundle of the
    /// analysis holds it, and the chart of it over the version 3 wire.
    fn grid_song(stretches: &[Stretch]) -> (chart_analyzer::AnalysisBundle, crate::chart::Chart) {
        use chart_analyzer::bundle::MeterSegment;
        use chart_analyzer::chart::Beat;

        let mut bundle = chart_analyzer::analyze_bundle(&[0.0; 4410]);
        let (mut t, mut bar) = (1.0f64, 0i64);
        let (mut beats, mut segments) = (vec![], vec![]);
        for s in stretches {
            let seconds = 0.5 * f64::from(s.quarter.0) / f64::from(s.quarter.1);
            segments.push((t, *s));
            for _ in 0..s.bars {
                for pos in 0..s.beats_per_bar {
                    beats.push(Beat {
                        t,
                        bar,
                        pos: i64::from(pos),
                        strength: 1.0,
                        confidence: 0.9,
                    });
                    t += seconds;
                }
                bar += 1;
            }
        }
        let duration = t + 2.0;
        bundle.duration = duration;
        bundle.motion.beats = beats;
        bundle.motion.meter.beats_per_bar = stretches[0].beats_per_bar;
        bundle.motion.meter_segments = segments
            .iter()
            .enumerate()
            .map(|(i, (start, s))| MeterSegment {
                start: if i == 0 { 0.0 } else { *start },
                end: segments.get(i + 1).map_or(duration, |next| next.0),
                numerator: s.name.0,
                denominator: s.name.1,
                beats_per_bar: s.beats_per_bar,
                beat_quarter_num: s.quarter.0,
                beat_quarter_den: s.quarter.1,
                confidence: 0.9,
            })
            .collect();
        // Not a silent song, which has no beat to follow; no sections.
        let frames = (duration / 0.5).ceil() as usize + 1;
        let c = &mut bundle.curves;
        c.hop = 0.5;
        for curve in [
            &mut c.loudness,
            &mut c.brightness,
            &mut c.percussive,
            &mut c.beat_conf,
            &mut c.feel,
            &mut c.harmonic_change,
            &mut c.note_density,
            &mut c.swell,
            &mut c.drum_weight,
        ] {
            *curve = vec![0.8; frames];
        }
        // No sections, so nothing is announced.
        c.anticipation = vec![0.0; frames];
        bundle.structure.sections.clear();
        bundle.structure.section_loudness_lu.clear();
        bundle.structure.section_stats.clear();
        bundle.validate().expect("a whole bundle");
        let chart = crate::chart::Chart::from_bundle(&bundle);
        let chart = crate::chart::Chart::decode(&chart.encode().unwrap()).unwrap();
        (bundle, chart)
    }

    /// What the scenes and the inspector have at song time `t`.
    fn frame(
        chart: &crate::chart::Chart,
        events: &mut EventCounter,
        t: f64,
    ) -> (ChartState, MusicValues) {
        let state = chart.at(t);
        let rhythm = trusted_rhythm(Rhythm::default(), Some(&state));
        let m = music(
            &rhythm,
            Some(&state),
            Levels::default(),
            (t, true),
            events,
            1.0 / 60.0,
        );
        (state, m)
    }

    /// The beat (index in the bundle) at or before `t`, and its segment.
    fn owner(
        b: &chart_analyzer::AnalysisBundle,
        t: f64,
    ) -> (
        &chart_analyzer::chart::Beat,
        &chart_analyzer::bundle::MeterSegment,
    ) {
        let beats = &b.motion.beats;
        let a = &beats[beats.partition_point(|x| x.t <= t).saturating_sub(1)];
        let seg = b
            .motion
            .meter_segments
            .iter()
            .rev()
            .find(|s| s.start <= a.t)
            .unwrap();
        (a, seg)
    }

    /// Plays the song from `from` to `to` s in frames of 1/60 s and holds the music of every
    /// frame to what the bundle says: the meter in the clock's quarter notes, the beats and bars
    /// counted on the meter's grid at the beats the ear takes, a clock that runs at the quarter
    /// notes' tempo in phase with the chart's beat, a steady tempo, and an inspector that reads
    /// the bar and the beat in it of the grid.
    fn play(b: &chart_analyzer::AnalysisBundle, chart: &crate::chart::Chart, from: f64, to: f64) {
        use crate::inspect::InspectMusic;

        let mut events = EventCounter::default();
        let dt = 1.0 / 60.0;
        let frames = ((to - from) / dt) as usize;
        let (mut beats, mut bars) = (0u32, 0u32);
        let mut first: Option<(f64, f32, ChartState)> = None;
        let mut last = (from, 0.0f32, ChartState::default());
        let mut previous_clock = f32::NEG_INFINITY;
        for k in 0..frames {
            let t = from + dt * k as f64;
            let (state, m) = frame(chart, &mut events, t);
            let (a, seg) = owner(b, t);
            let per_bar = f64::from(seg.beats_per_bar);
            let quarters = f64::from(seg.beat_quarter_num) / f64::from(seg.beat_quarter_den);
            // The meter: a bar in quarter notes, the beats to it, the length of a beat.
            assert!(
                (f64::from(m.meter) - per_bar * quarters).abs() < 1e-6,
                "{t}"
            );
            assert_eq!(m.beats_per_bar, per_bar as f32, "{t}");
            assert_eq!(m.grid_meter(), per_bar as f32, "{t}");
            assert!(
                (f64::from(m.beat_quarters()) - quarters).abs() < 1e-6,
                "{t}"
            );
            // The tempo, in quarter notes.
            assert!((f64::from(m.bpm) - 120.0).abs() < 1e-3, "{t}: {}", m.bpm);
            // The inspector: the beat of the bar of the grid.
            let read = InspectMusic::of(&m);
            let phase = (t - a.t) / (0.5 * quarters);
            if (1e-3..1.0 - 1e-3).contains(&phase) {
                assert_eq!(
                    (i64::from(read.bar), i64::from(read.beat_in_bar)),
                    (a.bar, a.pos + 1),
                    "{t}"
                );
            }
            assert!((1..=seg.beats_per_bar).contains(&read.beat_in_bar), "{t}");
            // The clock never goes back.
            assert!(m.clock >= previous_clock, "{t}");
            previous_clock = m.clock;
            if k > 0 {
                beats += m.beats;
                bars += m.bars;
            } else {
                first = Some((t, m.clock, state.clone()));
            }
            last = (t, m.clock, state);
        }
        let (t0, clock0, first) = first.unwrap();
        let (t1, clock1, end) = last;
        // The beats and bars counted are those that came: each at its own beat of the grid.
        let beats_between = b
            .motion
            .beats
            .iter()
            .filter(|x| x.t > t0 && x.t <= t1)
            .count();
        assert_eq!(beats as usize, beats_between, "beats {t0}..{t1}");
        assert_eq!(
            beats,
            (end.grid_beat.floor() - first.grid_beat.floor()) as u32
        );
        let downbeats = b
            .motion
            .beats
            .iter()
            .filter(|x| x.pos == 0 && x.t > t0 && x.t <= t1)
            .count();
        assert_eq!(bars as usize, downbeats, "bars {t0}..{t1}");
        // The clock is the chart's quarter phase, run on at the quarter notes' tempo.
        assert!(
            ((f64::from(clock1) - f64::from(clock0)) - (end.beat - first.beat)).abs() < 0.02,
            "the clock ran {} quarters, the chart's beat {}",
            clock1 - clock0,
            end.beat - first.beat
        );
    }

    #[test]
    fn a_seven_eight_song_counts_its_eighth_note_beats_and_runs_its_clock_in_quarters() {
        let (b, chart) = grid_song(&[SEVEN_EIGHT]);
        play(&b, &chart, 3.0, 20.0);
        // 2 quarter notes a second, 3.5 to the bar, and the tempo is steady in the end.
        let mut events = EventCounter::default();
        let m = frame(&chart, &mut events, 12.0).1;
        assert_eq!((m.meter, m.beats_per_bar), (3.5, 7.0));
        assert!(
            (f64::from(m.beat_tempo) - 120.0).abs() < 1.2,
            "{}",
            m.beat_tempo
        );
    }

    #[test]
    fn a_nine_eight_song_counts_its_dotted_quarters() {
        let (b, chart) = grid_song(&[NINE_EIGHT]);
        play(&b, &chart, 3.0, 20.0);
        let mut events = EventCounter::default();
        let m = frame(&chart, &mut events, 12.0).1;
        assert_eq!((m.meter, m.beats_per_bar), (4.5, 3.0));
    }

    #[test]
    fn a_song_that_goes_from_four_four_into_seven_eight_holds_one_clock_and_counts_both() {
        let (b, chart) = grid_song(&[FOUR_FOUR, SEVEN_EIGHT]);
        let cut = b.motion.meter_segments[1].start;
        // Across the cut, from well before it to well after.
        play(&b, &chart, cut - 8.0, cut + 12.0);
        let mut events = EventCounter::default();
        let before = frame(&chart, &mut events, cut - 0.01).1;
        let after = frame(&chart, &mut events, cut + 0.01).1;
        assert_eq!(
            (
                before.meter,
                before.beats_per_bar,
                after.meter,
                after.beats_per_bar
            ),
            (4.0, 4.0, 3.5, 7.0)
        );
        // The inspector reads the bar of the grid: the cut is the downbeat of the next bar.
        let (a, _) = owner(&b, cut);
        let read = crate::inspect::InspectMusic::of(&after);
        assert_eq!((i64::from(read.bar), read.beat_in_bar), (a.bar, 1));
    }

    /// The bar gates of a scene (`floor(bar_clock)`, the paperclip's and a step in bars of
    /// `clock`) open at the downbeats of the chart, also after 4/4 gives way to 7/8, where
    /// `floor(clock / meter)` opens them at other times.
    #[test]
    fn the_bar_gates_open_at_the_downbeats_across_a_change_of_meter() {
        let (b, chart) = grid_song(&[FOUR_FOUR, SEVEN_EIGHT]);
        let downbeats: Vec<f64> = b
            .motion
            .beats
            .iter()
            .filter(|x| x.pos == 0 && x.t > 1.0)
            .map(|x| x.t)
            .collect();
        let mut events = EventCounter::default();
        let dt = 1.0 / 240.0;
        let cut = b.motion.meter_segments[1].start;
        let mut old_gate = vec![];
        let mut gates = vec![];
        let mut last = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        let mut t = cut - 4.0;
        while t < cut + 6.0 {
            let m = frame(&chart, &mut events, t).1;
            let now = (m.bar_position().floor(), (m.clock / m.meter).floor());
            if now.0 > last.0 && last.0.is_finite() {
                gates.push(t);
            }
            if now.1 > last.1 && last.1.is_finite() {
                old_gate.push(t);
            }
            last = now;
            t += dt;
        }
        // Every downbeat in the window opens one gate, within a frame of it.
        let window: Vec<f64> = downbeats
            .iter()
            .copied()
            .filter(|d| *d > cut - 4.0 && *d < cut + 6.0)
            .collect();
        assert_eq!(gates.len(), window.len(), "{gates:?} {window:?}");
        for (g, d) in gates.iter().zip(&window) {
            assert!((g - d).abs() <= 2.0 * dt, "gate {g} for the downbeat {d}");
        }
        // The first two bars after the cut: at the cut and one 7/8 bar (1.75 s) on.
        assert!(window.iter().any(|d| (d - cut).abs() < 1e-9));
        assert!(window.iter().any(|d| (d - (cut + 1.75)).abs() < 1e-9));
        // The old gates are not at the downbeats after the cut.
        assert!(
            old_gate
                .iter()
                .zip(&gates)
                .any(|(o, g)| (o - g).abs() > 0.1)
        );
    }

    #[test]
    fn a_seek_anywhere_in_a_changing_meter_reads_what_the_grid_says() {
        use crate::inspect::InspectMusic;

        let (b, chart) = grid_song(&[FOUR_FOUR, SEVEN_EIGHT, NINE_EIGHT]);
        let (first, last) = (b.motion.beats[0].t, b.motion.beats.last().unwrap().t);
        let mut events = EventCounter::default();
        let mut x = 12345u64;
        let mut times: Vec<f64> = (0..300)
            .map(|_| {
                x = x
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                first + (x >> 11) as f64 / (1u64 << 53) as f64 * (last - first)
            })
            .collect();
        // The cuts and every beat, to the hair either side.
        for seg in &b.motion.meter_segments[1..] {
            times.extend([seg.start - 1e-4, seg.start, seg.start + 1e-4]);
        }
        times.extend(
            b.motion
                .beats
                .iter()
                .flat_map(|x| [x.t - 1e-4, x.t, x.t + 1e-4]),
        );
        for t in times {
            let (state, m) = frame(&chart, &mut events, t);
            let (a, seg) = owner(&b, t);
            let quarters = f64::from(seg.beat_quarter_num) / f64::from(seg.beat_quarter_den);
            assert!(
                (f64::from(m.meter) - f64::from(seg.beats_per_bar) * quarters).abs() < 1e-6,
                "{t}"
            );
            assert_eq!(m.beats_per_bar, seg.beats_per_bar as f32, "{t}");
            // Exactly on a beat (and a hair after it) the inspector reads that beat; a hair
            // before it, the one before.
            let read = InspectMusic::of(&m);
            let into = (t - a.t) / (0.5 * quarters);
            if into < 1e-3 {
                assert_eq!(
                    (i64::from(read.bar), i64::from(read.beat_in_bar)),
                    (a.bar, a.pos + 1),
                    "{t}"
                );
            }
            assert!((1..=seg.beats_per_bar).contains(&read.beat_in_bar), "{t}");
            assert!(state.grid_beat >= 0.0 || t < first);
        }
    }

    #[test]
    fn the_wall_clock_counts_the_time_between_frames_and_caps_a_long_pause() {
        let start = Instant::now();
        let mut clock = WallClock::default();
        assert_eq!(
            clock.tick(start),
            0.0,
            "the first frame has no time before it"
        );
        let dt = clock.tick(start + Duration::from_millis(16));
        assert!((dt - 0.016).abs() < 1e-9, "{dt}");
        let after_pause = clock.tick(start + Duration::from_secs(3600));
        assert_eq!(
            after_pause.round(),
            3600.0,
            "a long pause is not cut: the signals cap it"
        );
        assert_eq!(
            clock.tick(start),
            0.0,
            "a clock that went back counts nothing"
        );
    }

    #[test]
    fn a_slow_frame_still_counts_every_beat() {
        let mut events = EventCounter::default();
        assert_eq!(events.tick(10.9, 2.7, 0.0), (0, 0, 0));
        assert_eq!(events.tick(11.0, 2.75, 0.0), (1, 0, 0));
        assert_eq!(events.tick(11.5, 2.9, 0.0), (0, 0, 0));
        // Three beats and a bar line inside one frame.
        assert_eq!(events.tick(14.1, 3.5, 1.0), (3, 1, 1));
    }

    #[test]
    fn seeking_fires_nothing() {
        let mut events = EventCounter::default();
        events.tick(40.2, 10.0, 3.0);
        assert_eq!(events.tick(3.5, 0.9, 0.0), (0, 0, 0));
        assert_eq!(events.tick(4.0, 1.0, 0.0), (1, 1, 0));
        // A seek forwards lands far ahead: no burst of beats.
        assert_eq!(events.tick(120.0, 30.0, 9.0), (0, 0, 0));
    }

    #[test]
    fn music_fields_pack_in_order() {
        let m = MusicValues {
            song_time: 2.0,
            has_chart: 1,
            hits: 3,
            hit: 0.5,
            tempo: 120.0,
            cues: 2,
            impact: 0.25,
            flow: 7.5,
            beat_tempo: 100.0,
            ..Default::default()
        };
        let bytes = m.bytes();
        // 62 words padded to a multiple of 16 bytes; the newest are last and the old ones have
        // not moved.
        assert_eq!(m.fields().len(), 62);
        assert_eq!(bytes.len(), 256);
        assert_eq!(&bytes[0..4], &2.0f32.to_le_bytes());
        assert_eq!(&bytes[140..144], &1u32.to_le_bytes());
        assert_eq!(&bytes[152..156], &3u32.to_le_bytes());
        assert_eq!(&bytes[156..160], &0.5f32.to_le_bytes());
        assert_eq!(&bytes[160..164], &120.0f32.to_le_bytes());
        assert_eq!(&bytes[184..188], &2u32.to_le_bytes());
        assert_eq!(&bytes[220..224], &0.25f32.to_le_bytes());
        assert_eq!(&bytes[224..228], &7.5f32.to_le_bytes());
        assert_eq!(&bytes[228..232], &[0; 4]);
        assert_eq!(&bytes[232..236], &100.0f32.to_le_bytes());
        assert_eq!(&bytes[236..244], &[0; 8]);
        let names: Vec<_> = m.fields().iter().map(|(name, _)| *name).collect();
        assert_eq!(&names[39..42], ["hit", "tempo", "clock"]);
        assert_eq!(names[55], "impact");
        assert_eq!(names[56], "flow");
        assert_eq!(names[58], "beat_tempo");
        assert_eq!(names[59..], ["build", "dynamics", "audible"]);
    }

    /// The names of the fields at `a86fe6351` in order: a scene reads them by name or place, so
    /// none moves and a new one goes at the end.
    const FIELDS_AT_PHASE_4: [&str; 59] = [
        "song_time",
        "playing",
        "bpm",
        "beat",
        "beat_confidence",
        "beats_per_bar",
        "bar",
        "meter_confidence",
        "beats",
        "bars",
        "sections",
        "section",
        "section_label",
        "section_repeat",
        "section_energy",
        "next_label",
        "next_energy",
        "section_time",
        "section_left",
        "section_confidence",
        "low",
        "mid",
        "high",
        "harmonic",
        "phrase",
        "lead",
        "lead_onset",
        "loudness",
        "brightness",
        "percussive",
        "pulse",
        "bass",
        "mids",
        "treble",
        "energy",
        "has_chart",
        "feel",
        "song_feel",
        "hits",
        "hit",
        "tempo",
        "clock",
        "meter",
        "locked",
        "drive",
        "intensity",
        "cues",
        "cue",
        "cue_in",
        "notes",
        "note",
        "band_low",
        "band_mid",
        "band_high",
        "impacts",
        "impact",
        "flow",
        "level",
        "beat_tempo",
    ];

    #[test]
    fn the_old_fields_keep_their_places_and_the_music_row_fits_the_state_texture() {
        let fields = MusicValues::default().fields();
        for (i, name) in FIELDS_AT_PHASE_4.iter().enumerate() {
            assert_eq!(fields[i].0, *name, "field {i} moved");
        }
        assert_eq!(
            (fields[59].0, fields[60].0, fields[61].0),
            ("build", "dynamics", "audible")
        );
        // The music row of the state texture (`StatePacker`, row 0, columns 128 to 191) holds 64.
        assert!(fields.len() <= 64);
    }

    #[test]
    fn without_a_chart_the_tracker_fills_in() {
        let rhythm = Rhythm {
            bpm: 120.0,
            beat: 9.25,
            confidence: 0.8,
            kick: 0.5,
            energy: 1.2,
            ..Default::default()
        };
        let mut events = EventCounter::default();
        let m = music(
            &rhythm,
            None,
            Levels::default(),
            (3.0, true),
            &mut events,
            0.0,
        );
        assert_eq!(m.has_chart, 0);
        assert_eq!(m.lead, -1.0);
        assert_eq!(m.low, 0.5);
        assert!((m.bar - 2.3125).abs() < 1e-6);
        assert!((m.loudness - 0.6).abs() < 1e-6);
    }

    #[test]
    fn a_beat_is_trusted_when_there_is_a_tempo_and_the_live_tracker_has_none() {
        let with = |bpm| Rhythm {
            bpm,
            ..Default::default()
        };
        assert!(beat_trusted(&with(120.0)));
        assert!(!beat_trusted(&with(0.0)));
        // What the player gives without a chart: the live tracker's rhythm through `trusted_rhythm`,
        // which has no tempo, whatever the tracker found.
        let heard = Rhythm {
            kick: 1.0,
            energy: 1.0,
            ..Default::default()
        };
        assert!(!beat_trusted(&trusted_rhythm(heard, None)));
    }

    #[test]
    fn a_rhythm_without_a_tempo_tells_no_beats_and_one_with_a_tempo_does() {
        let rhythm = |bpm, beat| Rhythm {
            bpm,
            beat,
            ..Default::default()
        };
        let mut events = EventCounter::default();
        music(
            &rhythm(0.0, 9.9),
            None,
            Levels::default(),
            (1.0, true),
            &mut events,
            0.0,
        );
        let m = music(
            &rhythm(0.0, 10.1),
            None,
            Levels::default(),
            (1.1, true),
            &mut events,
            0.0,
        );
        assert_eq!((m.beats, m.bars), (0, 0));
        // No tempo is shown either: scenes take their speeds from `feel` then.
        assert_eq!(m.bpm, 0.0);
        // A tempo now: the next beat counts, and no beat is owed for the ones before.
        let m = music(
            &rhythm(120.0, 10.9),
            None,
            Levels::default(),
            (1.5, true),
            &mut events,
            0.0,
        );
        assert_eq!(m.beats, 0);
        let m = music(
            &rhythm(120.0, 11.1),
            None,
            Levels::default(),
            (1.6, true),
            &mut events,
            0.0,
        );
        assert_eq!(m.beats, 1);
        assert_eq!(m.bpm, 120.0);
        assert_eq!((m.hits, m.hit), (1, 1.0));
    }

    #[test]
    fn a_silent_stretch_of_a_chart_tells_no_beat_and_none_piled_up_after() {
        let live = Rhythm::default();
        let at = |beat: f64, silent| ChartState {
            bpm: 120.0,
            beat,
            beat_confidence: 0.0,
            bar: beat / 4.0,
            silent,
            ..Default::default()
        };
        let mut events = EventCounter::default();
        let mut step = |chart: ChartState| {
            let rhythm = trusted_rhythm(live, Some(&chart));
            let m = music(
                &rhythm,
                Some(&chart),
                Levels::default(),
                (chart.beat / 2.0, true),
                &mut events,
                0.0,
            );
            (m.beats, m.bars, m.bpm, m.hits)
        };
        step(at(3.9, false));
        assert_eq!(step(at(4.0, false)), (1, 1, 120.0, 1));
        // The chart's grid goes on through the silence: nothing is told.
        for beat in [5.0, 6.0, 7.0, 8.0] {
            assert_eq!(step(at(beat, true)), (0, 0, 0.0, 0));
        }
        // The sound comes back: the next beat counts, the ones that went by do not.
        assert_eq!(step(at(8.5, false)), (0, 0, 120.0, 0));
        assert_eq!(step(at(9.0, false)), (1, 0, 120.0, 1));
    }

    #[test]
    fn a_chart_without_beats_tells_none_though_the_tracker_is_sure() {
        let live = Rhythm {
            bpm: 120.0,
            beat: 40.0,
            confidence: 0.9,
            kick: 0.2,
            ..Default::default()
        };
        let chart = ChartState {
            lead: 1.0,
            ..Default::default()
        };
        let rhythm = trusted_rhythm(live, Some(&chart));
        assert_eq!(
            (rhythm.bpm, rhythm.beat, rhythm.confidence),
            (0.0, 0.0, 0.0)
        );
        assert_eq!(rhythm.kick, 0.2);
        let mut events = EventCounter::default();
        for i in 0..5 {
            let m = music(
                &rhythm,
                Some(&chart),
                Levels::default(),
                (f64::from(i), true),
                &mut events,
                0.0,
            );
            assert_eq!(
                (m.beats, m.bars, m.bpm, m.beat_confidence),
                (0, 0, 0.0, 0.0)
            );
        }
    }

    #[test]
    fn the_chart_taking_over_fires_nothing_and_a_chart_with_beats_replaces_the_tracker() {
        let live = Rhythm {
            bpm: 90.0,
            beat: 20.5,
            confidence: 0.9,
            ..Default::default()
        };
        let mut events = EventCounter::default();
        music(
            &live,
            None,
            Levels::default(),
            (10.0, true),
            &mut events,
            0.0,
        );
        let m = music(
            &live,
            None,
            Levels::default(),
            (10.1, true),
            &mut events,
            0.0,
        );
        assert_eq!(m.beats, 0);
        // The chart arrives with its beat count a few ahead of the tracker's, as a number
        // unrelated to it: no burst.
        let chart = ChartState {
            bpm: 128.0,
            beat: 24.2,
            beat_confidence: 0.5,
            bar: 6.0,
            ..Default::default()
        };
        let rhythm = trusted_rhythm(live, Some(&chart));
        assert_eq!(
            (rhythm.bpm, rhythm.beat, rhythm.confidence),
            (128.0, 24.2, 0.5)
        );
        let m = music(
            &rhythm,
            Some(&chart),
            Levels::default(),
            (10.2, true),
            &mut events,
            0.0,
        );
        assert_eq!((m.beats, m.hits), (0, 0));
        let chart = ChartState {
            beat: 25.1,
            bar: 6.2,
            ..chart
        };
        let rhythm = trusted_rhythm(live, Some(&chart));
        let m = music(
            &rhythm,
            Some(&chart),
            Levels::default(),
            (10.3, true),
            &mut events,
            0.0,
        );
        assert_eq!((m.beats, m.hits), (1, 1));
    }

    /// `MAX_WALL_DT` is the wall time after which every fade of the signals is over: the slowest
    /// time constant of `decays` times `ln 510` (a fall under half a step of an 8-bit display).
    /// `WallClock::tick` does not cut a frame; `Signals::tick` takes `MAX_WALL_DT` of it for the
    /// fades and all of it for the timers; and there are only these two readers of a frame's wall
    /// time in `signals.rs` (the enumeration of the users of `dt`).
    #[test]
    fn max_wall_dt_is_the_slowest_fade_to_half_a_display_step() {
        let slowest = decays().iter().copied().fold(0.0, f64::max);
        assert!(
            (MAX_WALL_DT - slowest * 510f64.ln()).abs() < 0.01,
            "{MAX_WALL_DT}"
        );
        assert!((-MAX_WALL_DT / slowest).exp() <= 1.0 / 510.0);
        // Every time constant of the file is in the list.
        let source = include_str!("signals.rs");
        let source = source.split("#[cfg(test)]\nmod tests").next().unwrap();
        let mut constants = 0;
        for line in source.lines() {
            let Some(rest) = line
                .strip_prefix("const ")
                .or_else(|| line.strip_prefix("pub const "))
            else {
                continue;
            };
            let name = rest.split(':').next().unwrap();
            let fade = [
                "_DECAY",
                "_SMOOTH",
                "GLIDE",
                "ATTACK",
                "RELEASE",
                "NOTE_SLOW",
                "CLOCK_STEP",
            ]
            .iter()
            .any(|part| name.contains(part));
            if fade && !name.contains("TIME") {
                constants += 1;
                assert!(
                    source.contains(&format!("    {name},")),
                    "{name} is a time constant and is not in decays()"
                );
            }
        }
        assert_eq!(constants, decays().len());
        // The two classes of user of the frame's wall time.
        assert_eq!(
            source.matches("input.wall_dt").count(),
            2,
            "HitCounter and Signals read it"
        );
        assert!(source.contains("let dt = elapsed.min(MAX_WALL_DT);"));
        // The clock does not cut a frame.
        let start = Instant::now();
        let mut clock = WallClock::default();
        clock.tick(start);
        assert_eq!(clock.tick(start + Duration::from_secs(3600)), 3600.0);
        // A frame of half a minute: the timers count all of it, a fade is over.
        let mut signals = Signals::default();
        let rhythm = Rhythm::default();
        let input = |wall_dt| SignalInput {
            trusted: false,
            chart: None,
            rhythm: &rhythm,
            song_time: 0.0,
            wall_dt,
        };
        let loud = MusicValues {
            loudness: 1.0,
            ..Default::default()
        };
        let mut m = loud;
        signals.tick(&input(0.0), &mut m);
        let mut m = loud;
        signals.tick(&input(30.0), &mut m);
        assert!(m.drive > 0.99, "{}", m.drive);
    }

    /// What an `EventCounter` at 220 bpm does with a shown-time series: the frames on which it
    /// counted (with how many) and the frames on which it refused a jump (a seek).
    fn counted_and_ignored(shown: &[f64]) -> (Vec<(usize, u32)>, Vec<usize>) {
        let mut counter = EventCounter::default();
        let mut before = None;
        let (mut counted, mut ignored) = (vec![], vec![]);
        for (i, &time) in shown.iter().enumerate() {
            let beat = time * 220.0 / 60.0;
            let (n, _, _) = counter.tick(beat, 0.0, 0.0);
            if let Some(before) = before {
                let crossed = f64::floor(beat) - f64::floor(before);
                if (1.0..=EventCounter::MAX_JUMP).contains(&crossed) {
                    assert_eq!(f64::from(n), crossed, "frame {i}");
                    counted.push((i, n));
                } else {
                    assert_eq!(n, 0);
                    if crossed != 0.0 {
                        ignored.push(i);
                    }
                }
            }
            before = Some(beat);
        }
        (counted, ignored)
    }

    /// The song clock gives the counter whole crossings, a frame at a time, at any frame rate: at
    /// 220 bpm no frame of normal play crosses more than `MAX_JUMP` beats, none is swallowed, and
    /// only the two seeks (+5 s, -2 s) count nothing. On the same reports, the old clock (a share
    /// of the gap a frame) and the new one refuse the same frames (as `HIT_MAX_FRAME` does in
    /// `chart.rs`) and count the same beats, a beat on the edge of a frame at most a frame apart.
    #[test]
    fn the_song_clock_never_makes_the_counter_swallow_a_beat_but_at_a_seek() {
        use crate::chart::clock_replay::{Player, old_series};
        for fps in [20.0, 30.0, 60.0, 120.0] {
            let mut p = Player::new(fps, 0.01);
            p.play(3.0);
            p.seek(p.t + 10.0 + 5.0);
            let first = p.seek_arrival;
            p.play(2.0);
            // The music was at t + 15; now it is at t + 13: two seconds back.
            p.seek(p.t + 13.0);
            let second = p.seek_arrival;
            p.play(2.0);
            let seeks: Vec<usize> = [first, second]
                .iter()
                .map(|a| p.frames.iter().position(|f| f.t >= *a).unwrap())
                .collect();
            let new: Vec<f64> = p.frames.iter().map(|f| f.shown).collect();
            let (counted, ignored) = counted_and_ignored(&new);
            assert_eq!(ignored, seeks, "{fps} fps");
            let (old_counted, old_ignored) = counted_and_ignored(&old_series(&p.frames));
            assert_eq!(old_ignored, ignored, "{fps} fps: the old clock's refusals");
            // A beat that falls between two shown times, a hair of a frame apart in the two
            // clocks (the old one pulls a share a frame, the new one a share a second), can be
            // counted a frame earlier or later; never lost, never twice.
            assert_eq!(
                old_counted.len(),
                counted.len(),
                "{fps} fps: the beats counted"
            );
            for (old, new) in old_counted.iter().zip(&counted) {
                assert_eq!(old.1, new.1, "{fps} fps");
                assert!(
                    old.0.abs_diff(new.0) <= 1,
                    "{fps} fps: {old:?} against {new:?}"
                );
            }
        }
    }

    /// `MAX_JUMP` (`none (no truth: clock control)`: a regression test of today's value, not guard evidence). What it shows: a counter moves on by at most
    /// one or two crossings a frame at 4x speed, and a slow frame of 1 s at 220 bpm
    /// moves a beat counter by under 4; a seek moves it by tens. 8 lies strictly between. Both
    /// ends, through `EventCounter::tick`: a jump of 8 counts 8 and a jump of 9 counts nothing; a
    /// jump back counts nothing.
    #[test]
    fn max_jump_guard_bounds() {
        assert_eq!(EventCounter::MAX_JUMP, 8.0);
        let counted = |from: f64, to: f64| {
            let mut events = EventCounter::default();
            events.follow(true);
            events.tick(from, from, from);
            events.tick(to, to, to)
        };
        assert_eq!(counted(10.0, 11.0), (1, 1, 1));
        assert_eq!(counted(10.0, 18.0), (8, 8, 8), "MAX_JUMP 8");
        assert_eq!(counted(10.0, 19.0), (0, 0, 0), "MAX_JUMP 9");
        assert_eq!(counted(19.0, 10.0), (0, 0, 0), "a jump back");
    }

    /// The dev replay of the visualizer guards (`P5-PARAMS.md#guards`): every dev chart (the
    /// `eval` dump of `GUARD_CHARTS_DIR`) through `crate::chart::Chart::decode` for
    /// `MOTION_OCTAVE_MAX`, and every built-in scene parsed for `MAX_OPTIONS`. Run by hand, it
    /// writes `GUARD_OUT`:
    ///
    /// `GUARD_CHARTS_DIR=... GUARD_OUT=... cargo test --release -p visualizer --lib
    /// dev_guard_counts -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the dev charts; run by hand"]
    fn dev_guard_counts() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let dir = std::env::var("GUARD_CHARTS_DIR").expect("GUARD_CHARTS_DIR");
        let out = std::env::var("GUARD_OUT").expect("GUARD_OUT");
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| Some(e.ok()?.path()))
            .collect();
        files.sort();
        let next = AtomicUsize::new(0);
        let failed = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = files.get(i) else { break };
                        let text = std::fs::read_to_string(path).unwrap();
                        let Ok(analysis) = serde_json::from_str::<chart_analyzer::Chart>(&text)
                        else {
                            failed.fetch_add(1, Ordering::Relaxed);
                            continue;
                        };
                        let chart = crate::chart::Chart::from_analysis(analysis);
                        let decoded = crate::chart::Chart::decode(&chart.encode().unwrap());
                        assert!(decoded.is_ok(), "{}", path.display());
                    }
                });
            }
        });
        for scene in crate::builtin::scenes() {
            let _ = scene.source.plan_parts();
        }
        let counts = crate::probe::take();
        let peaks = crate::probe::take_peaks();
        let doc = serde_json::json!({
            "charts": files.len(),
            "unreadable": failed.load(Ordering::Relaxed),
            "counts": counts.iter().map(|(k, (e, t))| (k.to_string(), serde_json::json!({"executions": e, "triggers": t}))).collect::<serde_json::Map<_, _>>(),
            "peaks": peaks.iter().map(|(k, v)| (k.to_string(), serde_json::json!(v))).collect::<serde_json::Map<_, _>>(),
        });
        std::fs::write(&out, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
        println!("{doc}");
    }
}
