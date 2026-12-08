//! The tunable numbers of the analysis, in one place, so that an evaluation can sweep them.
//! `Params::default()` is what the analysis has always used, bit for bit. Every field has a row
//! in `PARAMS.md` that says where its value comes from; a test keeps the two in step.
//!
//! What is not here stays a `const` where it is used: the sample rate, the FFT sizes and hops
//! (see `front`), lengths of arrays, and everything else the shape of the data depends on.

/// A band of the spectrum an onset curve is made from: its edges (Hz) and the number of frames
/// the spectrum is compared back over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FluxBand {
    pub lo: f64,
    pub hi: f64,
    pub lag: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Params {
    // ---- front.rs
    /// Frames the harmonic median covers over time, and bins the percussive median covers over
    /// frequency. Odd.
    pub median_size: usize,
    /// `log1p(compression * amplitude)` of the spectra.
    pub compression: f32,
    /// The lowest and highest frequency (Hz) whose bins vote for a pitch class in the chroma.
    pub chroma_range: (f64, f64),
    /// Compression of a bin's power before it votes for its pitch class.
    pub chroma_compression: f32,
    /// The lowest and highest frequency (Hz) of the timbre's log-spaced bands.
    pub timbre_range: (f64, f64),
    /// Keeps the log of an empty timbre band finite.
    pub timbre_floor: f32,
    /// Keeps the log of a silent frame's loudness finite.
    pub loud_floor: f32,
    /// The onset curves of the percussive part: low, mid and high.
    pub raw_low: FluxBand,
    pub raw_mid: FluxBand,
    pub raw_high: FluxBand,
    /// The harmonic part's note onsets.
    pub raw_harmonic: FluxBand,
    /// The three whole-spectrum bands, for the beat's onset strength.
    pub band_low: FluxBand,
    pub band_mid: FluxBand,
    pub band_high: FluxBand,
    /// The width (bins) of the maximum filter over the earlier frame in the onset curves.
    pub flux_max_size: usize,
    /// The frequencies (Hz) that split the percussive energy into low (below the first), mid
    /// (from the first to the second) and high (from the third).
    pub energy_low_end: f64,
    pub energy_mid_end: f64,
    pub energy_high_start: f64,

    // ---- back.rs
    /// The width (frames) of the Gaussian that smooths each raw onset curve.
    pub odf_sigma: f64,
    /// The percentile of a curve that reads 1.
    pub scale_percentile: f64,
    /// No onset reads more than this.
    pub odf_ceiling: f64,
    /// The window (s) a band's level is measured against, for the beat's onset strength.
    pub local_seconds: f64,
    /// A band's local level is at least this fraction of its mean over the song.
    pub local_floor: f64,
    /// Pulse clarity from this much counts a little as a pulse, and fully `clarity_range` above.
    pub clarity_from: f64,
    pub clarity_range: f64,
    /// Below this pulse the song has no beats.
    pub min_pulse: f64,
    /// The percentile of the windows' pulse that is the song's.
    pub pulse_percentile: f64,
    /// A step of more than this many periods between beats has a beat missing.
    pub skipped_beat: f64,
    /// How many beats the half-beat check compares, either side.
    pub half_beat_span: usize,
    /// The half-beat check needs more than this many beats.
    pub half_beat_min: usize,
    /// How many beats the tempo is read over.
    pub bpm_span: usize,
    /// Kick and snare strength are read within this many frames of a beat.
    pub near_frames: usize,
    /// Meter and downbeats need more beats than this.
    pub meter_min_beats: usize,
    /// The meters tried, with their priors.
    pub meters: Vec<(usize, f64)>,
    /// What each feature says about a downbeat: harmony change, kick, snare, loudness rise.
    pub downbeat_weights: [f64; 4],
    /// How far the best meter and downbeat phase must lead the next to be sure.
    pub meter_margin: f64,
    /// A beat's strength reads 1 at this much onset strength.
    pub strength_full: f64,
    /// The width (s) of the Gaussian that smooths the percussive and harmonic energy.
    pub percussive_sigma: f64,
    /// The brightness curve spans these percentiles of the moments with sound.
    pub bright_low_percentile: f64,
    pub bright_high_percentile: f64,
    /// The loudness (0 to 1) above which a moment has sound, for the brightness curve.
    pub bright_sound: f32,
    /// The loudness curve spans the floor to the top percentile of the song, at most
    /// `loud_range_db` dB.
    pub loud_top_percentile: f64,
    pub loud_floor_percentile: f64,
    pub loud_range_db: f64,

    // ---- tempo.rs
    /// The multiples of a lag its autocorrelation is scored together with, and their weights.
    pub multiples: Vec<(f64, f64)>,
    pub min_bpm: f64,
    pub max_bpm: f64,
    /// The tempo prior's centre (bpm). When a tempo and its double fit about as well, the one
    /// nearer this wins; it sits above 120 so that the faster reading wins.
    pub prior_bpm: f64,
    /// The tempo windows' length and step (s).
    pub tempo_win: f64,
    pub tempo_step: f64,
    /// The perceived speed is measured over `feel_win` seconds every `feel_step` seconds.
    pub feel_win: f64,
    pub feel_step: f64,
    /// The modulation frequencies (Hz) `feel` looks at.
    pub feel_band: (f64, f64),
    /// Music that sounds at least this fast (Hz, see `feel`) is read at the double of a tempo
    /// below `fast_below` bpm: 105 bpm hardcore sounds like 210.
    pub feel_fast: f64,
    pub fast_below: f64,
    /// The double's tempo has to be this close (as a ratio, from 2) to count.
    pub double_tolerance: f64,
    /// What changing the tempo costs from one window to the next (a second apart), per octave
    /// squared.
    pub tempo_change: f64,
    /// The width (octaves) of the window around the song's tempo the path may wander in.
    pub anchor_width: f64,
    /// The least evidence per lag: the log of anything weaker is the same.
    pub evidence_floor: f64,
    /// The cost per squared log of the ratio of a beat interval to the period.
    pub beat_tightness: f64,

    // ---- sections.rs
    /// The loudness's weight against the chroma's and timbre's.
    pub loud_weight: f64,
    /// The self-similarity is compared this many seconds either side of a point, at least
    /// `min_kernel` units.
    pub compare_seconds: f64,
    pub min_kernel: usize,
    /// Sections are at least this long (s), at least `min_section_units` units.
    pub section_seconds: f64,
    pub min_section_units: usize,
    /// A novelty peak counts from this height.
    pub section_threshold: f64,
    /// There are at most this many seconds of song per section.
    pub seconds_per_section: f64,
    /// The downbeat snapping needs the meter at least this sure.
    pub snap_confidence: f64,
    /// Without a beat the units are this long (s).
    pub half_second: f64,
    /// A section is the same as an earlier one from this cosine similarity.
    pub same_section: f64,
    /// The phrase starts' unit (s), kernel half-width (units), peak radius (units) and height,
    /// and the loudness below which a peak is silence.
    pub phrase_unit: f64,
    pub phrase_kernel: usize,
    pub phrase_radius: usize,
    pub phrase_threshold: f64,
    pub phrase_min_loudness: f64,

    // ---- streams.rs
    /// The gaps (s) the peaks of the low, mid, high and harmonic streams are the highest within.
    pub pick_gaps: [f64; 4],
    /// A peak is at least `pick_delta` above the mean of the curve around it (`pick_average`
    /// seconds either side) and at least `pick_floor` high.
    pub pick_delta: f32,
    pub pick_average: f64,
    pub pick_floor: f32,
    /// How long (s) a lead has to last to stand on its own.
    pub min_lead: f64,
    /// The lead is looked at every this many seconds.
    pub lead_step: f64,
    /// Width (s) of the Gaussian that smooths the events into how busy a stream is.
    pub busy_sigma: f64,
    /// The percentile of a stream's busyness that reads 1, and the most it reads.
    pub busy_percentile: f64,
    pub busy_ceiling: f64,
    /// Smoothing (s) of a stream's share of the sound, and how far it is made flat.
    pub share_sigma: f64,
    pub share_power: f32,
    /// A stream's salience is its busyness times `share_base` plus its share of the sound.
    pub share_base: f32,
    /// Below this loudness nothing leads, and below this salience nor does a stream.
    pub silence: f64,
    pub min_salience: f64,
    /// A stream takes the lead when it is this much more salient, so many steps in a row.
    pub takeover_ratio: f64,
    pub takeover_steps: usize,
    /// What counts as sound when a stream's busiest moments are looked for.
    pub lead_sound: f64,
}

