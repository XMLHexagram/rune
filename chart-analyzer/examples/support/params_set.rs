//! `--set name=value` and `--sweep name=v1,v2,...` for `eval`: sets a field of `Params` by its name.
//!
//! A value is numbers separated by `:` (`median_size=21`, `chroma_range=80:5000`,
//! `raw_low=30:160:2` for a band's low edge, high edge and lag, `pick_gaps=0.06:0.06:0.04:0.1`,
//! `meters=3:1.0:4:1.0` for pairs); in a sweep the values are separated by `,`. An unknown name
//! or a value of the wrong shape is an error. The list of fields below is checked against
//! `Params` by `tests/eval_params.rs`: a field added to `Params` has to be added here.
#![allow(dead_code)]

use anyhow::{Context, Result, bail};
use chart_analyzer::Params;
use chart_analyzer::params::FluxBand;

fn nums(v: &str) -> Result<Vec<f64>> {
    v.split(':')
        .map(|n| {
            n.trim()
                .parse::<f64>()
                .with_context(|| format!("{n:?} is not a number"))
        })
        .collect()
}

trait Parse: Sized {
    fn parse(v: &str) -> Result<Self>;
}

fn exactly<const N: usize>(v: &str) -> Result<[f64; N]> {
    let n = nums(v)?;
    <[f64; N]>::try_from(n.as_slice())
        .map_err(|_| anyhow::anyhow!("expected {N} numbers, got {}", n.len()))
}

impl Parse for f64 {
    fn parse(v: &str) -> Result<Self> {
        Ok(exactly::<1>(v)?[0])
    }
}

impl Parse for bool {
    fn parse(v: &str) -> Result<Self> {
        match v.trim() {
            "true" | "1" => Ok(true),
            "false" | "0" => Ok(false),
            other => bail!("{other:?} is not true or false"),
        }
    }
}

impl Parse for f32 {
    fn parse(v: &str) -> Result<Self> {
        Ok(exactly::<1>(v)?[0] as f32)
    }
}

impl Parse for usize {
    fn parse(v: &str) -> Result<Self> {
        let x = exactly::<1>(v)?[0];
        if x < 0.0 || x.fract() != 0.0 {
            bail!("{v} is not a whole number");
        }
        Ok(x as usize)
    }
}

impl Parse for (f64, f64) {
    fn parse(v: &str) -> Result<Self> {
        let [a, b] = exactly::<2>(v)?;
        Ok((a, b))
    }
}

impl Parse for FluxBand {
    fn parse(v: &str) -> Result<Self> {
        let [lo, hi, lag] = exactly::<3>(v)?;
        if lag < 0.0 || lag.fract() != 0.0 {
            bail!("the lag {lag} is not a whole number");
        }
        Ok(FluxBand {
            lo,
            hi,
            lag: lag as usize,
        })
    }
}

impl Parse for [f64; 4] {
    fn parse(v: &str) -> Result<Self> {
        exactly::<4>(v)
    }
}

impl Parse for Vec<(f64, f64)> {
    fn parse(v: &str) -> Result<Self> {
        let n = nums(v)?;
        if n.is_empty() || n.len() % 2 != 0 {
            bail!("expected pairs of numbers, got {}", n.len());
        }
        Ok(n.chunks(2).map(|c| (c[0], c[1])).collect())
    }
}

impl Parse for Vec<(usize, f64)> {
    fn parse(v: &str) -> Result<Self> {
        let n = nums(v)?;
        if n.is_empty() || n.len() % 2 != 0 {
            bail!("expected pairs of numbers, got {}", n.len());
        }
        n.chunks(2)
            .map(|c| {
                if c[0] < 0.0 || c[0].fract() != 0.0 {
                    bail!("{} is not a whole number", c[0]);
                }
                Ok((c[0] as usize, c[1]))
            })
            .collect()
    }
}

macro_rules! fields {
    ($($name:ident: $ty:ty,)*) => {
        /// The names of the fields of `Params`.
        pub const NAMES: &[&str] = &[$(stringify!($name)),*];

        /// Sets the field `name` of `p` to `value`.
        pub fn set(p: &mut Params, name: &str, value: &str) -> Result<()> {
            if chart_analyzer::sweep::NAMES.contains(&name) {
                return set_literal(name, value);
            }
            match name {
                $(stringify!($name) => {
                    p.$name = <$ty as Parse>::parse(value)
                        .with_context(|| format!("{name}={value}"))?;
                })*
                _ => bail!("unknown parameter {name:?} (see `PARAMS.md` for the names)"),
            }
            Ok(())
        }
    };
}

