# P5-PARAMS: the Phase 5 record of the `none` rows of `chart-analyzer`

The record that the `evidence` of a row of `P5_MIGRATION` (`tests/ledger.rs`) points to. phase5-design.md (TASK-4.39 Phase 5, v2), section numbers below refer to it.
At Phase 5a this file is a skeleton: each section says what later fills it, and
`tests/ledger.rs` checks that an anchor named as evidence is a heading with text under it. The
only section with data at 5a is `#audit`.

Order of the groups: they run in data-flow order (design 5.1.8), not in numeric order: G1, G6, G2,
G4, G5, G3, G7, G8, G9, G10, G11. No group is revisited.

## Guards

Phase 5b-2 (design 3.2). The three constants of `decode` that are guards meet the four conditions of G2:
a domain interval, a unit test that pins both ends, a test through the real consumer (`decode_source_with`
on crafted files) and the counts of a dev replay.

How the counts are made (`probe.rs` test `dev_guard_counts`, run by hand on the 864 dev tracks of the
`eval` dump `/Volumes/SSD2T2/tmp/viz-arch/p5a-base/none/eval/charts`, which names the audio files; the
raw result is `/Volumes/SSD2T2/tmp/viz-arch/p5b-work/guards/analyzer.json`): every track goes through the
real `decode`, then `front` and `curves::harmonic_change`. A `#[cfg(test)]` probe (`src/probe.rs`) sits
before each comparison and counts how often it ran (executions) and how often it took the guard branch
(triggers); the production build has none of it.

| constant | value | domain interval | unit and consumer tests | dev executions | dev triggers |
|---|---|---|---|---|---|
| `MIN_SAMPLE_RATE` | 1000 Hz | normal input is 8 kHz or more (the lowest rate of ITU-T G.711 telephony, which is what a speech file may be); a rate under 1 kHz would put the 256-tap sinc filter at a ratio of more than 22 to 1. 1000 lies strictly inside the gap | `min_sample_rate_is_pinned_at_both_ends` (`Resampler::new` at 999 and 1000 Hz), `min_sample_rate_guard_bounds` (a 999 Hz and a 1000 Hz WAV through `decode_source_with`) | 864 (one resampler per track) | 0 |
| `MAX_SAMPLE_MAGNITUDE` | 1.0e12 | normal input is within a few times full scale: the largest absolute sample of the decoded packets (before resampling, the samples the guard compares) of the 864 dev tracks is 1.0 (full scale; raw `/Volumes/SSD2T2/tmp/viz-arch/p5b-work/guards/analyzer-r2.json`, `peaks`); the 1.197 of the resampled PCM is the overshoot of the resampler, which the guard does not see; the square of a sample over about 1.8e19 leaves the `f32` range. 1e12 lies strictly inside | `max_sample_magnitude_guard_bounds` (a float WAV with a sample of 10, 1e11 decoded; 1.1e12 and -1.1e12 refused), through `decode_source_with` | 1,218,755 (packets) | 0 |
| `MAX_CONSECUTIVE_DECODE_ERRORS` | 16 | normal input loses no packet or one to three (the bit reservoir of Layer III needs the frame before it, so a stream that is cut loses a few at its start); a damaged file that has lost 17 in a row has no music in that part. 16 lies strictly inside | `max_consecutive_decode_errors_guard_bounds` (a real Layer III stream, `tests/data/guard_base.mp3`, with 1, 16 and 17 corrupt frames in a row and 16 and 16 apart: the 17th is refused, a good packet resets the count), through `decode_source_with` | 0 executions (the comparison runs after a packet fails to decode, and none of the 864 dev tracks had one) | 0 (no execution) |

`tests/data/guard_base.mp3` (3,344 bytes, sha256 `2b0a9e2840370c17731f1630c174ff4eedd5810b466f05d76af3ce89d6931718`, MPEG-2 Layer III, 22,050 Hz mono, 16 kbps, about 1.6 s) is a synthetic file with no third-party content: a 440 Hz sine. It is made, and the same bytes come out of it again (checked 2026-12-14), by `ffmpeg -f lavfi -i "sine=frequency=440:duration=1.6" -ar 22050 -ac 1 -c:a libmp3lame -b:a 16k -write_xing 0 -id3v2_version 0 guard_base.mp3` (ffmpeg 9.0.2 with libmp3lame 4.0, no Xing or ID3 tag). `max_consecutive_decode_errors_guard_bounds` only needs a stream that decodes whole and whose frame headers it can parse to overwrite the data of chosen frames, so the encoder does not matter beyond that; a rebuild with another ffmpeg may give other bytes, which the test accepts as long as the file is a Layer III stream of at least 40 frames.

`EPS` and `EPS32` are `C (contract: compat_v1)` only and carry no guard claim (design 3.2).

### The inline `HCDF silence guard` falls back to residual

It was a candidate for `C (guard: ...)` through `curves::harmonic_change` (design 4.2), with the rule that a
perturbation run of ten times and a tenth of `EPS32` decides: if the charts change, the row is residual. They do
(dev replay, `analyzer.json`):

- executions: the guard ran for 848,757 coarse chroma frames; triggers: 7,899 (0.93 %), the silent heads and
  tails of the dev songs, so the count is the real one and not assumed 0;
- the largest chroma norm under `EPS32` is 1.1e-20 and the smallest at or above it is 1.6e-9: a gap of eleven
  decades with `EPS32` (1e-9) close to its upper edge;
- a tenth of `EPS32` changes the decision of no frame (none has a norm in [1e-10, 1e-9));
- ten times `EPS32` changes the decision of 34 frames (norms in [1e-9, 1e-8)), and the curve of 29 of the 864
  tracks, rounded to the three decimals a chart keeps, is not the same.

So what counts as silence for this curve changes the chart, and the row is `none (no truth: silence)`. The unit
and consumer test `hcdf_silence_guard_bounds` stays as a record of the two ends.

## E-trace

The criterion of design 3.4: every consumer of the value only shapes something already decided (an easing or decay, a display floor or range, a mapping from a measured level to a visual pace or intensity). It fails when a consumer decides whether, or when, an onset, hit, note, impact, silence, beat, lock or section is emitted, or sets the song time used for lookups.

How the trace was made. For each field: every read of it in `src/` of `chart-analyzer`, `visualizer`, `database` and `hub`; the curve or number it ends in; and every reader of that curve in the analysis (`bundle.rs`, `back.rs`) and in the player (`chart.rs`, `scene/inputs.rs`, the sources of `bind/sources.rs`, the 11 shipped `scene.toml` files and `runtime.toml`). Result: 4 rows pass, none fails. The four fields feed two curves only, `curves.percussive` and `curves.brightness`:

- `curves.percussive` is made by `percussive_curve` (`back.rs:568-584`), written at `back.rs:786` and `bundle.rs:393`; the player reads it as `ChartState.percussive` (`visualizer/src/chart.rs:1074`) and `MusicValues.percussive` (`scene/inputs.rs:383`). No source of `bind/sources.rs`, no bind of `runtime.toml` and no shipped scene binds `percussive`.
- `curves.brightness` is made by `brightness_curve` (`back.rs:587-606`), written at `back.rs:785`; besides the curve itself only `section_stats` reads it (`bundle.rs:273`, `avg_brightness`), and nothing reads `avg_brightness` (`visualizer/src/chart.rs` and `scene/inputs.rs` only clear or truncate `section_stats`). The player reads the curve as `ChartState.brightness` (`visualizer/src/chart.rs:1073`) and `MusicValues.brightness` (`scene/inputs.rs:382`). No shipped scene or `runtime.toml` bind reads `brightness`.

Neither curve is an input of the beat, tempo, meter, section, stream, lead or loudness code: `back.rs` builds them after those results are fixed, from `f.energy_p`, `f.energy_h`, `f.cent` and `r.loud01`.

| row | value | consumers | what they decide | verdict |
|---|---|---|---|---|
| `Params::percussive_sigma` | 0.1 s | `percussive_curve` (`back.rs:570`), the smoothing of `energy_p` and `energy_h` before their share is taken | the shape of `curves.percussive` only (a share of the sound, 0 to 1). Not read by the analysis and not bound by a shipped scene | passes |
| `Params::bright_low_percentile` | 5 | `brightness_curve` (`back.rs:599`), the low end of the centroid range | the scale of `curves.brightness` and the `avg_brightness` of each section (read by nothing) | passes |
| `Params::bright_high_percentile` | 95 | `brightness_curve` (`back.rs:600`), the high end of the same range | as `bright_low_percentile` | passes |
| `Params::bright_sound` | 0.1 | `brightness_curve` (`back.rs:592`): the frames whose loudness is above it make the range | which frames set the range of `curves.brightness`, not whether a sound or a silence is emitted: the curve has a value in every frame whether it set the range or not | passes |

The invariance replay. Each field was swept to half and twice its value (`percussive_sigma` 0.05 and 0.2, `bright_low_percentile` 2.5 and 10, `bright_sound` 0.05 and 0.2); `bright_high_percentile` is a percentile, which cannot be doubled (190 is not one), so it was swept to 90 and 97.5 instead (5 points down, 2.5 points up) on the 838 dev tracks with `eval --sweep --charts-in-run`, and every chart was compared with the chart of the default run after taking out `analysis_seconds` and the curve the field feeds (`curves.percussive`, or `curves.brightness`): **838 of 838 charts are identical in every other field (beats, tempo, meter, sections, streams, lead, the other curves), for all eight runs**. The curve itself changed in 838 charts for every run but `bright_sound` (771 at 0.05, 828 at 0.2), so the values do reach the curves and nothing else.


## Residual