impl Default for Params {
    fn default() -> Self {
        let flux = |lo, hi, lag| FluxBand { lo, hi, lag };
        Params {
            median_size: 17,
            compression: 1000.0,
            chroma_range: (80.0, 5000.0),
            chroma_compression: 100.0,
            timbre_range: (60.0, 10000.0),
            timbre_floor: 1e-8,
            loud_floor: 1e-10,
            raw_low: flux(30.0, 160.0, 2),
            raw_mid: flux(160.0, 4000.0, 2),
            raw_high: flux(5000.0, 11000.0, 2),
            raw_harmonic: flux(250.0, 5000.0, 4),
            band_low: flux(30.0, 160.0, 2),
            band_mid: flux(160.0, 4000.0, 2),
            band_high: flux(5000.0, 11000.0, 2),
            flux_max_size: 3,
            energy_low_end: 160.0,
            energy_mid_end: 4000.0,
            energy_high_start: 5000.0,

            odf_sigma: 1.0,
            scale_percentile: 98.0,
            odf_ceiling: 1.5,
            local_seconds: 3.0,
            local_floor: 0.1,
            clarity_from: 0.1,
            clarity_range: 0.25,
            min_pulse: 0.3,
            pulse_percentile: 75.0,
            skipped_beat: 1.5,
            half_beat_span: 16,
            half_beat_min: 8,
            bpm_span: 16,
            near_frames: 3,
            meter_min_beats: 16,
            meters: vec![(4, 1.0), (3, 0.8)],
            downbeat_weights: [1.0, 0.7, -0.7, 0.3],
            meter_margin: 0.6,
            strength_full: 3.0,
            percussive_sigma: 0.1,
            bright_low_percentile: 5.0,
            bright_high_percentile: 95.0,
            bright_sound: 0.1,
            loud_top_percentile: 99.0,
            loud_floor_percentile: 5.0,
            loud_range_db: 40.0,

            multiples: vec![(0.5, 0.5), (1.0, 1.0), (2.0, 1.0), (3.0, 1.0), (4.0, 1.0)],
            min_bpm: 50.0,
            max_bpm: 220.0,
            prior_bpm: 140.0,
            tempo_win: 8.0,
            tempo_step: 1.0,
            feel_win: 8.0,
            feel_step: 2.0,
            feel_band: (0.5, 12.0),
            feel_fast: 5.8,
            fast_below: 108.0,
            double_tolerance: 0.1,
            tempo_change: 30.0,
            anchor_width: 0.75,
            evidence_floor: 1e-3,
            beat_tightness: 100.0,

            loud_weight: 2.0,
            compare_seconds: 10.0,
            min_kernel: 4,
            section_seconds: 8.0,
            min_section_units: 2,
            section_threshold: 0.2,
            seconds_per_section: 12.0,
            snap_confidence: 0.3,
            half_second: 0.5,
            same_section: 0.75,
            phrase_unit: 0.25,
            phrase_kernel: 8,
            phrase_radius: 6,
            phrase_threshold: 0.3,
            phrase_min_loudness: 0.05,

            pick_gaps: [0.06, 0.06, 0.04, 0.1],
            pick_delta: 0.12,
            pick_average: 0.25,
            pick_floor: 0.2,
            min_lead: 1.5,
            lead_step: 0.25,
            busy_sigma: 0.7,
            busy_percentile: 95.0,
            busy_ceiling: 1.5,
            share_sigma: 1.0,
            share_power: 0.3,
            share_base: 0.3,
            silence: 0.05,
            min_salience: 0.15,
            takeover_ratio: 1.3,
            takeover_steps: 4,
            lead_sound: 0.1,
        }
    }
}