fields! {
    median_size: usize,
    median_bins: usize,
    compression: f32,
    chroma_range: (f64, f64),
    chroma_compression: f32,
    timbre_range: (f64, f64),
    timbre_floor: f32,
    loud_floor: f32,
    raw_low: FluxBand,
    raw_mid: FluxBand,
    raw_high: FluxBand,
    raw_harmonic: FluxBand,
    band_low: FluxBand,
    band_mid: FluxBand,
    band_high: FluxBand,
    flux_max_size: usize,
    energy_low_end: f64,
    energy_mid_end: f64,
    energy_high_start: f64,
    odf_sigma: f64,
    scale_percentile: f64,
    odf_ceiling: f64,
    local_seconds: f64,
    local_floor: f64,
    clarity_from: f64,
    clarity_range: f64,
    min_pulse: f64,
    pulse_percentile: f64,
    skipped_beat: f64,
    half_beat_span: usize,
    half_beat_min: usize,
    bpm_span: usize,
    near_frames: usize,
    meter_min_beats: usize,
    meters: Vec<(usize, f64)>,
    downbeat_weights: [f64; 4],
    meter_margin: f64,
    strength_full: f64,
    percussive_sigma: f64,
    bright_low_percentile: f64,
    bright_high_percentile: f64,
    bright_sound: f32,
    loud_top_percentile: f64,
    loud_floor_percentile: f64,
    loud_range_db: f64,
    drum_a: f64,
    drum_b: f64,
    drum_stream: usize,
    drum_window: f64,
    drum_merge: f64,
    multiples: Vec<(f64, f64)>,
    min_bpm: f64,
    max_bpm: f64,
    prior_bpm: f64,
    tempo_win: f64,
    tempo_step: f64,
    feel_win: f64,
    feel_step: f64,
    feel_band: (f64, f64),
    feel_fast: f64,
    fast_below: f64,
    double_tolerance: f64,
    tempo_change: f64,
    anchor_width: f64,
    evidence_floor: f64,
    beat_tightness: f64,
    loud_weight: f64,
    compare_seconds: f64,
    min_kernel: usize,
    section_seconds: f64,
    min_section_units: usize,
    section_threshold: f64,
    seconds_per_section: f64,
    snap_confidence: f64,
    half_second: f64,
    same_section: f64,
    phrase_unit: f64,
    phrase_kernel: usize,
    phrase_radius: usize,
    phrase_threshold: f64,
    phrase_min_loudness: f64,
    pick_gaps: [f64; 4],
    pick_delta: f32,
    pick_average: f64,
    pick_floor: f32,
    min_lead: f64,
    lead_step: f64,
    busy_sigma: f64,
    busy_percentile: f64,
    busy_ceiling: f64,
    share_sigma: f64,
    share_power: f32,
    share_base: f32,
    silence: f64,
    min_salience: f64,
    takeover_ratio: f64,
    takeover_steps: usize,
    lead_sound: f64,
    pitch_silence_db: f64,
    pitch_inband_min_share: f64,
    anticipation_window_s: f64,
    anticipation_min_rise: f64,
    anticipation_high_energy: f64,
    enable_odd_meter: bool,
    odd_support_ratio: f64,
    odd_margin: f64,
    odd_min_contrast: f64,
    odd_switch_penalty: f64,
    odd_triplet_acf_ratio: f64,
    odd_triplet_margin: f64,
    prior_min_conf: f64,
    drum_clear_upper: f64,
    prior_w_drum_presence: f64,
    prior_w_acoustic_solo: f64,
    prior_w_instrumental: f64,
    prior_drum_atten_max: f64,
    drum_w_min_ambig: f64,
    prior_tempo_tie_delta: f64,
    prior_tempo_alpha: f64,
    prior_tempo_max_shift_oct: f64,
    prior_tempo_sigma_oct: f64,
    prior_beatless_atten: f64,
}

/// The four inline literals of `tempo.rs` (`chart_analyzer::sweep`) are swept by name like a field: a
/// process-wide override that [`reset_literals`] clears. Only a build with the cargo feature
/// `sweep-literals` has them; any other refuses the name.
#[cfg(feature = "sweep-literals")]
fn set_literal(name: &str, value: &str) -> Result<()> {
    let v = <f64 as Parse>::parse(value).with_context(|| format!("{name}={value}"))?;
    chart_analyzer::sweep::set(name, Some(v)).map_err(anyhow::Error::msg)
}

#[cfg(not(feature = "sweep-literals"))]
fn set_literal(name: &str, _value: &str) -> Result<()> {
    bail!("{name} is an inline literal: build eval with --features sweep-literals")
}

/// Clears every inline-literal override (between the points of a sweep), then sets again those that
/// `--set` names.
pub fn reset_literals(sets: &[String]) -> Result<()> {
    #[cfg(feature = "sweep-literals")]
    for name in chart_analyzer::sweep::NAMES {
        chart_analyzer::sweep::set(name, None).map_err(anyhow::Error::msg)?;
    }
    for s in sets {
        let (n, v) = split_assignment(s)?;
        if chart_analyzer::sweep::NAMES.contains(&n) {
            set_literal(n, v)?;
        }
    }
    Ok(())
}

/// `name=value` split at the first `=`.
pub fn split_assignment(a: &str) -> Result<(&str, &str)> {
    a.split_once('=')
        .with_context(|| format!("{a:?} is not name=value"))
}

/// `Params` with all the `--set name=value` applied to the defaults.
pub fn with_sets(sets: &[String]) -> Result<Params> {
    let mut p = Params::default();
    for s in sets {
        let (n, v) = split_assignment(s)?;
        set(&mut p, n, v)?;
    }
    Ok(p)
}

/// A name safe for a folder: `chroma_range=80:5000` is `chroma_range=80_5000`.
pub fn folder_name(name: &str, value: &str) -> String {
    format!("{name}={}", value.replace(':', "_"))
}