Phase 5b rewrites every row that no data and no trace can move as `none (<reason>)`: its destination in `P5_MIGRATION` is `keep-none(<reason>)`, and the class cell of `PARAMS.md` says the same reason. The note of each row says which data, or which decision, would lift it, and the table below groups the rows by reason. Rows still `keep-none("pending")` are the class D candidates of 5c and 5d (and the rows of the other crate's `Dc` list), which wait for their sweeps.

| reason | rows | what would lift them |
|---|---|---|
| no truth: beat strength | 1: `Params::strength_full` | A truth for how strong each beat is (annotated beat accents) would lift it; it also fails the display trace, because `ChartEvent::beat_is_silent` thresholds the strength at 0.02. |
| no truth: lead stream | 12: `Params::busy_sigma`, `Params::busy_percentile`, `Params::busy_ceiling`, `Params::share_sigma`, `Params::share_power`, `Params::share_base`, `Params::lead_sound`, `Params::min_salience`, `Params::min_lead`, `Params::lead_step`, `Params::takeover_ratio`, `Params::takeover_steps` | Lifted by annotations of which stream leads each passage, so that a lead decision could be scored. |
| no truth: silence | 5: `Params::loud_top_percentile`, `Params::loud_floor_percentile`, `Params::loud_range_db`, `Params::silence`, `HCDF silence guard` | Lifted by licensed audio with annotated silent spans and fades, so that a silence decision could be scored. |
| no truth: drum onsets | 8: `Params::odf_sigma`, `Params::scale_percentile`, `Params::odf_ceiling`, `Params::pick_gaps`, `Params::pick_delta`, `Params::pick_average`, `Params::pick_floor`, `pick minimum average window` | Lifted by licensed drum-onset annotations (the O4 data), which would also allow a class D sweep. |
| no truth: sections | 16: `Params::loud_weight`, `Params::compare_seconds`, `Params::min_kernel`, `Params::section_seconds`, `Params::min_section_units`, `Params::section_threshold`, `Params::seconds_per_section`, `Params::snap_confidence`, `Params::half_second`, `Params::same_section`, `Params::phrase_unit`, `Params::phrase_kernel`, `Params::phrase_radius`, `Params::phrase_threshold`, `Params::phrase_min_loudness`, `section smoothing` | Lifted by licensed structure annotations (the O4 data) for the section groups. |

Total: 42 rows.

`strength_full` also fails the display trace of `#e-trace`: `visualizer/src/chart.rs:493-494` (`ChartEvent::beat_is_silent`, `< 0.02`) thresholds `Beat.strength` in `Aquarium` and `Endless Subway`, so the value decides whether a beat is dropped.

`HCDF silence guard` is the guard that `#guards` could not keep: its perturbation run changes charts, so it stays residual (the subsection of `#guards`).

## Front sensitivity

Information only: no value of the code changed. Each row sets one frozen front field of `Params` to the value shown (`eval --sweep`, all other fields at the default), on the dev tracks of `split.json` (the corpus left out: 838 tracks, Ballroom, GTZAN, ASAP, SMD), and records the change of six numbers against the default run. The 888-track test split was not run.

The six numbers: `beat_f`, `acc1` (tempo accuracy 1) and `down_f` (downbeat F) are the means of the tracks that have them (`*all`); `meter_acc` is the share of Ballroom tracks whose meter is the one of their dance style (3 for Waltz and Viennese Waltz, 4 for the others); `drum_auc` is the AUC of `drum_measure` between the tracks tagged with and without drums (the owner rulings applied); `smd_note_f` is the union-stream onset F over the SMD tracks (the live note F of `select`, `chart_note_f`, is not computed here). The change is the sweep value minus the default run: default `beat_f` 0.7393, `acc1` 0.6396, `down_f` 0.4708, `meter_acc` 0.8551, `drum_auc` 0.9719, `smd_note_f` 0.8757. A change counts as a move when it is at least 0.005 (0.01 for `smd_note_f`). These are the thresholds of this table, chosen to describe the size of a change: for `beat_f`, `acc1`, `down_f` and `meter_acc` they are the equivalence margin δ of `select.rs` (`delta_for`, 0.005), but `drum_auc` and `smd_note_f` are not objectives of `select.rs` (it has `chart_note_f`, not `smd_note_f`, with δ 0.01) and have no δ, so for them the thresholds are descriptive only. The resolution of `meter_acc` is 1/352 ≈ 0.0028 (352 Ballroom dev tracks: the default 0.8551 is 301 of 352), so a threshold of 0.005 is two tracks. This is a size threshold, not a significance test, because the intervals of the paired differences were not made. The runs are of the `eval-sens` binary built at `0d7ce8d97` (the commit of the 5b-1 sources, before any change of R2: the front code is the same as `377e8dfa1`'s); the raw sweep output of each field is under `/Volumes/SSD2T2/tmp/viz-arch/p5b-work/sens/` (one folder and `.log` per field, `base/` for the default run) and `/Volumes/SSD2T2/tmp/viz-arch/p5b-work/sens.out`.

`chg` is the number of the 838 charts whose bytes differ from the default run (`chart_fnv`): a field can change many charts and no number here, because the curves it feeds (loudness, brightness, band energy) are not among the six.

| field | default | sweep value | chg | Δ beat_f | Δ acc1 | Δ down_f | Δ meter_acc | Δ drum_auc | Δ smd_note_f | moves |
|---|---|---|---|---|---|---|---|---|---|---|
| `median_size` | `17` | `13` | 838 | +0.0003 | +0.0025 | +0.0021 | -0.0057 | -0.0018 | +0.0036 | -meter_acc |
| `median_size` | `17` | `21` | 838 | -0.0015 | +0.0000 | -0.0041 | -0.0085 | +0.0010 | -0.0026 | -meter_acc |
| `median_size` | `17` | `31` | 838 | -0.0035 | +0.0000 | -0.0039 | +0.0057 | +0.0025 | -0.0074 | +meter_acc |
| `median_bins` | `17` | `13` | 838 | -0.0013 | -0.0012 | +0.0011 | -0.0085 | +0.0022 | -0.0023 | -meter_acc |
| `median_bins` | `17` | `21` | 838 | -0.0008 | +0.0049 | -0.0038 | -0.0028 | -0.0023 | +0.0004 | none |
| `median_bins` | `17` | `31` | 838 | +0.0019 | +0.0049 | +0.0039 | +0.0000 | -0.0013 | +0.0016 | none |
| `compression` | `1000` | `2000` | 838 | -0.0056 | -0.0062 | -0.0028 | -0.0114 | -0.0007 | +0.0039 | -beat_f -acc1 -meter_acc |
| `compression` | `1000` | `500` | 838 | +0.0054 | +0.0098 | +0.0153 | +0.0000 | +0.0003 | -0.0041 | +beat_f +acc1 +down_f |
| `chroma_compression` | `100` | `200` | 838 | +0.0000 | +0.0000 | +0.0053 | +0.0000 | +0.0000 | -0.0000 | +down_f |
| `chroma_compression` | `100` | `50` | 838 | +0.0000 | +0.0000 | +0.0043 | +0.0000 | +0.0000 | +0.0000 | none |
| `chroma_range` | `80:5000` | `100:4000` | 838 | +0.0000 | +0.0000 | +0.0145 | -0.0057 | +0.0000 | +0.0000 | +down_f -meter_acc |
| `chroma_range` | `80:5000` | `64:6250` | 838 | +0.0000 | +0.0000 | -0.0080 | -0.0028 | +0.0000 | -0.0000 | -down_f |
| `timbre_range` | `60:10000` | `48:11000` | 838 | +0.0000 | +0.0000 | -0.0000 | +0.0000 | +0.0000 | +0.0000 | none |
| `timbre_range` | `60:10000` | `75:8000` | 838 | +0.0000 | +0.0000 | -0.0000 | +0.0000 | +0.0000 | +0.0000 | none |
| `timbre_floor` | `1e-8` | `1e-7` | 654 | +0.0000 | +0.0000 | -0.0000 | +0.0000 | +0.0000 | +0.0000 | none |
| `timbre_floor` | `1e-8` | `1e-9` | 442 | +0.0000 | +0.0000 | -0.0000 | +0.0000 | +0.0000 | +0.0000 | none |
| `loud_floor` | `1e-10` | `1e-11` | 16 | +0.0000 | +0.0000 | -0.0000 | +0.0000 | +0.0000 | +0.0000 | none |
| `loud_floor` | `1e-10` | `1e-9` | 68 | +0.0000 | +0.0000 | -0.0000 | +0.0000 | +0.0000 | +0.0000 | none |
| `flux_max_size` | `3` | `1` | 838 | +0.0072 | -0.0123 | +0.0164 | +0.0114 | -0.0021 | +0.0078 | +beat_f +down_f +meter_acc -acc1 |
| `flux_max_size` | `3` | `5` | 838 | -0.0061 | -0.0037 | -0.0019 | -0.0142 | -0.0003 | -0.0117 | -beat_f -meter_acc -smd_note_f |
| `energy_low_end` | `160` | `120` | 203 | +0.0004 | +0.0012 | +0.0004 | +0.0000 | -0.0021 | -0.0000 | none |
| `energy_low_end` | `160` | `200` | 288 | +0.0000 | +0.0000 | -0.0000 | +0.0000 | -0.0020 | -0.0000 | none |
| `energy_mid_end` | `4000` | `3200` | 72 | +0.0004 | +0.0012 | +0.0004 | +0.0000 | -0.0014 | -0.0000 | none |
| `energy_mid_end` | `4000` | `4800` | 57 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | +0.0006 | +0.0000 | none |
| `energy_high_start` | `5000` | `4200` | 40 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | -0.0000 | none |
| `energy_high_start` | `5000` | `6000` | 43 | +0.0000 | +0.0000 | -0.0000 | +0.0000 | +0.0000 | -0.0000 | none |
| `raw_low` | `30:160:2` | `24:200:2` | 833 | +0.0017 | +0.0000 | +0.0100 | -0.0085 | +0.0004 | -0.0000 | +down_f -meter_acc |
| `raw_low` | `30:160:2` | `30:160:1` | 834 | +0.0003 | +0.0000 | +0.0053 | -0.0028 | -0.0050 | -0.0000 | +down_f |
| `raw_low` | `30:160:2` | `30:160:3` | 835 | -0.0011 | +0.0000 | +0.0018 | -0.0028 | +0.0024 | +0.0000 | none |
| `raw_low` | `30:160:2` | `37.5:128:2` | 833 | -0.0020 | +0.0000 | +0.0100 | -0.0057 | -0.0023 | -0.0000 | +down_f -meter_acc |
| `raw_mid` | `160:4000:2` | `128:5000:2` | 838 | +0.0006 | +0.0000 | +0.0031 | +0.0000 | +0.0000 | -0.0023 | none |
| `raw_mid` | `160:4000:2` | `160:4000:1` | 838 | -0.0019 | +0.0000 | -0.0008 | -0.0057 | +0.0000 | -0.0522 | -meter_acc -smd_note_f |
| `raw_mid` | `160:4000:2` | `160:4000:3` | 838 | -0.0002 | +0.0000 | +0.0093 | +0.0057 | +0.0000 | +0.0064 | +down_f +meter_acc |
| `raw_mid` | `160:4000:2` | `200:3200:2` | 838 | -0.0020 | +0.0000 | +0.0058 | -0.0057 | +0.0000 | +0.0016 | +down_f -meter_acc |
| `raw_high` | `5000:11000:2` | `4000:11000:2` | 815 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | none |
| `raw_high` | `5000:11000:2` | `5000:11000:1` | 813 | +0.0000 | +0.0000 | -0.0000 | +0.0000 | +0.0000 | +0.0000 | none |
| `raw_high` | `5000:11000:2` | `5000:11000:3` | 815 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | none |
| `raw_high` | `5000:11000:2` | `6250:8800:2` | 814 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | none |
| `raw_harmonic` | `250:5000:4` | `200:6250:4` | 838 | +0.0000 | +0.0000 | -0.0000 | +0.0000 | +0.0000 | +0.0005 | none |
| `raw_harmonic` | `250:5000:4` | `250:5000:3` | 838 | +0.0000 | +0.0000 | -0.0000 | +0.0000 | +0.0000 | +0.0175 | +smd_note_f |
| `raw_harmonic` | `250:5000:4` | `250:5000:5` | 838 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | +0.0000 | -0.0591 | -smd_note_f |
| `raw_harmonic` | `250:5000:4` | `312.5:4000:4` | 838 | +0.0000 | +0.0000 | -0.0000 | +0.0000 | +0.0000 | +0.0007 | none |
| `band_low` | `30:160:2` | `24:200:2` | 835 | +0.0029 | -0.0025 | +0.0072 | +0.0085 | +0.0000 | -0.0000 | +down_f +meter_acc |
| `band_low` | `30:160:2` | `30:160:1` | 838 | -0.0050 | -0.0098 | +0.0051 | +0.0028 | +0.0000 | +0.0000 | +down_f -acc1 |
| `band_low` | `30:160:2` | `30:160:3` | 838 | +0.0046 | +0.0025 | +0.0028 | +0.0085 | +0.0000 | -0.0000 | +meter_acc |
| `band_low` | `30:160:2` | `37.5:128:2` | 837 | -0.0047 | -0.0074 | -0.0010 | -0.0142 | +0.0000 | +0.0000 | -acc1 -meter_acc |
| `band_mid` | `160:4000:2` | `128:5000:2` | 819 | -0.0004 | -0.0037 | -0.0009 | +0.0028 | +0.0000 | -0.0000 | none |
| `band_mid` | `160:4000:2` | `160:4000:1` | 838 | -0.0057 | -0.0074 | -0.0011 | -0.0028 | +0.0000 | +0.0000 | -beat_f -acc1 |
| `band_mid` | `160:4000:2` | `160:4000:3` | 834 | +0.0021 | +0.0025 | +0.0088 | +0.0028 | +0.0000 | +0.0000 | +down_f |
| `band_mid` | `160:4000:2` | `200:3200:2` | 815 | -0.0004 | +0.0012 | +0.0033 | +0.0028 | +0.0000 | +0.0000 | none |
| `band_high` | `5000:11000:2` | `4000:11000:2` | 808 | -0.0021 | +0.0012 | +0.0024 | +0.0000 | +0.0000 | +0.0000 | none |
| `band_high` | `5000:11000:2` | `5000:11000:1` | 838 | -0.0036 | -0.0012 | +0.0029 | +0.0028 | +0.0000 | +0.0000 | none |
| `band_high` | `5000:11000:2` | `5000:11000:3` | 835 | +0.0004 | -0.0012 | +0.0033 | -0.0057 | +0.0000 | -0.0000 | -meter_acc |
| `band_high` | `5000:11000:2` | `6250:8800:2` | 825 | -0.0056 | -0.0074 | +0.0005 | +0.0000 | +0.0000 | +0.0000 | -beat_f -acc1 |

### Reading

| verdict | meaning | fields |
|---|---|---|
| plateau | no value moves any of the six numbers by the margin | `timbre_range`, `timbre_floor`, `loud_floor`, `energy_low_end`, `energy_mid_end`, `energy_high_start`, `raw_high` |
| worse only | some value moves a number down by the margin, none up: the default is on the better side of what was tried | `median_bins`, `band_high` |
| headroom | some value moves a number up by the margin and none down | `chroma_compression` |
| trade-off | values move some numbers up and others down | `median_size`, `compression`, `chroma_range`, `flux_max_size`, `raw_low`, `raw_mid`, `raw_harmonic`, `band_low`, `band_mid` |

Notes. (1) The 19 fields stay frozen: `Params::v1_frozen()` is the contract of the Semantic Tone features and `tests/compat_v1_parity.rs` pins it; this table says what a later phase would find if it ever thawed one, and thaws nothing. (2) Where a verdict is `plateau`, the six numbers cannot tell the default from the values tried, so a change of such a field could not be justified by them (`timbre_range`, `timbre_floor` and `loud_floor` change the chart bytes and no number). (3) The chroma fields (`chroma_range`, `chroma_compression`) move `down_f` and `meter_acc` only, as the chroma feeds the downbeat and the meter and not the beat track. (4) `raw_harmonic` moves `smd_note_f` by a lot in both directions (+0.0175 and -0.0591) and nothing else: it is the harmonic onset function of the note F. (5) `flux_max_size` and `compression` move the beat and tempo numbers most (up to 0.0123 on `acc1`, 0.0164 on `down_f`); the chroma, timbre, loudness and energy-split fields move none of the six by more than 0.015.

## Folds

The outer folds of the nested selection (design 5.1.2), `P5-FOLDS.json`, made by `eval make-folds --split-file split.json --manifest manifest.json --corpus tools/chart --out chart-analyzer/P5-FOLDS.json` (default seed `0x5EED_0005` = 1592590341; it reads the 864 dev tracks, the 26 `corpus` tracks are left out and listed, so 838 tracks in 703 groups). A group is never split. The groups are dealt biggest first, each to the fold where the weighted sum of squared counts per category grows least (categories: every cell, each drum label, the whole; weight 1 / total squared, the whole counted four times), and then single groups are moved and pairs swapped while that sum falls. `select --folds` refuses a file that does not hash to the pinned constant:

- `FOLDS_SHA256` (`examples/support/select.rs`, sha256 of the bytes of `P5-FOLDS.json`): `b94da0c41b8ed810235ff8ec746848dc8c09d5e3ca1a0723ef4e62d3955e1dd7`.
- `hash` inside the file (SHA-256 over the sorted paths of each fold, a blank line between folds): `99fbdb0e2446e38cda905e8f43ddcdb6b540e10a777a915e74c4c5b96f1b5e52`.

Balance: a cell or label differs between folds by at most its biggest group (Tango has a group of 15 tracks, Rumba-American groups of 3 and 2); the folds differ by at most one track.

| fold | 0 | 1 | 2 | 3 | 4 | spread |
|---|---|---|---|---|---|---|
| tracks | 168 | 167 | 168 | 167 | 168 | 1 |
| asap/piano-classical | 4 | 4 | 3 | 4 | 4 | 1 |
| ballroom/ChaChaCha | 11 | 11 | 10 | 11 | 10 | 1 |
| ballroom/Jive | 6 | 6 | 6 | 6 | 7 | 1 |
| ballroom/Quickstep | 8 | 8 | 8 | 8 | 9 | 1 |
| ballroom/Rumba-American | 0 | 0 | 3 | 0 | 2 | 3 |
| ballroom/Rumba-International | 5 | 4 | 4 | 5 | 6 | 2 |
| ballroom/Rumba-Misc | 4 | 4 | 4 | 4 | 4 | 0 |
| ballroom/Samba | 8 | 8 | 8 | 9 | 8 | 1 |
| ballroom/Tango | 9 | 9 | 15 | 9 | 8 | 7 |
| ballroom/VienneseWaltz | 7 | 7 | 6 | 6 | 7 | 1 |
| ballroom/Waltz | 11 | 10 | 11 | 11 | 11 | 1 |
| gtzan/blues | 9 | 9 | 9 | 10 | 9 | 1 |
| gtzan/classical | 10 | 10 | 9 | 10 | 9 | 1 |
| gtzan/country | 9 | 9 | 9 | 9 | 9 | 0 |
| gtzan/disco | 8 | 9 | 8 | 8 | 9 | 1 |
| gtzan/hiphop | 10 | 10 | 9 | 9 | 9 | 1 |
| gtzan/jazz | 8 | 9 | 9 | 8 | 8 | 1 |
| gtzan/metal | 9 | 9 | 8 | 9 | 9 | 1 |
| gtzan/pop | 9 | 8 | 8 | 8 | 8 | 1 |
| gtzan/reggae | 9 | 9 | 8 | 9 | 8 | 1 |
| gtzan/rock | 9 | 9 | 8 | 9 | 9 | 1 |
| smd/piano-onsets | 5 | 5 | 5 | 5 | 5 | 0 |
| drum yes | 105 | 104 | 105 | 104 | 104 | 1 |
| drum no | 19 | 19 | 19 | 19 | 20 | 1 |
| drum unknown | 44 | 44 | 44 | 44 | 44 | 0 |

The file it replaces had `Rumba-Misc [6,0,6,3,5]`, `Tango [9,7,6,21,7]` and drum yes `[98,100,106,118,100]`.

## Audit

The usage audit of all 224 IDs of class `none` of Phase 5 (design 5a step 8): 122 of this crate
(113 named and 9 inline), 102 of the visualizer (its table is in `visualizer/P5-PARAMS.md#audit`).
Each row says where the ID is declared, every consumer found by reading the code, and whether
production masks it. A consumer is a line of `src/` that reads the value (for a `Params` field,
every `.field` read, so the copies a builder makes and the `Params::validate` check are listed
too), one line for each function that reads it (`+n` counts the other lines of that function).
`examples/` consumers are listed apart as "examples only". A value that nothing reads says "no
consumer found": that is a candidate for deletion in 5b, and nothing is deleted at 5a. This crate
has none except `MIN_SECONDS`, which Phase 5a deleted (its row says what it was).

`tests/ledger.rs::audit_covers_every_frozen_id_once` checks the table: one row per frozen ID, the
`declared at` line holds the name, and every cited consumer line exists and holds the name (the
field name for a `Params` field; for an inline row, a number or constant of its value cell).
Consumers in other crates: a search of the other crates for these names found none (`database`
builds its feature bank through `compat_v1`, which reads the front fields through
`Params::v1_frozen()`).

| ID | crate | declared at (file:line) | consumers (file:line, with what the value controls) | masked in production? |
|---|---|---|---|---|
| `N` | chart-analyzer | `src/front.rs:35` | FFT size of the fine STFT (1024): the bin width of every fine spectrum and every band edge in bins: `src/back.rs:35` (cut), `src/front.rs:288` (energy_bins +2), `src/front.rs:370` (new +2), `src/front.rs:642` (make), `src/front.rs:974` (with_params), `src/front.rs:999` (with_candidates +2), `src/params.rs:507` (validate); examples only: `examples/library_diff.rs:321` (main), `examples/support/params_set.rs:30` (exactly +1), `examples/support/runtime.rs:157` (ab) | no |
| `HOP` | chart-analyzer | `src/front.rs:36` | hop of the fine STFT: the fine frame rate FPS that every time in seconds is converted with: `src/back.rs:35` (cut), `src/front.rs:38` (const), `src/front.rs:974` (with_params), `src/front.rs:1000` (with_candidates +1) | no |
| `CN` | chart-analyzer | `src/front.rs:40` | FFT size of the coarse STFT (4096): the bin width of chroma, timbre and the coarse curves: `src/back.rs:36` (cut), `src/front.rs:823` (new +1), `src/front.rs:975` (with_params) | no |
| `CHOP` | chart-analyzer | `src/front.rs:41` | hop of the coarse STFT: the coarse frame rate CFPS and the `hop` the chart's curves carry: `src/back.rs:36` (cut), `src/back.rs:783` (back_impl), `src/chart.rs:171` (empty), `src/front.rs:43` (const), `src/front.rs:975` (with_params), `src/loudness.rs:148` (push), `src/operators.rs:280` (tonal_centroid_hcdf) | no |
| `EPS` | chart-analyzer | `src/front.rs:45` | guard added to a denominator (f64) in the back end and the sections: `src/back.rs:52` (scale01), `src/back.rs:96` (onset_strength_with +1), `src/back.rs:160` (loudness01), `src/back.rs:206` (period_steered), `src/back.rs:257` (meter_and_downbeats), `src/back.rs:336` (zscore_columns), `src/back.rs:446` (rhythm_with_prior), `src/back.rs:604` (brightness_curve), `src/bundle.rs:291` (band_energy), `src/compat_v1.rs:130` (scale01), `src/compat_v1.rs:158` (onset_strength +1), `src/compat_v1.rs:202` (period_steered), `src/compat_v1.rs:237` (rhythm), `src/compat_v1/tempo.rs:154` (window_acfs +1), `src/compat_v1/tempo.rs:245` (feel), `src/compat_v1/tempo.rs:283` (tempo +2), `src/front.rs:762` (frame), `src/meter.rs:187` (accents +1), `src/meter.rs:289` (onset_levels), `src/meter.rs:428` (search), `src/onset_diag.rs:75` (unit_std), `src/operators.rs:60` (percentile_norm), `src/operators.rs:70` (zscore), `src/operators.rs:180` (run +2), `src/operators.rs:372` (pearson), `src/operators.rs:405` (ks_key_estimate), `src/sections.rs:53` (zscore_f64), `src/sections.rs:121` (novelty +1), `src/sections.rs:256` (sections +1), `src/streams.rs:89` (lead_stream), `src/tempo.rs:173` (feel), `src/tempo.rs:270` (prior_challenger), `src/tempo.rs:335` (tempo_diag_with_prior), `src/tempo.rs:450` (tempo_path +1), `src/tempo.rs:485` (octave_evidence) | no |
| `EPS32` | chart-analyzer | `src/front.rs:47` | guard added to an f32 denominator (HPSS mask, shares) and the silence and flatness tests: `src/back.rs:579` (percussive_curve), `src/diag.rs:81` (song_shares), `src/diag.rs:98` (mid_shares), `src/drum.rs:42` (share), `src/front.rs:271` (is_flat), `src/front.rs:634` (make), `src/front.rs:900` (push +1), `src/operators.rs:251` (tonal_centroid), `src/sections.rs:45` (zscore_f32), `src/streams.rs:67` (lead_stream) | no |
| `BLOCK` | chart-analyzer | `src/front.rs:55` | frames the streaming front end processes at a time (memory only): `src/compat_v1.rs:96` (new), `src/front.rs:944` (default), `src/front.rs:1115` (front_with), `src/lib.rs:159` (analyze_file_bundle_with_prior), `src/lib.rs:195` (analyze_file_with_prior), `src/lib.rs:217` (analyze_file_diag), `src/lib.rs:255` (analyze_source_with), `src/lib.rs:288` (analyze_source_bundle_with); examples only: `examples/diag_measure.rs:450` (front_of_file +1), `examples/diag_measure.rs:834` (cmd_synth), `examples/diag_onset.rs:392` (front_of_file +1) (and 4 more functions) | no |
| `PUSH` | chart-analyzer | `src/front.rs:57` | samples handed to the STFT at a time (memory only): `src/front.rs:224` (push_flat) | no |
| `TIMBRE_BANDS` | chart-analyzer | `src/front.rs:51` | number of log-spaced timbre bands (the array length of the band sums and the DCT): `src/front.rs:678` (band_ranges), `src/front.rs:693` (power_sums_with_scratch +1), `src/front.rs:784` (merged_bands +1), `src/front.rs:840` (new +2) | no |
| `BPM_STEP` | chart-analyzer | `examples/support/pulse.rs:26` | tempo grid step of the diagnostic Fourier tempogram (moved in Phase 5b-3 from `src/pulse.rs`; only examples call it): `examples/support/pulse.rs:70` (tempogram +1), `examples/support/pulse.rs:123` (index +1), `examples/support/pulse.rs:133` (share_at +1), `examples/support/pulse.rs:147` (pulse) | no |
| `HARMONICS` | chart-analyzer | `examples/support/pulse.rs:29` | multiples of the predominant tempo the diagnostic pulse measure counts (moved in Phase 5b-3 from `src/pulse.rs`; only examples call it): `examples/support/pulse.rs:169` (pulse) | no |
| `TIMBRE_COEFFS` | chart-analyzer | `src/front.rs:52` | DCT coefficients the timbre keeps (the array length of the timbre): `src/front.rs:78` (const), `src/front.rs:794` (merged_bands), `src/front.rs:846` (new) | no |
| `MAX_CONSECUTIVE_DECODE_ERRORS` | chart-analyzer | `src/decode.rs:41` | decode errors in a row after which a file is given up: `src/decode.rs:179` (decode_source_with) | no |
| `SINC_LEN` | chart-analyzer | `src/decode.rs:43` | length of the resampler's sinc filter (rubato `SincFixedIn`): `src/decode.rs:331` (new +1) | no |
| `OVERSAMPLING` | chart-analyzer | `src/decode.rs:44` | number of oversampled filters of the resampler: `src/decode.rs:333` (new) | no |
| `CHUNK` | chart-analyzer | `src/decode.rs:46` | input frames per resampler call, and the output pre-allocation: `src/decode.rs:257` (resample +1), `src/decode.rs:319` (new) | no |
| `MIN_SAMPLE_RATE` | chart-analyzer | `src/decode.rs:49` | lowest source sample rate accepted before resampling: `src/decode.rs:322` (new) | no |
| `MAX_SAMPLE_MAGNITUDE` | chart-analyzer | `src/decode.rs:52` | a decoded sample beyond it rejects the file: `src/decode.rs:222` (decode_source_with) | no |
| `HELD` | chart-analyzer | `src/decode.rs:284` | output samples the resampler holds back so that the tail can be trimmed to the exact length: `src/decode.rs:363` (push) | no |
| `MIN_SECONDS` | chart-analyzer | deleted (was `src/back.rs:25` at `f57974b46`) | no consumer found at `f57974b46` (only a doc comment named it); deleted in Phase 5a | no |
| `Params::median_size` | chart-analyzer | `src/params.rs:29` | HPSS median kernel over time (the harmonic median): `src/front.rs:551` (new +1), `src/front.rs:611` (make), `src/params.rs:562` (validate); examples only: `examples/support/front_cache.rs:81` (front_values) | no |
| `Params::median_bins` | chart-analyzer | `src/params.rs:31` | HPSS median kernel over frequency (the percussive median): `src/front.rs:553` (new), `src/front.rs:615` (make), `src/params.rs:567` (validate); examples only: `examples/support/front_cache.rs:82` (front_values) | no |
| `Params::compression` | chart-analyzer | `src/params.rs:33` | log1p compression of the spectral magnitudes: `src/front.rs:554` (new), `src/front.rs:637` (make +2), `src/params.rs:571` (validate); examples only: `examples/support/front_cache.rs:83` (front_values) | no |
| `Params::chroma_range` | chart-analyzer | `src/params.rs:35` | frequency range whose bins vote for a pitch class: `src/front.rs:829` (new), `src/params.rs:572` (validate); examples only: `examples/support/front_cache.rs:95` (front_values) | no |
| `Params::chroma_compression` | chart-analyzer | `src/params.rs:37` | log1p compression before a bin votes for a pitch class: `src/front.rs:860` (new), `src/front.rs:884` (push), `src/params.rs:573` (validate); examples only: `examples/support/front_cache.rs:96` (front_values) | no |
| `Params::timbre_range` | chart-analyzer | `src/params.rs:39` | frequency range split into the timbre's log bands: `src/front.rs:838` (new +1), `src/params.rs:574` (validate); examples only: `examples/support/front_cache.rs:97` (front_values) | no |
| `Params::timbre_floor` | chart-analyzer | `src/params.rs:41` | floor added before the log of a timbre band: `src/front.rs:861` (new), `src/front.rs:909` (push), `src/params.rs:575` (validate); examples only: `examples/support/front_cache.rs:98` (front_values) | no |
| `Params::loud_floor` | chart-analyzer | `src/params.rs:43` | floor added before the log of the frame power (loudness in dB): `src/front.rs:748` (new +1), `src/front.rs:758` (frame), `src/front.rs:919` (push), `src/params.rs:576` (validate); examples only: `examples/support/front_cache.rs:99` (front_values) | no |
| `Params::raw_low` | chart-analyzer | `src/params.rs:45` | band and lag of the raw low-band onset flux (the kick curve): `src/back.rs:68` (odf_streams), `src/compat_v1.rs:227` (rhythm), `src/front.rs:539` (new +1), `src/front.rs:660` (make), `src/front.rs:1078` (finish_all), `src/params.rs:578` (validate); examples only: `examples/support/front_cache.rs:85` (front_values) | no |
| `Params::raw_mid` | chart-analyzer | `src/params.rs:46` | band and lag of the raw mid-band onset flux (the snare curve): `src/back.rs:69` (odf_streams), `src/compat_v1.rs:228` (rhythm), `src/front.rs:540` (new +1), `src/front.rs:661` (make), `src/front.rs:1079` (finish_all), `src/params.rs:579` (validate); examples only: `examples/support/front_cache.rs:86` (front_values) | no |
| `Params::raw_high` | chart-analyzer | `src/params.rs:47` | band and lag of the raw high-band onset flux (the hat curve): `src/back.rs:70` (odf_streams), `src/front.rs:541` (new +1), `src/front.rs:662` (make), `src/front.rs:1080` (finish_all), `src/params.rs:580` (validate); examples only: `examples/support/front_cache.rs:87` (front_values) | no |
| `Params::raw_harmonic` | chart-analyzer | `src/params.rs:49` | band and lag of the harmonic part's onset flux (note onsets): `src/back.rs:71` (odf_streams), `src/front.rs:542` (new +1), `src/front.rs:663` (make), `src/front.rs:1081` (finish_all), `src/params.rs:581` (validate); examples only: `examples/support/front_cache.rs:88` (front_values) | no |
| `Params::band_low` | chart-analyzer | `src/params.rs:51` | band and lag of the whole-spectrum low flux that makes the beat onset strength: `src/back.rs:93` (onset_strength_with), `src/compat_v1.rs:155` (onset_strength), `src/front.rs:543` (new +1), `src/front.rs:664` (make), `src/front.rs:1082` (finish_all), `src/params.rs:582` (validate); examples only: `examples/support/front_cache.rs:89` (front_values) | no |
| `Params::band_mid` | chart-analyzer | `src/params.rs:52` | band and lag of the whole-spectrum mid flux that makes the beat onset strength: `src/back.rs:93` (onset_strength_with), `src/compat_v1.rs:155` (onset_strength), `src/front.rs:544` (new +1), `src/front.rs:665` (make), `src/front.rs:1083` (finish_all), `src/params.rs:583` (validate); examples only: `examples/support/front_cache.rs:90` (front_values) | no |
| `Params::band_high` | chart-analyzer | `src/params.rs:53` | band and lag of the whole-spectrum high flux that makes the beat onset strength: `src/back.rs:93` (onset_strength_with), `src/compat_v1.rs:155` (onset_strength), `src/front.rs:545` (new +1), `src/front.rs:666` (make), `src/front.rs:1084` (finish_all), `src/params.rs:584` (validate); examples only: `examples/support/front_cache.rs:91` (front_values) | no |
| `Params::flux_max_size` | chart-analyzer | `src/params.rs:55` | width of the maximum filter over the earlier frame in every flux (SuperFlux): `src/front.rs:537` (new), `src/params.rs:588` (validate); examples only: `examples/support/front_cache.rs:84` (front_values) | no |
| `Params::energy_low_end` | chart-analyzer | `src/params.rs:58` | edge between the low and mid parts of the percussive energy: `src/front.rs:288` (energy_bins), `src/params.rs:589` (validate +1); examples only: `examples/support/front_cache.rs:92` (front_values) | no |
| `Params::energy_mid_end` | chart-analyzer | `src/params.rs:59` | edge between the mid and high parts of the percussive energy: `src/front.rs:289` (energy_bins), `src/params.rs:590` (validate +1); examples only: `examples/support/front_cache.rs:93` (front_values) | no |
| `Params::energy_high_start` | chart-analyzer | `src/params.rs:60` | start of the high part of the percussive energy: `src/front.rs:290` (energy_bins), `src/params.rs:591` (validate +1); examples only: `examples/support/front_cache.rs:94` (front_values) | no |
| `Params::odf_sigma` | chart-analyzer | `src/params.rs:64` | Gaussian smoothing of each raw onset curve: `src/back.rs:78` (stream_odf), `src/params.rs:598` (validate) | no |
| `Params::scale_percentile` | chart-analyzer | `src/params.rs:66` | percentile that a song's onset curve is scaled to read 1 at: `src/back.rs:82` (stream_odf), `src/params.rs:599` (validate) | no |
| `Params::odf_ceiling` | chart-analyzer | `src/params.rs:68` | cap of the scaled onset curve: `src/back.rs:84` (stream_odf), `src/params.rs:600` (validate) | no |
| `Params::local_seconds` | chart-analyzer | `src/params.rs:70` | window over which a band's level is measured for the beat onset strength: `src/back.rs:91` (onset_strength_with), `src/params.rs:602` (validate) | no |
| `Params::local_floor` | chart-analyzer | `src/params.rs:72` | floor of that local level, as a fraction of the song's mean: `src/back.rs:96` (onset_strength_with), `src/params.rs:606` (validate) | no |
| `Params::clarity_from` | chart-analyzer | `src/params.rs:74` | start of the map from pulse clarity to the 0..1 pulse confidence: `src/back.rs:549` (pulse_confidence), `src/params.rs:607` (validate) | no |
| `Params::clarity_range` | chart-analyzer | `src/params.rs:75` | span of the map from pulse clarity to the 0..1 pulse confidence: `src/back.rs:549` (pulse_confidence), `src/params.rs:608` (validate) | no |
| `Params::min_pulse` | chart-analyzer | `src/params.rs:77` | song pulse under which the song gets no beats (beatless): `src/back.rs:468` (rhythm_with_prior +1), `src/params.rs:609` (validate); examples only: `examples/diag_onset.rs:186` (measure) | no |
| `Params::pulse_percentile` | chart-analyzer | `src/params.rs:79` | percentile of the windows' confidence that is the song's pulse: `src/back.rs:461` (rhythm_with_prior +1), `src/params.rs:610` (validate) | no |
| `Params::skipped_beat` | chart-analyzer | `src/params.rs:81` | gap, in periods, after which the beat path fills a skipped beat: `src/back.rs:176` (find_beats), `src/meter.rs:410` (search), `src/params.rs:611` (validate) | no |
| `Params::half_beat_span` | chart-analyzer | `src/params.rs:83` | beats the half-beat check averages over: `src/back.rs:190` (find_beats +1), `src/params.rs:612` (validate) | no |
| `Params::half_beat_min` | chart-analyzer | `src/params.rs:85` | beats needed before the half-beat check runs: `src/back.rs:186` (find_beats) | no |
| `Params::bpm_span` | chart-analyzer | `src/params.rs:87` | beats over which the tempo is read back from the beat times: `src/back.rs:478` (rhythm_with_prior +1), `src/meter.rs:756` (build), `src/params.rs:613` (validate) | no |
| `Params::near_frames` | chart-analyzer | `src/params.rs:89` | frames around a beat in which kick, snare and onset strength are read: `src/back.rs:189` (find_beats +1), `src/back.rs:275` (meter_and_downbeats +1), `src/meter.rs:205` (accents +1), `src/meter.rs:288` (onset_levels) | no |
| `Params::meter_min_beats` | chart-analyzer | `src/params.rs:91` | beats needed before a meter is estimated: `src/back.rs:239` (meter_and_downbeats) | no |
| `Params::meters` | chart-analyzer | `src/params.rs:93` | candidate beats per bar and their priors: `src/back.rs:289` (meter_and_downbeats), `src/meter.rs:444` (search +1), `src/params.rs:615` (validate +1) | no |
| `Params::downbeat_weights` | chart-analyzer | `src/params.rs:95` | weights of the four beat features in the downbeat score: `src/back.rs:295` (meter_and_downbeats), `src/meter.rs:220` (accents), `src/params.rs:628` (validate) | no |
| `Params::meter_margin` | chart-analyzer | `src/params.rs:97` | score margin that gives the meter full confidence: `src/back.rs:310` (meter_and_downbeats), `src/meter.rs:779` (build), `src/params.rs:632` (validate) | no |
| `Params::strength_full` | chart-analyzer | `src/params.rs:99` | onset strength at which a beat's strength reads 1: `src/back.rs:322` (meter_and_downbeats), `src/meter.rs:742` (build), `src/params.rs:633` (validate) | no |
| `Params::percussive_sigma` | chart-analyzer | `src/params.rs:101` | smoothing of the percussive share curve: `src/back.rs:570` (percussive_curve), `src/params.rs:634` (validate) | no |
| `Params::bright_low_percentile` | chart-analyzer | `src/params.rs:103` | low percentile that scales the brightness curve: `src/back.rs:599` (brightness_curve), `src/params.rs:635` (validate +1) | no |
| `Params::bright_high_percentile` | chart-analyzer | `src/params.rs:104` | high percentile that scales the brightness curve: `src/back.rs:600` (brightness_curve), `src/params.rs:636` (validate +1) | no |
| `Params::bright_sound` | chart-analyzer | `src/params.rs:106` | loudness above which a frame counts for the brightness scale: `src/back.rs:592` (brightness_curve), `src/params.rs:642` (validate) | no |
| `Params::loud_top_percentile` | chart-analyzer | `src/params.rs:109` | top of the 0..1 loudness curve (percentile): `src/back.rs:158` (loudness01), `src/params.rs:643` (validate) | no |
| `Params::loud_floor_percentile` | chart-analyzer | `src/params.rs:110` | floor of the 0..1 loudness curve (percentile): `src/back.rs:159` (loudness01), `src/params.rs:644` (validate) | no |
| `Params::loud_range_db` | chart-analyzer | `src/params.rs:111` | widest span of the loudness curve in dB: `src/back.rs:159` (loudness01), `src/params.rs:645` (validate) | no |
| `Params::multiples` | chart-analyzer | `src/params.rs:129` | tempo multiples scored against the autocorrelation, with their weights: `src/params.rs:657` (validate +1), `src/tempo.rs:47` (acf_lags), `src/tempo.rs:100` (tempo_scores) | no |
| `Params::min_bpm` | chart-analyzer | `src/params.rs:130` | slowest tempo searched (the longest lag): `src/meter.rs:592` (plan), `src/params.rs:665` (validate +1), `src/prior.rs:106` (sanitize), `src/tempo.rs:48` (acf_lags +1), `src/tempo.rs:91` (tempo_lags) | no |
| `Params::max_bpm` | chart-analyzer | `src/params.rs:131` | fastest tempo searched (the shortest lag): `src/meter.rs:593` (plan), `src/params.rs:666` (validate +2), `src/prior.rs:106` (sanitize), `src/tempo.rs:91` (tempo_lags) | no |
| `Params::prior_bpm` | chart-analyzer | `src/params.rs:134` | centre of the log-tempo prior: `src/params.rs:675` (validate), `src/tempo.rs:288` (prior_challenger), `src/tempo.rs:321` (tempo_diag_with_prior) | no |
| `Params::tempo_win` | chart-analyzer | `src/params.rs:136` | window of the tempo autocorrelation: `src/params.rs:677` (validate), `src/tempo.rs:27` (tempo_window) | no |
| `Params::tempo_step` | chart-analyzer | `src/params.rs:137` | step between tempo windows: `src/params.rs:682` (validate), `src/tempo.rs:63` (window_acfs) | no |
| `Params::feel_win` | chart-analyzer | `src/params.rs:139` | window of the feel (modulation spectrum) measure: `src/params.rs:687` (validate), `src/tempo.rs:137` (feel) | no |
| `Params::feel_step` | chart-analyzer | `src/params.rs:140` | step between feel windows: `src/params.rs:692` (validate), `src/tempo.rs:138` (feel) | no |
| `Params::feel_band` | chart-analyzer | `src/params.rs:142` | modulation band (Hz) the feel is read from: `src/params.rs:696` (validate), `src/tempo.rs:143` (feel) | no |
| `Params::feel_fast` | chart-analyzer | `src/params.rs:145` | feel (Hz) from which a song counts as fast in the octave choice: `src/params.rs:697` (validate), `src/tempo.rs:356` (tempo_diag_with_prior); examples only: `examples/diag_report.rs:222` (tau_report) | no |
| `Params::fast_below` | chart-analyzer | `src/params.rs:146` | tempo under which a fast-feeling song is moved to the double octave: `src/params.rs:698` (validate), `src/tempo.rs:356` (tempo_diag_with_prior) | no |
| `Params::double_tolerance` | chart-analyzer | `src/params.rs:148` | how near twice a tempo may be to count as its octave: `src/params.rs:699` (validate), `src/tempo.rs:284` (prior_challenger +1), `src/tempo.rs:364` (tempo_diag_with_prior), `src/tempo.rs:498` (octave_evidence +1) | no |
| `Params::tempo_change` | chart-analyzer | `src/params.rs:151` | cost of a tempo change in the Viterbi tempo path: `src/params.rs:700` (validate), `src/tempo.rs:459` (tempo_path) | no |
| `Params::anchor_width` | chart-analyzer | `src/params.rs:153` | width, in octaves, of the pull towards the home tempo in that path: `src/params.rs:701` (validate), `src/tempo.rs:438` (tempo_path) | no |
| `Params::evidence_floor` | chart-analyzer | `src/params.rs:155` | floor of the evidence before its log in that path: `src/params.rs:703` (validate), `src/tempo.rs:452` (tempo_path) | no |
| `Params::beat_tightness` | chart-analyzer | `src/params.rs:157` | tightness of the beat path's period penalty (dynamic programming): `src/back.rs:170` (find_beats), `src/meter.rs:406` (search), `src/params.rs:707` (validate); examples only: `examples/diag_measure.rs:321` (measure_front), `examples/diag_onset.rs:192` (measure), `examples/support/measure_report.rs:489` (sec_m2) | no |
| `Params::loud_weight` | chart-analyzer | `src/params.rs:161` | weight of loudness against chroma and timbre in the section features: `src/params.rs:709` (validate), `src/sections.rs:77` (feature_stack) | no |
| `Params::compare_seconds` | chart-analyzer | `src/params.rs:164` | length of the section novelty kernel in seconds: `src/params.rs:710` (validate), `src/sections.rs:220` (sections) | no |
| `Params::min_kernel` | chart-analyzer | `src/params.rs:165` | smallest section novelty kernel in units: `src/params.rs:711` (validate), `src/sections.rs:219` (sections) | no |
| `Params::section_seconds` | chart-analyzer | `src/params.rs:167` | shortest distance between section cuts in seconds: `src/params.rs:712` (validate), `src/sections.rs:223` (sections) | no |
| `Params::min_section_units` | chart-analyzer | `src/params.rs:168` | shortest distance between section cuts in units: `src/params.rs:713` (validate), `src/sections.rs:222` (sections) | no |
| `Params::section_threshold` | chart-analyzer | `src/params.rs:170` | novelty peak height that makes a section cut: `src/params.rs:714` (validate), `src/sections.rs:232` (sections) | no |
| `Params::seconds_per_section` | chart-analyzer | `src/params.rs:172` | most section cuts: one per this many seconds of the song: `src/params.rs:715` (validate), `src/sections.rs:238` (sections) | no |
| `Params::snap_confidence` | chart-analyzer | `src/params.rs:174` | meter confidence from which section cuts snap to downbeats: `src/params.rs:716` (validate), `src/sections.rs:243` (sections) | no |
| `Params::half_second` | chart-analyzer | `src/params.rs:176` | section unit, in seconds, when the song has no beats: `src/params.rs:718` (validate), `src/sections.rs:205` (sections) | no |
| `Params::same_section` | chart-analyzer | `src/params.rs:178` | similarity from which a section repeats an earlier one: `src/params.rs:723` (validate), `src/sections.rs:273` (sections) | no |
| `Params::phrase_unit` | chart-analyzer | `src/params.rs:181` | unit, in seconds, of the phrase analysis: `src/params.rs:728` (validate), `src/sections.rs:343` (phrase_starts) | no |
| `Params::phrase_kernel` | chart-analyzer | `src/params.rs:182` | novelty kernel width of the phrase starts: `src/params.rs:732` (validate), `src/sections.rs:349` (phrase_starts) | no |
| `Params::phrase_radius` | chart-analyzer | `src/params.rs:183` | peak radius of the phrase starts: `src/sections.rs:350` (phrase_starts) | no |
| `Params::phrase_threshold` | chart-analyzer | `src/params.rs:184` | peak height of a phrase start: `src/params.rs:733` (validate), `src/sections.rs:350` (phrase_starts) | no |
| `Params::phrase_min_loudness` | chart-analyzer | `src/params.rs:185` | loudness under which a phrase start is dropped: `src/params.rs:734` (validate), `src/sections.rs:352` (phrase_starts) | no |
| `Params::pick_gaps` | chart-analyzer | `src/params.rs:189` | least gap between picked onsets of the low, mid, high and harmonic streams: `src/back.rs:375` (rhythm_with_prior +1), `src/back.rs:726` (back_impl +4), `src/diag.rs:144` (diagnostics), `src/params.rs:736` (validate); examples only: `examples/diag_measure.rs:202` (weight_a), `examples/diag_measure.rs:238` (measure_front +5), `examples/diag_onset.rs:165` (measure +2) (and 2 more functions) | no |
| `Params::pick_delta` | chart-analyzer | `src/params.rs:192` | how far a picked onset stands over the local mean: `src/params.rs:739` (validate), `src/streams.rs:26` (pick) | no |
| `Params::pick_average` | chart-analyzer | `src/params.rs:193` | span of the local mean around a picked onset: `src/params.rs:741` (validate), `src/streams.rs:25` (pick) | no |
| `Params::pick_floor` | chart-analyzer | `src/params.rs:194` | weakest onset kept by the picker and by the drum relabel: `src/drum.rs:219` (relabel), `src/params.rs:745` (validate), `src/streams.rs:26` (pick); examples only: `examples/diag_measure.rs:210` (kept), `examples/diag_pulse_report.rs:1456` (simulate), `examples/diag_pulse_report.rs:1526` (sec_relabel) (and 1 more functions) | no |
| `Params::min_lead` | chart-analyzer | `src/params.rs:196` | shortest lead-stream span before it is merged: `src/params.rs:746` (validate), `src/streams.rs:132` (lead_stream) | no |
| `Params::lead_step` | chart-analyzer | `src/params.rs:198` | time step of the lead stream: `src/params.rs:748` (validate), `src/streams.rs:98` (lead_stream) | no |
| `Params::busy_sigma` | chart-analyzer | `src/params.rs:200` | smoothing of the activity that weighs a stream's share of the lead: `src/params.rs:752` (validate), `src/streams.rs:79` (lead_stream) | no |
| `Params::busy_percentile` | chart-analyzer | `src/params.rs:202` | reference percentile of that activity: `src/params.rs:753` (validate), `src/streams.rs:84` (lead_stream) | no |
| `Params::busy_ceiling` | chart-analyzer | `src/params.rs:203` | cap of that activity: `src/params.rs:754` (validate), `src/streams.rs:89` (lead_stream) | no |
| `Params::share_sigma` | chart-analyzer | `src/params.rs:205` | smoothing of a stream's share of the onsets: `src/params.rs:755` (validate), `src/streams.rs:60` (lead_stream) | no |
| `Params::share_power` | chart-analyzer | `src/params.rs:206` | exponent of a stream's share: `src/params.rs:756` (validate), `src/streams.rs:62` (lead_stream) | no |
| `Params::share_base` | chart-analyzer | `src/params.rs:208` | floor of a stream's share: `src/params.rs:757` (validate), `src/streams.rs:88` (lead_stream) | no |
| `Params::silence` | chart-analyzer | `src/params.rs:210` | loudness under which no stream leads: `src/params.rs:758` (validate), `src/streams.rs:104` (lead_stream) | no |
| `Params::min_salience` | chart-analyzer | `src/params.rs:211` | lowest salience with which a stream can lead: `src/params.rs:759` (validate), `src/streams.rs:104` (lead_stream) | no |
| `Params::takeover_ratio` | chart-analyzer | `src/params.rs:213` | how much a challenger must beat the lead stream by to take over: `src/params.rs:760` (validate), `src/streams.rs:107` (lead_stream) | no |
| `Params::takeover_steps` | chart-analyzer | `src/params.rs:214` | steps in a row a challenger must lead to take over: `src/params.rs:761` (validate), `src/streams.rs:110` (lead_stream) | no |
| `Params::lead_sound` | chart-analyzer | `src/params.rs:216` | loudness above which a frame counts for the lead stream: `src/params.rs:762` (validate), `src/streams.rs:72` (lead_stream) | no |
| `tempo lag window` | chart-analyzer | `src/tempo.rs:48` | how long the autocorrelation is kept; `window_acfs` (tempo.rs, line 62) calls `acf_lags` at line 64: `src/tempo.rs:48` (acf_lags: the default window of 4 beats of the slowest tempo), `src/tempo.rs:47` (acf_lags: the 4 is the floor of the longest multiple) | no |
| `multiple search half-width` | chart-analyzer | `src/tempo.rs:101` | how wide a search around a multiple m of the lag is: `src/tempo.rs:101` (tempo_scores: the search radius around a multiple of a lag), `src/tempo.rs:54` (acf_lags: the same radius for the room beyond the longest multiple) | no |
| `clarity peak half-width` | chart-analyzer | `src/tempo.rs:398` | how a window's pulse clarity is read from its autocorrelation: `src/tempo.rs:398` (tempo_diag_with_prior: the best autocorrelation within 2 frames of the half, period and double) | no |
| `beat tail` | chart-analyzer | `src/tempo.rs:562` | where the beat path ends: `src/tempo.rs:562` (dp_beats: the beat path ends at the best score in the last 2 periods) | no |
| `spectral flux lag` | chart-analyzer | `src/front.rs:419` | the lag of the spectral flux that `feel` is measured from: `src/front.rs:411` (push_spectral_flux: the first 2 frames have no flux), `src/front.rs:419` (push_spectral_flux: each frame is compared with the one 2 before) | no |
| `section smoothing` | chart-analyzer | `src/sections.rs:316` | how the section features are smoothed: `src/sections.rs:316` (smooth: uniform filter of 2 units over each feature; `smooth` is called from `sections`) | no |
| `novelty taper` | chart-analyzer | `src/sections.rs:128` | the width of the novelty kernel's taper: `src/sections.rs:128` (novelty: the Gaussian taper of the checkerboard kernel; `novelty` is read by `sections` and `phrase_starts`) | no |
| `pick minimum average window` | chart-analyzer | `src/streams.rs:25` | the smallest averaging window of the onset peak picker: `src/streams.rs:25` (pick: the averaging window of the peak picker is at least 3 frames) | no |
| `HCDF silence guard` | chart-analyzer | `src/operators.rs:251` | what counts as digital silence for the harmonic change curve: `src/operators.rs:251` (tonal_centroid: a chroma whose L1 norm is under EPS32 has a zero centroid; reached through `curves::harmonic_change` (curves.rs, line 29)) | no |

## G1

Onset strength. Factors: `local_seconds`, `local_floor`. Objective: `beat_f`. Guards: `acc1`, `down_f`.

Pre-registration (5c). Committed before the first run of the group: look for the commit of the heading
`## G1` with `git log -S'Pre-registration (5c)' -- chart-analyzer/P5-PARAMS.md`. Data: the 838 non-corpus dev tracks
(864 dev tracks less the 26 `corpus` ones, which are reported only and never scored), through
`/Volumes/SSD2T2/tmp/viz-arch/p5/front-cache` (one `Front` per track made at the committed front, shared by every
group: no group moves a front field). Outer folds: `P5-FOLDS.json` (`FOLDS_SHA256` above), nested selection of
`eval select --folds`, 2000 group-bootstrap draws, the preconditions and the outcome table of design 5.1.3 and 5.1.7
(response >= 5 % of the scored tracks, power half-width <= delta, MIN_GAIN 0.002, 4 of 5 folds stable). Each factor is
swept alone from the incumbent of its group (the values listed), one `eval select` per factor and objective;
a joint grid is one decision. Gates in every select: `eval compare` CUR -> RUN (step) and BASE -> RUN (cumulative)
with the O8 drum-cell rule (`--drum-truth`: a drum track changes tempo class only to the Acc1-correct class, which
excludes the slower octave (owner rule C3), loses at most 0.1 beat F against the truth, and the drum-cell beat F
lower bound stays above -0.002), `plan_eval compare` (step and cumulative, when the beats change), the constraints
named below, and the P3b dual gate on every candidate that would otherwise be accepted. A candidate that wins its
objective and fails only the `plan_eval` tempo gate is **not** waived here: it is reported, and its label is
`none (swept, unstable: blocked by the plan_eval tempo gate)` until the Lead rules otherwise. When several factors of a
group are accepted, the combination is run once and gated as one candidate (at most 3 fields change per group). The
accepted values go to the next group as `--set`. The runs are one `eval` each (`--aux --drum-measure --charts-in-run
--synthetic`); raw directories are under `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/<group>/`.

Grids: `local_seconds` in {1.5, 2.25, 4.5, 6} (incumbent 3), `local_floor` in {0.05, 0.075, 0.15, 0.2} (incumbent 0.1). Constraints: `same_beat_presence`, `drum_auc`. Guards `acc1` and `down_f` are the `eval compare` gates of every select. The compat extractor keeps its own onset strength (`v1_frozen`): only the modern `onset_strength_with` moves.

Results: pending (written after the runs, with the commit of this pre-registration).

## G2

Tempo range. Factors: `min_bpm`, `max_bpm` (joint). Objective: `acc2`, then `acc1`. Guards: `beat_f`, CPU.

Pre-registration (5c). Committed before the first run of the group: look for the commit of the heading
`## G2` with `git log -S'Pre-registration (5c)' -- chart-analyzer/P5-PARAMS.md`. Data: the 838 non-corpus dev tracks
(864 dev tracks less the 26 `corpus` ones, which are reported only and never scored), through
`/Volumes/SSD2T2/tmp/viz-arch/p5/front-cache` (one `Front` per track made at the committed front, shared by every
group: no group moves a front field). Outer folds: `P5-FOLDS.json` (`FOLDS_SHA256` above), nested selection of
`eval select --folds`, 2000 group-bootstrap draws, the preconditions and the outcome table of design 5.1.3 and 5.1.7
(response >= 5 % of the scored tracks, power half-width <= delta, MIN_GAIN 0.002, 4 of 5 folds stable). Each factor is
swept alone from the incumbent of its group (the values listed), one `eval select` per factor and objective;
a joint grid is one decision. Gates in every select: `eval compare` CUR -> RUN (step) and BASE -> RUN (cumulative)
with the O8 drum-cell rule (`--drum-truth`: a drum track changes tempo class only to the Acc1-correct class, which
excludes the slower octave (owner rule C3), loses at most 0.1 beat F against the truth, and the drum-cell beat F
lower bound stays above -0.002), `plan_eval compare` (step and cumulative, when the beats change), the constraints
named below, and the P3b dual gate on every candidate that would otherwise be accepted. A candidate that wins its
objective and fails only the `plan_eval` tempo gate is **not** waived here: it is reported, and its label is
`none (swept, unstable: blocked by the plan_eval tempo gate)` until the Lead rules otherwise. When several factors of a
group are accepted, the combination is run once and gated as one candidate (at most 3 fields change per group). The
accepted values go to the next group as `--set`. The runs are one `eval` each (`--aux --drum-measure --charts-in-run
--synthetic`); raw directories are under `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/<group>/`.

One joint grid, 4 x 4 = 16 points: `min_bpm` in {40, 45, 55, 60} x `max_bpm` in {200, 215, 250, 280} (incumbent 50 / 220; madmom's tempo range 40 / 250 and beat range 55 / 215 are in the grid as anchors). Objective `acc2`, then (a second select) `acc1`. Guards: `beat_f` (in `eval compare`), and CPU: the back-end CPU of the chosen point against CUR, median of 3 interleaved runs of `eval` on the cached fronts, must be <= 1.02 (`tools/p5c/p5c-guards.py cpu`); `meter.rs:49-57` stays decoupled from `min_bpm` and `max_bpm` (hand-written, no formula).

Results: pending (written after the runs, with the commit of this pre-registration).

## G3

Octave. Factors: `prior_bpm`, `feel_fast`, `fast_below`. Objective: `acc1`. Guards: `acc2`, and owner rule C3 (no drum-tagged track moves to the slower octave).

Pre-registration (5c). Committed before the first run of the group: look for the commit of the heading
`## G3` with `git log -S'Pre-registration (5c)' -- chart-analyzer/P5-PARAMS.md`. Data: the 838 non-corpus dev tracks
(864 dev tracks less the 26 `corpus` ones, which are reported only and never scored), through
`/Volumes/SSD2T2/tmp/viz-arch/p5/front-cache` (one `Front` per track made at the committed front, shared by every
group: no group moves a front field). Outer folds: `P5-FOLDS.json` (`FOLDS_SHA256` above), nested selection of
`eval select --folds`, 2000 group-bootstrap draws, the preconditions and the outcome table of design 5.1.3 and 5.1.7
(response >= 5 % of the scored tracks, power half-width <= delta, MIN_GAIN 0.002, 4 of 5 folds stable). Each factor is
swept alone from the incumbent of its group (the values listed), one `eval select` per factor and objective;
a joint grid is one decision. Gates in every select: `eval compare` CUR -> RUN (step) and BASE -> RUN (cumulative)
with the O8 drum-cell rule (`--drum-truth`: a drum track changes tempo class only to the Acc1-correct class, which
excludes the slower octave (owner rule C3), loses at most 0.1 beat F against the truth, and the drum-cell beat F
lower bound stays above -0.002), `plan_eval compare` (step and cumulative, when the beats change), the constraints
named below, and the P3b dual gate on every candidate that would otherwise be accepted. A candidate that wins its
objective and fails only the `plan_eval` tempo gate is **not** waived here: it is reported, and its label is
`none (swept, unstable: blocked by the plan_eval tempo gate)` until the Lead rules otherwise. When several factors of a
group are accepted, the combination is run once and gated as one candidate (at most 3 fields change per group). The
accepted values go to the next group as `--set`. The runs are one `eval` each (`--aux --drum-measure --charts-in-run
--synthetic`); raw directories are under `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/<group>/`.

Grids: `prior_bpm` in {100, 120, 160, 180} (140), `feel_fast` in {2.9, 4.35, 8.7, 11.6} (5.8), `fast_below` in {54, 81, 162, 216} (108). Objective `acc1`. Guards: `acc2`, and owner rule C3 (no drum-tagged track moves to the slower octave), which is the O8 drum-cell rule of the gates: a drum track may change class only to `ok`. Run after G6, G4 and G5 (`song_feel` and the tempo path feed the octave choice).

Results: pending (written after the runs, with the commit of this pre-registration).

## G4

Tempo windows. Factors: `tempo_win`, `tempo_step`, inline `tempo lag window`. Objective: `acc1`. Guards: `beat_f`, CPU.

Pre-registration (5c). Committed before the first run of the group: look for the commit of the heading
`## G4` with `git log -S'Pre-registration (5c)' -- chart-analyzer/P5-PARAMS.md`. Data: the 838 non-corpus dev tracks
(864 dev tracks less the 26 `corpus` ones, which are reported only and never scored), through
`/Volumes/SSD2T2/tmp/viz-arch/p5/front-cache` (one `Front` per track made at the committed front, shared by every
group: no group moves a front field). Outer folds: `P5-FOLDS.json` (`FOLDS_SHA256` above), nested selection of
`eval select --folds`, 2000 group-bootstrap draws, the preconditions and the outcome table of design 5.1.3 and 5.1.7
(response >= 5 % of the scored tracks, power half-width <= delta, MIN_GAIN 0.002, 4 of 5 folds stable). Each factor is
swept alone from the incumbent of its group (the values listed), one `eval select` per factor and objective;
a joint grid is one decision. Gates in every select: `eval compare` CUR -> RUN (step) and BASE -> RUN (cumulative)
with the O8 drum-cell rule (`--drum-truth`: a drum track changes tempo class only to the Acc1-correct class, which
excludes the slower octave (owner rule C3), loses at most 0.1 beat F against the truth, and the drum-cell beat F
lower bound stays above -0.002), `plan_eval compare` (step and cumulative, when the beats change), the constraints
named below, and the P3b dual gate on every candidate that would otherwise be accepted. A candidate that wins its
objective and fails only the `plan_eval` tempo gate is **not** waived here: it is reported, and its label is
`none (swept, unstable: blocked by the plan_eval tempo gate)` until the Lead rules otherwise. When several factors of a
group are accepted, the combination is run once and gated as one candidate (at most 3 fields change per group). The
accepted values go to the next group as `--set`. The runs are one `eval` each (`--aux --drum-measure --charts-in-run
--synthetic`); raw directories are under `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/<group>/`.

Grids: `tempo_win` in {4, 6, 12, 16} (8), `tempo_step` in {0.5, 0.75, 1.5, 2} (1), the inline `tempo lag window` in {2, 3, 6, 8} (4; swept through `chart_analyzer::sweep`, the cargo feature `sweep-literals` of the `eval` binary only; values under 4 cannot respond with the default multiples, which reach 4, see `acf_lags`). Objective `acc1`; guards `beat_f` and CPU as in G2.

Results: pending (written after the runs, with the commit of this pre-registration).

## G5

Tempo path. Factors: `tempo_change`, `anchor_width`, `multiples`, `double_tolerance`, `evidence_floor`, `bpm_span`, inline `multiple search half-width`. Objective: `acc1`. Guards: `acc2`, `beat_f`.

Pre-registration (5c). Committed before the first run of the group: look for the commit of the heading
`## G5` with `git log -S'Pre-registration (5c)' -- chart-analyzer/P5-PARAMS.md`. Data: the 838 non-corpus dev tracks
(864 dev tracks less the 26 `corpus` ones, which are reported only and never scored), through
`/Volumes/SSD2T2/tmp/viz-arch/p5/front-cache` (one `Front` per track made at the committed front, shared by every
group: no group moves a front field). Outer folds: `P5-FOLDS.json` (`FOLDS_SHA256` above), nested selection of
`eval select --folds`, 2000 group-bootstrap draws, the preconditions and the outcome table of design 5.1.3 and 5.1.7
(response >= 5 % of the scored tracks, power half-width <= delta, MIN_GAIN 0.002, 4 of 5 folds stable). Each factor is
swept alone from the incumbent of its group (the values listed), one `eval select` per factor and objective;
a joint grid is one decision. Gates in every select: `eval compare` CUR -> RUN (step) and BASE -> RUN (cumulative)
with the O8 drum-cell rule (`--drum-truth`: a drum track changes tempo class only to the Acc1-correct class, which
excludes the slower octave (owner rule C3), loses at most 0.1 beat F against the truth, and the drum-cell beat F
lower bound stays above -0.002), `plan_eval compare` (step and cumulative, when the beats change), the constraints
named below, and the P3b dual gate on every candidate that would otherwise be accepted. A candidate that wins its
objective and fails only the `plan_eval` tempo gate is **not** waived here: it is reported, and its label is
`none (swept, unstable: blocked by the plan_eval tempo gate)` until the Lead rules otherwise. When several factors of a
group are accepted, the combination is run once and gated as one candidate (at most 3 fields change per group). The
accepted values go to the next group as `--set`. The runs are one `eval` each (`--aux --drum-measure --charts-in-run
--synthetic`); raw directories are under `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/<group>/`.

Grids: `tempo_change` in {15, 22.5, 45, 60} (30), `anchor_width` in {0.375, 0.5625, 1.125, 1.5} (0.75), `multiples` in 3 variants {no half: (1,1)(2,1)(3,1)(4,1); half at weight 1: (0.5,1)(1,1)(2,1)(3,1)(4,1); to 3 only: (0.5,0.5)(1,1)(2,1)(3,1)} (incumbent (0.5,0.5)(1,1)(2,1)(3,1)(4,1)), `double_tolerance` in {0.05, 0.075, 0.15, 0.2} (0.1), `evidence_floor` in {0.0005, 0.00075, 0.0015, 0.002} (0.001), `bpm_span` in {8, 12, 24, 32} (16), the inline `multiple search half-width` in {0.25, 0.375, 0.75, 1.0} (0.5; the search radius around the multiple m is this times m - 1, cut to whole frames). Objective `acc1` for every factor (`bpm_span` is judged on the tempo, not on `beat_f`). Guards: `acc2` and `beat_f`.

Results: pending (written after the runs, with the commit of this pre-registration).

## G6

Feel. Factors: `feel_win`, `feel_step`, `feel_band`. Objective: `acc1` through the octave stage. Guards: Spearman correlation of `feel` with the truth tempo.

Pre-registration (5c). Committed before the first run of the group: look for the commit of the heading
`## G6` with `git log -S'Pre-registration (5c)' -- chart-analyzer/P5-PARAMS.md`. Data: the 838 non-corpus dev tracks
(864 dev tracks less the 26 `corpus` ones, which are reported only and never scored), through
`/Volumes/SSD2T2/tmp/viz-arch/p5/front-cache` (one `Front` per track made at the committed front, shared by every
group: no group moves a front field). Outer folds: `P5-FOLDS.json` (`FOLDS_SHA256` above), nested selection of
`eval select --folds`, 2000 group-bootstrap draws, the preconditions and the outcome table of design 5.1.3 and 5.1.7
(response >= 5 % of the scored tracks, power half-width <= delta, MIN_GAIN 0.002, 4 of 5 folds stable). Each factor is
swept alone from the incumbent of its group (the values listed), one `eval select` per factor and objective;
a joint grid is one decision. Gates in every select: `eval compare` CUR -> RUN (step) and BASE -> RUN (cumulative)
with the O8 drum-cell rule (`--drum-truth`: a drum track changes tempo class only to the Acc1-correct class, which
excludes the slower octave (owner rule C3), loses at most 0.1 beat F against the truth, and the drum-cell beat F
lower bound stays above -0.002), `plan_eval compare` (step and cumulative, when the beats change), the constraints
named below, and the P3b dual gate on every candidate that would otherwise be accepted. A candidate that wins its
objective and fails only the `plan_eval` tempo gate is **not** waived here: it is reported, and its label is
`none (swept, unstable: blocked by the plan_eval tempo gate)` until the Lead rules otherwise. When several factors of a
group are accepted, the combination is run once and gated as one candidate (at most 3 fields change per group). The
accepted values go to the next group as `--set`. The runs are one `eval` each (`--aux --drum-measure --charts-in-run
--synthetic`); raw directories are under `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/<group>/`.

Grids: `feel_win` in {4, 6, 12, 16} (8), `feel_step` in {1, 1.5, 3, 4} (2), `feel_band` in {0.25:12, 1:12, 0.5:6, 0.5:24} (0.5:12). Objective `acc1`. Guard: the Spearman correlation of the chart's `tempo.feel` (a row field `feel`) with the truth tempo over the beat-annotated tracks (cell-balanced pooled; group-bootstrap 95 % lower bound of the difference to CUR must stay above -0.01), computed by `tools/p5c/p5c-guards.py spearman`. `same_beat_presence` and `drum_auc` as constraints.

Results: pending (written after the runs, with the commit of this pre-registration).

## G7

Beat tracking. Factors: `beat_tightness`, `skipped_beat`, `half_beat_span`, `half_beat_min`, `near_frames`, inline `beat tail`. Objective: `beat_f`. Guards: `acc1`, CMLt, `down_f`.

Pre-registration (5c). Committed before the first run of the group: look for the commit of the heading
`## G7` with `git log -S'Pre-registration (5c)' -- chart-analyzer/P5-PARAMS.md`. Data: the 838 non-corpus dev tracks
(864 dev tracks less the 26 `corpus` ones, which are reported only and never scored), through
`/Volumes/SSD2T2/tmp/viz-arch/p5/front-cache` (one `Front` per track made at the committed front, shared by every
group: no group moves a front field). Outer folds: `P5-FOLDS.json` (`FOLDS_SHA256` above), nested selection of
`eval select --folds`, 2000 group-bootstrap draws, the preconditions and the outcome table of design 5.1.3 and 5.1.7
(response >= 5 % of the scored tracks, power half-width <= delta, MIN_GAIN 0.002, 4 of 5 folds stable). Each factor is
swept alone from the incumbent of its group (the values listed), one `eval select` per factor and objective;
a joint grid is one decision. Gates in every select: `eval compare` CUR -> RUN (step) and BASE -> RUN (cumulative)
with the O8 drum-cell rule (`--drum-truth`: a drum track changes tempo class only to the Acc1-correct class, which
excludes the slower octave (owner rule C3), loses at most 0.1 beat F against the truth, and the drum-cell beat F
lower bound stays above -0.002), `plan_eval compare` (step and cumulative, when the beats change), the constraints
named below, and the P3b dual gate on every candidate that would otherwise be accepted. A candidate that wins its
objective and fails only the `plan_eval` tempo gate is **not** waived here: it is reported, and its label is
`none (swept, unstable: blocked by the plan_eval tempo gate)` until the Lead rules otherwise. When several factors of a
group are accepted, the combination is run once and gated as one candidate (at most 3 fields change per group). The
accepted values go to the next group as `--set`. The runs are one `eval` each (`--aux --drum-measure --charts-in-run
--synthetic`); raw directories are under `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/<group>/`.

Grids: `beat_tightness` in {50, 75, 150, 200} (100), `skipped_beat` in {1.25, 1.375, 1.75, 2} (1.5), `half_beat_span` in {8, 12, 24, 32} (16), `half_beat_min` in {4, 6, 12, 16} (8), `near_frames` in {1, 2, 4, 6} (3), the inline `beat tail` in {1, 1.5, 3, 4} (2 periods). Objective `beat_f`. Guards: `acc1`, `cmlt` and `down_f` (all gated in `eval compare`).

Results: pending (written after the runs, with the commit of this pre-registration).

## G8

Clarity. Factors: `clarity_from`, `clarity_range` (joint), inline `clarity peak half-width`. Objective: `ece_oof5`. Guards: `beat_f`.

Pre-registration (5c). Committed before the first run of the group: look for the commit of the heading
`## G8` with `git log -S'Pre-registration (5c)' -- chart-analyzer/P5-PARAMS.md`. Data: the 838 non-corpus dev tracks
(864 dev tracks less the 26 `corpus` ones, which are reported only and never scored), through
`/Volumes/SSD2T2/tmp/viz-arch/p5/front-cache` (one `Front` per track made at the committed front, shared by every
group: no group moves a front field). Outer folds: `P5-FOLDS.json` (`FOLDS_SHA256` above), nested selection of
`eval select --folds`, 2000 group-bootstrap draws, the preconditions and the outcome table of design 5.1.3 and 5.1.7
(response >= 5 % of the scored tracks, power half-width <= delta, MIN_GAIN 0.002, 4 of 5 folds stable). Each factor is
swept alone from the incumbent of its group (the values listed), one `eval select` per factor and objective;
a joint grid is one decision. Gates in every select: `eval compare` CUR -> RUN (step) and BASE -> RUN (cumulative)
with the O8 drum-cell rule (`--drum-truth`: a drum track changes tempo class only to the Acc1-correct class, which
excludes the slower octave (owner rule C3), loses at most 0.1 beat F against the truth, and the drum-cell beat F
lower bound stays above -0.002), `plan_eval compare` (step and cumulative, when the beats change), the constraints
named below, and the P3b dual gate on every candidate that would otherwise be accepted. A candidate that wins its
objective and fails only the `plan_eval` tempo gate is **not** waived here: it is reported, and its label is
`none (swept, unstable: blocked by the plan_eval tempo gate)` until the Lead rules otherwise. When several factors of a
group are accepted, the combination is run once and gated as one candidate (at most 3 fields change per group). The
accepted values go to the next group as `--set`. The runs are one `eval` each (`--aux --drum-measure --charts-in-run
--synthetic`); raw directories are under `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/<group>/`.

One joint grid, 4 x 4 = 16 points: `clarity_from` in {0.05, 0.075, 0.15, 0.2} (0.1) x `clarity_range` in {0.125, 0.1875, 0.375, 0.5} (0.25); and the inline `clarity peak half-width` alone in {1, 3, 4, 5} (2 frames). Objective `ece_oof5` (ECE of the beat confidence, nested on the committed outer folds); guard `beat_f` (the `eval compare` gate).

Results: pending (written after the runs, with the commit of this pre-registration).

## G9

Beat presence. Factors: `min_pulse`, `pulse_percentile`. Objective: the Youden-optimal OOF threshold against the fixed "usable grid" label. Guards: `beat_f` of the tracks that show beats; exempt from `same_beat_presence`.

Pre-registration (5c). Committed before the first run of the group: look for the commit of the heading
`## G9` with `git log -S'Pre-registration (5c)' -- chart-analyzer/P5-PARAMS.md`. Data: the 838 non-corpus dev tracks
(864 dev tracks less the 26 `corpus` ones, which are reported only and never scored), through
`/Volumes/SSD2T2/tmp/viz-arch/p5/front-cache` (one `Front` per track made at the committed front, shared by every
group: no group moves a front field). Outer folds: `P5-FOLDS.json` (`FOLDS_SHA256` above), nested selection of
`eval select --folds`, 2000 group-bootstrap draws, the preconditions and the outcome table of design 5.1.3 and 5.1.7
(response >= 5 % of the scored tracks, power half-width <= delta, MIN_GAIN 0.002, 4 of 5 folds stable). Each factor is
swept alone from the incumbent of its group (the values listed), one `eval select` per factor and objective;
a joint grid is one decision. Gates in every select: `eval compare` CUR -> RUN (step) and BASE -> RUN (cumulative)
with the O8 drum-cell rule (`--drum-truth`: a drum track changes tempo class only to the Acc1-correct class, which
excludes the slower octave (owner rule C3), loses at most 0.1 beat F against the truth, and the drum-cell beat F
lower bound stays above -0.002), `plan_eval compare` (step and cumulative, when the beats change), the constraints
named below, and the P3b dual gate on every candidate that would otherwise be accepted. A candidate that wins its
objective and fails only the `plan_eval` tempo gate is **not** waived here: it is reported, and its label is
`none (swept, unstable: blocked by the plan_eval tempo gate)` until the Lead rules otherwise. When several factors of a
group are accepted, the combination is run once and gated as one candidate (at most 3 fields change per group). The
accepted values go to the next group as `--set`. The runs are one `eval` each (`--aux --drum-measure --charts-in-run
--synthetic`); raw directories are under `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/<group>/`.

Factor `pulse_percentile` in {50, 62.5, 87.5, 95} (75) with the label of the objective fixed by the incumbent: `usable_grid` = the beats that `min_pulse = 0` forces, at the run's other values, reach beat F >= 0.5 against the truth (the label never uses the candidate's own beats). Objective `youden_usable_grid` on the beat-annotated non-corpus tracks (the 25 SMD `OnsetsCsv` tracks have no beat truth: reported apart). `min_pulse` is the out-of-fold Youden-optimal threshold of the chosen percentile (training folds only), a derived value: it is rounded to 0.05 and then run and gated as a candidate. Exempt from `same_beat_presence` (it is the group that moves beat presence); the gate that no drum-tagged track drops to no beat stays (`eval compare`), and the guard is `beat_f` of the tracks that show beats. `drum_auc` stays a constraint.

Results: pending (written after the runs, with the commit of this pre-registration).

## G10

Meter and downbeats. Factors: `downbeat_weights`, `meters`, `meter_min_beats`. Objective: `down_f`, `meter_acc`. Guards: `beat_f`.

Pre-registration (5c). Committed before the first run of the group: look for the commit of the heading
`## G10` with `git log -S'Pre-registration (5c)' -- chart-analyzer/P5-PARAMS.md`. Data: the 838 non-corpus dev tracks
(864 dev tracks less the 26 `corpus` ones, which are reported only and never scored), through
`/Volumes/SSD2T2/tmp/viz-arch/p5/front-cache` (one `Front` per track made at the committed front, shared by every
group: no group moves a front field). Outer folds: `P5-FOLDS.json` (`FOLDS_SHA256` above), nested selection of
`eval select --folds`, 2000 group-bootstrap draws, the preconditions and the outcome table of design 5.1.3 and 5.1.7
(response >= 5 % of the scored tracks, power half-width <= delta, MIN_GAIN 0.002, 4 of 5 folds stable). Each factor is
swept alone from the incumbent of its group (the values listed), one `eval select` per factor and objective;
a joint grid is one decision. Gates in every select: `eval compare` CUR -> RUN (step) and BASE -> RUN (cumulative)
with the O8 drum-cell rule (`--drum-truth`: a drum track changes tempo class only to the Acc1-correct class, which
excludes the slower octave (owner rule C3), loses at most 0.1 beat F against the truth, and the drum-cell beat F
lower bound stays above -0.002), `plan_eval compare` (step and cumulative, when the beats change), the constraints
named below, and the P3b dual gate on every candidate that would otherwise be accepted. A candidate that wins its
objective and fails only the `plan_eval` tempo gate is **not** waived here: it is reported, and its label is
`none (swept, unstable: blocked by the plan_eval tempo gate)` until the Lead rules otherwise. When several factors of a
group are accepted, the combination is run once and gated as one candidate (at most 3 fields change per group). The
accepted values go to the next group as `--set`. The runs are one `eval` each (`--aux --drum-measure --charts-in-run
--synthetic`); raw directories are under `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/<group>/`.

Factors: `meters` (the prior of the 3 against the 4: `4:1:3:w`, w in {0.4, 0.6, 1.0, 1.2}; 0.8), `meter_min_beats` in {8, 12, 24, 32} (16), and `downbeat_weights`: a grouped logistic fit (L2 1e-3, 4 z-scored beat features: harmony change, kick, snare, loudness rise; label: the beat is a truth downbeat, from the beats of the chart matched to the truth within 70 ms) on the training folds of each outer fold and once on all eligible dev tracks, **rescaled to the L1 norm of the incumbent** `[1.0, 0.7, -0.7, 0.3]` (3.0 - 1.7 = L1 2.7) so that `meter_margin` keeps its scale. It is a 4-coefficient linear score with a row in `Params`, not a model. Stability: cosine of each fold's direction with the all-dev fit >= 0.99 in >= 4 of 5 folds. The OOF gain is read by `tools/p5c/p5c-guards.py oof_weights` (fold k scored with the weights fitted without fold k; the cell-balanced group bootstrap of `select`). Objectives: `down_f` and `meter_acc`; guard `beat_f`. `strength_full` is not in this group (design 5.2: it is `none (no truth: beat strength)`).

Results: pending (written after the runs, with the commit of this pre-registration).

## G11

Meter confidence. Factors: `meter_margin`. Objective: the ECE of `meter.confidence`. Guards: `beat_f`, `acc1`, `down_f`, `meter_acc`; every `slow_taken` flip is logged.

Pre-registration (5c). Committed before the first run of the group: look for the commit of the heading
`## G11` with `git log -S'Pre-registration (5c)' -- chart-analyzer/P5-PARAMS.md`. Data: the 838 non-corpus dev tracks
(864 dev tracks less the 26 `corpus` ones, which are reported only and never scored), through
`/Volumes/SSD2T2/tmp/viz-arch/p5/front-cache` (one `Front` per track made at the committed front, shared by every
group: no group moves a front field). Outer folds: `P5-FOLDS.json` (`FOLDS_SHA256` above), nested selection of
`eval select --folds`, 2000 group-bootstrap draws, the preconditions and the outcome table of design 5.1.3 and 5.1.7
(response >= 5 % of the scored tracks, power half-width <= delta, MIN_GAIN 0.002, 4 of 5 folds stable). Each factor is
swept alone from the incumbent of its group (the values listed), one `eval select` per factor and objective;
a joint grid is one decision. Gates in every select: `eval compare` CUR -> RUN (step) and BASE -> RUN (cumulative)
with the O8 drum-cell rule (`--drum-truth`: a drum track changes tempo class only to the Acc1-correct class, which
excludes the slower octave (owner rule C3), loses at most 0.1 beat F against the truth, and the drum-cell beat F
lower bound stays above -0.002), `plan_eval compare` (step and cumulative, when the beats change), the constraints
named below, and the P3b dual gate on every candidate that would otherwise be accepted. A candidate that wins its
objective and fails only the `plan_eval` tempo gate is **not** waived here: it is reported, and its label is
`none (swept, unstable: blocked by the plan_eval tempo gate)` until the Lead rules otherwise. When several factors of a
group are accepted, the combination is run once and gated as one candidate (at most 3 fields change per group). The
accepted values go to the next group as `--set`. The runs are one `eval` each (`--aux --drum-measure --charts-in-run
--synthetic`); raw directories are under `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/<group>/`.

Factor `meter_margin` in {0.3, 0.45, 0.9, 1.2} (0.6). Objective `meter_ece` (ECE of `meter.confidence` read as the probability that the Ballroom style's meter is chosen). Because `meter.confidence` takes part in `keeps_slow_grid` (`slow >= fast`), every flip of `slow_taken` against CUR is listed (row field `slow_taken`), and `beat_f`, `acc1`, `down_f` and `meter_acc` are guards (`eval compare` and a `meter_acc` select).

Results: pending (written after the runs, with the commit of this pre-registration).

## Perf

The `perf_gate` record of Phase 5a (design 6.2): the same driver (`examples/perf_gate.rs`) built over each tree, each
under its own `CARGO_TARGET_DIR` (`--release`). Tracks: the 16 of `bench-tracks.txt` (all dev tracks of the pinned
split), plus the 3 longest dev tracks by file size for the memory runs. 3 complete matrices, interleaved (the trees
rotate), each the best of 5 repetitions per track; the verdict of a cell is the median of its 3 sums. The 3 matrices
are reused unchanged in R2 (`p5a-r2-gates/rss/*-m{1,2,3}.json`). Why that is sound: the R2 time matrix is the R1 data, and
`git diff fa05c2b40..377e8dfa1 -- chart-analyzer/src visualizer/src database/src` is empty (the three crates' `src/` did not
change between the commit that the matrices measured and the R2 head `377e8dfa1`; R2 touched tools, tests and docs only).

### The 5a head against `f57974b46` (all 8 cells; CPU is thread CPU time)

| cell | base wall s | new wall s | wall x | base cpu s | new cpu s | cpu x |
|---|---|---|---|---|---|---|
| bundle_compute_none | 27.20 | 20.20 | 0.742 | 26.57 | 19.46 | 0.732 |
| bundle_compute_some | 26.73 | 19.53 | 0.730 | 26.52 | 19.41 | 0.732 |
| bundle_decode_none | 31.90 | 25.13 | 0.788 | 31.74 | 24.83 | 0.782 |
| bundle_decode_some | 31.87 | 25.16 | 0.789 | 31.58 | 24.88 | 0.788 |
| chart_compute_none | 26.61 | 19.86 | 0.746 | 26.10 | 19.41 | 0.744 |
| chart_compute_some | 26.76 | 20.26 | 0.757 | 26.45 | 19.70 | 0.745 |
| chart_decode_none | 32.08 | 25.45 | 0.793 | 31.52 | 24.76 | 0.786 |
| chart_decode_some | 32.02 | 25.41 | 0.793 | 31.63 | 25.07 | 0.793 |

RESULT: PASS: every cell at 0.73 to 0.79 of `f57974b46` (limit 1.02), CPU and wall. The speedup is the shifted insert in
`median_filter1d` (design 6.1.1); the O7 change is on the scan path, which `perf_gate` does not run.

### The 5a head against `ae587d38e` (Phase 0; chart cells only)

| cell | base wall s | new wall s | wall x | base cpu s | new cpu s | cpu x |
|---|---|---|---|---|---|---|
| chart_compute_none | 28.22 | 19.86 | 0.704 | 27.70 | 19.41 | 0.701 |
| chart_decode_none | 34.05 | 25.45 | 0.747 | 33.52 | 24.76 | 0.739 |

RESULT: PASS (0.70 to 0.75 for compute, 0.74 for with decode).

### Peak memory

Rule (design 2.3 and 6.2, as revised after the R1 reviews): 38 rows, `(19 tracks) x {chart_decode_none,
bundle_decode_none}`, a missing row is an error. Each row is the median of `RSS_REPS=5` fresh processes
(`/usr/bin/time -l`), the trees taking turns inside each repetition. The tracks are the 16 of `bench-tracks.txt` and
the 3 longest dev tracks by audio duration. It passes when (a) the sum of the 38 medians is at most 1.02x that of
`f57974b46` and (b) every row is at most the baseline + max(1 MB, 2 %). Phase 5b restored (b) to this original
pre-registered bound (R2 had loosened it to max(4 MB, 10 %), while the median-of-5 data are inside it: worst row +560 kB). `ae587d38e` is printed for reference and is
not in the exit code (it carries the growth of Phases 1 to 4).

The same binary on the same track varies by 2 to 4 MB from process to process (`f57974b46`, bundle, on
`Chopin_Ballades_1_Zhou06M.wav`: 35776 to 40560 kB over the runs below), which is why a single run, or the lowest of a
few, cannot carry a per-track limit and a median of 5 plus a sum rule does.

All runs of this phase, in order:

| run | method | result |
|---|---|---|
| `perf/run.log` (R1) | one process per row, per-track limit +max(1 MB, 2 %) | FAIL on single rows (the log lists rows 10 to 20 MB over the baseline's single value on short tracks); a single process per row is not a stable measure, see above |
| `perf/rss1` (R1) | lowest of 7 | measurement rerun, same noise |
| `perf/rss2` (R1) | lowest of 7, trees interleaved | sum 901,040 kB against 895,584 kB = 1.0061x; 3 rows over +1 MB (worst +4176 kB) |
| `p5a-r2-gates/rss` (R2) | median of 5, trees interleaved, 38 rows | sum 1,039,408 kB against 1,042,848 kB = **0.9967x**; worst row +560 kB: **PASS** |

(The R2 track set differs from R1's in its 3 longest tracks, now chosen by audio duration, so the sums are not comparable across the two.)

- against `ae587d38e` (reference only, 19 chart rows): 517,440 kB against 466,176 kB = 1.1100x, two rows over +max(1 MB,
  2 %). This is the growth of Phases 1 to 4; the limit is against `f57974b46`.

### The production code of 5b against `377e8dfa1` (R2)

`git diff 377e8dfa1..HEAD -- chart-analyzer/src visualizer/src database/src` read with `cfg(not(test))` (every `#[cfg(test)]` item, the `mod tests` blocks, comments and `probe.rs` left out) has these differences and no other, item by item:

| file | difference in a normal build | runtime effect |
|---|---|---|
| `chart-analyzer/src/lib.rs` | `pub use meter::{MAX_LAG_BEATS, MIN_LAG_BEATS};` | none: a re-export of two constants |
| `chart-analyzer/src/pulse.rs`, `lib.rs` | the file and `pub mod pulse;` are removed (5b-3: the module had no reader) | none: no caller; code removed |
| `chart-analyzer/src/decode.rs`, `Resampler::new` | `let chunk = CHUNK;` before the use, `CHUNK` -> `chunk` in `SincFixedIn::new` | none: a local with the value of the constant |
| `chart-analyzer/src/decode.rs`, `Resampler::push` | `let hold = HELD;` and `HELD` -> `hold` in `release(...)` | none: a local with the value of the constant |
| `chart-analyzer/src/front.rs`, `Stft::push_flat` | `let step = PUSH;` and `PUSH` -> `step` in `x.chunks(...)` | none: a local with the value of the constant |
| `visualizer/src/rhythm.rs`, `BeatTracker::new` | `let history = HISTORY_SECONDS;` and `HISTORY_SECONDS` -> `history` in `odf_len` | none: a local with the value of the constant |
| `visualizer/src/scene/signals.rs` | the three compile-time mirrors: `METER_MIN`, `METER_MAX` are `chart_analyzer::MIN_LAG_BEATS`, `MAX_LAG_BEATS` (2.0 and 7.0), and `CUE_LOCKED` is `crate::switching::FOLLOWED as f64` (0.5); test `the_meter_range_and_the_cue_lock_mirror_their_sources` holds the values | none: same values |
| `visualizer/src/scene/signals.rs` | `CUE_BAR_STRENGTH`, `CUE_IDLE_STRENGTH` are `pub(crate)`; the function `section_cue_strengths` `[1.0, 0.5]` replaces the literals of `cues` | none: same values |
| `visualizer/src/scene/mod.rs` | `mod signals;` is `pub(crate) mod signals;` | none: visibility only |

The three injection wrappers of R1 (`Resampler::with_sizes`, `Stft::push_step`, `BeatTracker::with_history`) no longer exist in a normal build: `with_sizes` and `with_history` are `#[cfg(test)]` functions that set a `#[cfg(test)]` thread-local read by `new`, and `Stft::push_step` is a `#[cfg(test)]` field read in `push_flat`. The strict zero-diff and the 285-D byte check of the R2 gates (`p5b-r2-gates/summary.txt`) are the data for "no change of any output".

Waiver (Phase 5b, `ad8df1136`): the Lead approved a static-equivalence performance waiver for Phase 5b only (the production diff of 5b is the table above: constants into locals, re-exports, `#[inline]` and visibility, with no change of values or of control flow). The waiver does not extend to 5c: the full `perf_gate` is measured at the end of 5c.

