# P5-PARAMS: the Phase 5 record of the `none` rows of `chart-analyzer`

The record that the `evidence` of a row of `P5_MIGRATION` (`tests/ledger.rs`) points to. phase5-design.md (TASK-4.39 Phase 5, v2), section numbers below refer to it.
At Phase 5a this file is a skeleton: each section says what later fills it, and
`tests/ledger.rs` checks that an anchor named as evidence is a heading with text under it. The
only section with data at 5a is `#audit`.

Order of the groups: they run in data-flow order (design 5.1.8), not in numeric order: G1, G6, G2,
G4, G5, G3, G7, G8, G9, G10, G11. No group is revisited. Disclosure of the run order: the sweeps of G11 ran (about 18:15 to 18:16) before those of G10 (about 18:18 to 18:23). This has no effect on a result: G10 accepted no value, so G11's current values are the same as after G10; the CUR runs of all eleven groups agree on `chart_fnv` for all 838 tracks; and G11's `select` rerun on the frozen G10 outputs gives the same result.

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
| `HCDF silence guard` | 1e-9 (`EPS32`; Wave C C1c, after the gate of `curves::harmonic_change`) | a frame under the absolute gate of BS.1770-5 (-70 LUFS) has a zero centroid before the norm is read, so the norm of equation 1 is divided by only where there is sound: on the 864 dev tracks (the charts of `wave-c1c-adhoc/final/none`, raw `wave-c1c-adhoc/guard/analyzer.json`) the smallest chroma norm of a frame over the gate is 1.0003 and the largest under `EPS32` is 0; `EPS32` lies strictly in the gap | `the_absolute_gate_decides_silence_before_the_epsilon_guard` (the gate at 0.5 and 1 times `silent_power`, and the guard at 0.1, 1 and 10 times `EPS32`: the same curve) | 835,105 (the frames over the gate) | 0 |

`tests/data/guard_base.mp3` (3,344 bytes, sha256 `2b0a9e2840370c17731f1630c174ff4eedd5810b466f05d76af3ce89d6931718`, MPEG-2 Layer III, 22,050 Hz mono, 16 kbps, about 1.6 s) is a synthetic file with no third-party content: a 440 Hz sine. It is made, and the same bytes come out of it again (checked 2026-12-14), by `ffmpeg -f lavfi -i "sine=frequency=440:duration=1.6" -ar 22050 -ac 1 -c:a libmp3lame -b:a 16k -write_xing 0 -id3v2_version 0 guard_base.mp3` (ffmpeg 9.0.2 with libmp3lame 4.0, no Xing or ID3 tag). `max_consecutive_decode_errors_guard_bounds` only needs a stream that decodes whole and whose frame headers it can parse to overwrite the data of chosen frames, so the encoder does not matter beyond that; a rebuild with another ffmpeg may give other bytes, which the test accepts as long as the file is a Layer III stream of at least 40 frames.

`EPS` and `EPS32` are `C (contract: compat_v1)` only and carry no guard claim (design 3.2).

### The inline `HCDF silence guard` falls back to residual (Phase 5b-2; Wave C C1c gave it a gate, see below)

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

- `curves.percussive` is made by `percussive_curve` (`back.rs:649-664`), written at `back.rs:868` and `bundle.rs:393`; the player reads it as `ChartState.percussive` (`visualizer/src/chart.rs:1074`) and `MusicValues.percussive` (`scene/inputs.rs:383`). No source of `bind/sources.rs`, no bind of `runtime.toml` and no shipped scene binds `percussive`.
- `curves.brightness` is made by `brightness_curve` (`back.rs:668-687`), written at `back.rs:867`; besides the curve itself only `section_stats` reads it (`bundle.rs:273`, `avg_brightness`), and nothing reads `avg_brightness` (`visualizer/src/chart.rs` and `scene/inputs.rs` only clear or truncate `section_stats`). The player reads the curve as `ChartState.brightness` (`visualizer/src/chart.rs:1073`) and `MusicValues.brightness` (`scene/inputs.rs:382`). No shipped scene or `runtime.toml` bind reads `brightness`.

Neither curve is an input of the beat, tempo, meter, section, stream, lead or loudness code: `back.rs` builds them after those results are fixed, from `f.energy_p`, `f.energy_h`, `f.cent` and `r.loud01`.

| row | value | consumers | what they decide | verdict |
|---|---|---|---|---|
| `Params::percussive_sigma` | 0.1 s | `percussive_curve` (`back.rs:651`), the smoothing of `energy_p` and `energy_h` before their share is taken | the shape of `curves.percussive` only (a share of the sound, 0 to 1). Not read by the analysis and not bound by a shipped scene | passes |
| `Params::bright_low_percentile` | 5 | `brightness_curve` (`back.rs:680`), the low end of the centroid range | the scale of `curves.brightness` and the `avg_brightness` of each section (read by nothing) | passes |
| `Params::bright_high_percentile` | 95 | `brightness_curve` (`back.rs:681`), the high end of the same range | as `bright_low_percentile` | passes |
| `Params::bright_sound` | 0.1 | `brightness_curve` (`back.rs:673`): the frames whose loudness is above it make the range | which frames set the range of `curves.brightness`, not whether a sound or a silence is emitted: the curve has a value in every frame whether it set the range or not | passes |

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
| `N` | chart-analyzer | `src/front.rs:35` | FFT size of the fine STFT (1024): the bin width of every fine spectrum and every band edge in bins: `src/back.rs:36` (cut), `src/front.rs:288` (energy_bins +2), `src/front.rs:370` (new +2), `src/front.rs:655` (make), `src/front.rs:987` (with_params), `src/front.rs:1012` (with_candidates +2), `src/params.rs:498` (validate); examples only: `examples/library_diff.rs:321` (main), `examples/support/params_set.rs:30` (exactly +1), `examples/support/runtime.rs:157` (ab) | no |
| `HOP` | chart-analyzer | `src/front.rs:36` | hop of the fine STFT: the fine frame rate FPS that every time in seconds is converted with: `src/back.rs:36` (cut), `src/front.rs:38` (const), `src/front.rs:987` (with_params), `src/front.rs:1013` (with_candidates +1) | no |
| `CN` | chart-analyzer | `src/front.rs:40` | FFT size of the coarse STFT (4096): the bin width of chroma, timbre and the coarse curves: `src/back.rs:37` (cut), `src/front.rs:836` (new +1), `src/front.rs:988` (with_params) | no |
| `CHOP` | chart-analyzer | `src/front.rs:41` | hop of the coarse STFT: the coarse frame rate CFPS and the `hop` the chart's curves carry: `src/back.rs:37` (cut), `src/back.rs:865` (back_impl), `src/chart.rs:185` (empty), `src/front.rs:43` (const), `src/front.rs:988` (with_params), `src/loudness.rs:173` (push), `src/operators.rs:309` (tonal_centroid_hcdf) | no |
| `EPS` | chart-analyzer | `src/front.rs:45` | guard added to a denominator (f64) in the back end and the sections: `src/back.rs:53` (scale01), `src/back.rs:125` (onset_strength_with +1), `src/back.rs:193` (loudness01), `src/back.rs:266` (period_steered), `src/back.rs:303` (meter_and_downbeats), `src/back.rs:410` (zscore_columns), `src/back.rs:521` (rhythm_with_prior), `src/back.rs:685` (brightness_curve), `src/bundle.rs:303` (band_energy), `src/compat_v1.rs:169` (scale01), `src/compat_v1.rs:197` (onset_strength +1), `src/compat_v1.rs:241` (period_steered), `src/compat_v1.rs:276` (rhythm), `src/compat_v1/tempo.rs:154` (window_acfs +1), `src/compat_v1/tempo.rs:245` (feel), `src/compat_v1/tempo.rs:283` (tempo +2), `src/front.rs:775` (frame), `src/meter.rs:187` (accents +1), `src/meter.rs:289` (onset_levels), `src/meter.rs:428` (search), `src/onset_diag.rs:75` (unit_std), `src/operators.rs:60` (percentile_norm), `src/operators.rs:70` (zscore), `src/operators.rs:180` (run +2), `src/operators.rs:401` (pearson), `src/operators.rs:434` (ks_key_estimate), `src/sections.rs:53` (zscore_f64), `src/sections.rs:121` (novelty +1), `src/sections.rs:277` (sections +1), `src/streams.rs:91` (lead_stream), `src/tempo.rs:174` (feel), `src/tempo.rs:271` (prior_challenger), `src/tempo.rs:336` (tempo_diag_with_prior), `src/tempo.rs:450` (tempo_path +1), `src/tempo.rs:495` (octave_evidence) | no |
| `EPS32` | chart-analyzer | `src/front.rs:47` | guard added to an f32 denominator (HPSS mask, shares) and the silence and flatness tests: `src/back.rs:660` (percussive_curve), `src/diag.rs:81` (song_shares), `src/diag.rs:98` (mid_shares), `src/drum.rs:42` (share), `src/front.rs:271` (is_flat), `src/front.rs:647` (make), `src/front.rs:913` (push +1), `src/operators.rs:248` (tonal_centroid), `src/sections.rs:45` (zscore_f32), `src/streams.rs:69` (lead_stream) | no |
| `BLOCK` | chart-analyzer | `src/front.rs:55` | frames the streaming front end processes at a time (memory only): `src/compat_v1.rs:130` (new), `src/front.rs:957` (default), `src/front.rs:1144` (front_with), `src/lib.rs:161` (analyze_file_bundle_with_prior), `src/lib.rs:197` (analyze_file_with_prior), `src/lib.rs:219` (analyze_file_diag), `src/lib.rs:257` (analyze_source_with), `src/lib.rs:290` (analyze_source_bundle_with); examples only: `examples/diag_measure.rs:450` (front_of_file +1), `examples/diag_measure.rs:834` (cmd_synth), `examples/diag_onset.rs:392` (front_of_file +1) (and 4 more functions) | no |
| `PUSH` | chart-analyzer | `src/front.rs:57` | samples handed to the STFT at a time (memory only): `src/front.rs:224` (push_flat) | no |
| `TIMBRE_BANDS` | chart-analyzer | `src/front.rs:51` | number of log-spaced timbre bands (the array length of the band sums and the DCT): `src/front.rs:691` (band_ranges), `src/front.rs:706` (power_sums_with_scratch +1), `src/front.rs:797` (merged_bands +1), `src/front.rs:853` (new +2) | no |
| `BPM_STEP` | chart-analyzer | `examples/support/pulse.rs:26` | tempo grid step of the diagnostic Fourier tempogram (moved in Phase 5b-3 from `src/pulse.rs`; only examples call it): `examples/support/pulse.rs:70` (tempogram +1), `examples/support/pulse.rs:123` (index +1), `examples/support/pulse.rs:133` (share_at +1), `examples/support/pulse.rs:147` (pulse) | no |
| `HARMONICS` | chart-analyzer | `examples/support/pulse.rs:29` | multiples of the predominant tempo the diagnostic pulse measure counts (moved in Phase 5b-3 from `src/pulse.rs`; only examples call it): `examples/support/pulse.rs:169` (pulse) | no |
| `TIMBRE_COEFFS` | chart-analyzer | `src/front.rs:52` | DCT coefficients the timbre keeps (the array length of the timbre): `src/front.rs:78` (const), `src/front.rs:807` (merged_bands), `src/front.rs:859` (new) | no |
| `MAX_CONSECUTIVE_DECODE_ERRORS` | chart-analyzer | `src/decode.rs:41` | decode errors in a row after which a file is given up: `src/decode.rs:179` (decode_source_with) | no |
| `SINC_LEN` | chart-analyzer | `src/decode.rs:43` | length of the resampler's sinc filter (rubato `SincFixedIn`): `src/decode.rs:331` (new +1) | no |
| `OVERSAMPLING` | chart-analyzer | `src/decode.rs:44` | number of oversampled filters of the resampler: `src/decode.rs:333` (new) | no |
| `CHUNK` | chart-analyzer | `src/decode.rs:46` | input frames per resampler call, and the output pre-allocation: `src/decode.rs:257` (resample +1), `src/decode.rs:319` (new) | no |
| `MIN_SAMPLE_RATE` | chart-analyzer | `src/decode.rs:49` | lowest source sample rate accepted before resampling: `src/decode.rs:322` (new) | no |
| `MAX_SAMPLE_MAGNITUDE` | chart-analyzer | `src/decode.rs:52` | a decoded sample beyond it rejects the file: `src/decode.rs:222` (decode_source_with) | no |
| `HELD` | chart-analyzer | `src/decode.rs:284` | output samples the resampler holds back so that the tail can be trimmed to the exact length: `src/decode.rs:363` (push) | no |
| `MIN_SECONDS` | chart-analyzer | deleted (was `src/back.rs:25` at `f57974b46`) | no consumer found at `f57974b46` (only a doc comment named it); deleted in Phase 5a | no |
| `Params::median_size` | chart-analyzer | `src/params.rs:29` | HPSS median kernel over time (the harmonic median): `src/front.rs:564` (new +1), `src/front.rs:624` (make), `src/params.rs:552` (validate); examples only: `examples/support/front_cache.rs:81` (front_values) | no |
| `Params::median_bins` | chart-analyzer | `src/params.rs:31` | HPSS median kernel over frequency (the percussive median): `src/front.rs:566` (new), `src/front.rs:628` (make), `src/params.rs:557` (validate); examples only: `examples/support/front_cache.rs:82` (front_values) | no |
| `Params::compression` | chart-analyzer | `src/params.rs:33` | log1p compression of the spectral magnitudes: `src/front.rs:567` (new), `src/front.rs:650` (make +2), `src/params.rs:561` (validate); examples only: `examples/support/front_cache.rs:83` (front_values) | no |
| `Params::chroma_range` | chart-analyzer | `src/params.rs:35` | frequency range whose bins vote for a pitch class: `src/front.rs:842` (new), `src/params.rs:562` (validate); examples only: `examples/support/front_cache.rs:95` (front_values) | no |
| `Params::chroma_compression` | chart-analyzer | `src/params.rs:37` | log1p compression before a bin votes for a pitch class: `src/front.rs:873` (new), `src/front.rs:897` (push), `src/params.rs:563` (validate); examples only: `examples/support/front_cache.rs:96` (front_values) | no |
| `Params::timbre_range` | chart-analyzer | `src/params.rs:39` | frequency range split into the timbre's log bands: `src/front.rs:851` (new +1), `src/params.rs:564` (validate); examples only: `examples/support/front_cache.rs:97` (front_values) | no |
| `Params::timbre_floor` | chart-analyzer | `src/params.rs:41` | floor added before the log of a timbre band: `src/front.rs:874` (new), `src/front.rs:922` (push), `src/params.rs:565` (validate); examples only: `examples/support/front_cache.rs:98` (front_values) | no |
| `Params::loud_floor` | chart-analyzer | `src/params.rs:43` | floor added before the log of the frame power (loudness in dB): `src/front.rs:761` (new +1), `src/front.rs:771` (frame), `src/front.rs:932` (push), `src/params.rs:566` (validate); examples only: `examples/support/front_cache.rs:99` (front_values) | no |
| `Params::raw_low` | chart-analyzer | `src/params.rs:45` | band and lag of the raw low-band onset flux (the kick curve): `src/back.rs:69` (odf_streams), `src/compat_v1.rs:266` (rhythm), `src/front.rs:552` (new +1), `src/front.rs:673` (make), `src/front.rs:1107` (finish_all), `src/params.rs:568` (validate); examples only: `examples/support/front_cache.rs:85` (front_values) | no |
| `Params::raw_mid` | chart-analyzer | `src/params.rs:46` | band and lag of the raw mid-band onset flux (the snare curve): `src/back.rs:70` (odf_streams), `src/compat_v1.rs:267` (rhythm), `src/front.rs:553` (new +1), `src/front.rs:674` (make), `src/front.rs:1108` (finish_all), `src/params.rs:569` (validate); examples only: `examples/support/front_cache.rs:86` (front_values) | no |
| `Params::raw_high` | chart-analyzer | `src/params.rs:47` | band and lag of the raw high-band onset flux (the hat curve): `src/back.rs:71` (odf_streams), `src/front.rs:554` (new +1), `src/front.rs:675` (make), `src/front.rs:1109` (finish_all), `src/params.rs:570` (validate); examples only: `examples/support/front_cache.rs:87` (front_values) | no |
| `Params::raw_harmonic` | chart-analyzer | `src/params.rs:49` | band and lag of the harmonic part's onset flux (note onsets): `src/back.rs:72` (odf_streams), `src/front.rs:555` (new +1), `src/front.rs:676` (make), `src/front.rs:1110` (finish_all), `src/params.rs:571` (validate); examples only: `examples/support/front_cache.rs:88` (front_values) | no |
| `Params::band_low` | chart-analyzer | `src/params.rs:51` | band and lag of the whole-spectrum low flux that makes the beat onset strength: `src/back.rs:122` (onset_strength_with), `src/compat_v1.rs:194` (onset_strength), `src/front.rs:556` (new +1), `src/front.rs:677` (make), `src/front.rs:1111` (finish_all), `src/params.rs:572` (validate); examples only: `examples/support/front_cache.rs:89` (front_values) | no |
| `Params::band_mid` | chart-analyzer | `src/params.rs:52` | band and lag of the whole-spectrum mid flux that makes the beat onset strength: `src/back.rs:122` (onset_strength_with), `src/compat_v1.rs:194` (onset_strength), `src/front.rs:557` (new +1), `src/front.rs:678` (make), `src/front.rs:1112` (finish_all), `src/params.rs:573` (validate); examples only: `examples/support/front_cache.rs:90` (front_values) | no |
| `Params::band_high` | chart-analyzer | `src/params.rs:53` | band and lag of the whole-spectrum high flux that makes the beat onset strength: `src/back.rs:122` (onset_strength_with), `src/compat_v1.rs:194` (onset_strength), `src/front.rs:558` (new +1), `src/front.rs:679` (make), `src/front.rs:1113` (finish_all), `src/params.rs:574` (validate); examples only: `examples/support/front_cache.rs:91` (front_values) | no |
| `Params::flux_max_size` | chart-analyzer | `src/params.rs:55` | width of the maximum filter over the earlier frame in every flux (SuperFlux): `src/front.rs:550` (new), `src/params.rs:578` (validate); examples only: `examples/support/front_cache.rs:84` (front_values) | no |
| `Params::energy_low_end` | chart-analyzer | `src/params.rs:58` | edge between the low and mid parts of the percussive energy: `src/front.rs:288` (energy_bins), `src/params.rs:579` (validate +1); examples only: `examples/support/front_cache.rs:92` (front_values) | no |
| `Params::energy_mid_end` | chart-analyzer | `src/params.rs:59` | edge between the mid and high parts of the percussive energy: `src/front.rs:289` (energy_bins), `src/params.rs:580` (validate +1); examples only: `examples/support/front_cache.rs:93` (front_values) | no |
| `Params::energy_high_start` | chart-analyzer | `src/params.rs:60` | start of the high part of the percussive energy: `src/front.rs:290` (energy_bins), `src/params.rs:581` (validate +1); examples only: `examples/support/front_cache.rs:94` (front_values) | no |
| `Params::odf_sigma` | chart-analyzer | `src/params.rs:64` | Gaussian smoothing of each raw onset curve: `src/back.rs:79` (stream_odf), `src/params.rs:588` (validate) | no |
| `Params::scale_percentile` | chart-analyzer | `src/params.rs:66` | percentile that a song's onset curve is scaled to read 1 at: `src/back.rs:83` (stream_odf), `src/params.rs:589` (validate) | no |
| `Params::odf_ceiling` | chart-analyzer | `src/params.rs:68` | cap of the scaled onset curve: `src/back.rs:85` (stream_odf), `src/params.rs:590` (validate) | no |
| `Params::local_seconds` | chart-analyzer | `src/params.rs:70` | window over which a band's level is measured for the beat onset strength: `src/back.rs:120` (onset_strength_with), `src/params.rs:592` (validate) | no |
| `Params::local_floor` | chart-analyzer | `src/params.rs:72` | floor of that local level, as a fraction of the song's mean: `src/back.rs:125` (onset_strength_with), `src/params.rs:596` (validate) | no |
| `Params::clarity_from` | chart-analyzer | `src/params.rs:74` | start of the map from pulse clarity to the 0..1 pulse confidence: `src/back.rs:628` (pulse_confidence), `src/params.rs:597` (validate) | no |
| `Params::clarity_range` | chart-analyzer | `src/params.rs:75` | span of the map from pulse clarity to the 0..1 pulse confidence: `src/back.rs:628` (pulse_confidence), `src/params.rs:598` (validate) | no |
| `Params::min_pulse` | chart-analyzer | `src/params.rs:77` | song pulse under which the song gets no beats (beatless): `src/back.rs:544` (rhythm_with_prior +1), `src/params.rs:599` (validate); examples only: `examples/diag_onset.rs:186` (measure) | no |
| `Params::pulse_percentile` | chart-analyzer | `src/params.rs:79` | percentile of the windows' confidence that is the song's pulse: `src/back.rs:537` (rhythm_with_prior +1), `src/params.rs:600` (validate) | no |
| `Params::skipped_beat` | chart-analyzer | `src/params.rs:81` | gap, in periods, after which the beat path fills a skipped beat: `src/back.rs:239` (find_beats), `src/meter.rs:412` (search), `src/params.rs:601` (validate) | no |
| `Params::half_beat_span` | chart-analyzer | `src/params.rs:84` | beats the half-beat check averages over: `src/back.rs:250` (find_beats +1), `src/params.rs:602` (validate) | no |
| `Params::half_beat_min` | chart-analyzer | deleted (was `src/params.rs:85` at `06f7cda91`) | beats needed before the half-beat check ran; now `half_beat_span / 2`: `src/back.rs:227` (find_beats) | no |
| `Params::bpm_span` | chart-analyzer | `src/params.rs:86` | beats over which the tempo is read back from the beat times: `src/back.rs:554` (rhythm_with_prior +1), `src/meter.rs:757` (build), `src/params.rs:603` (validate) | no |
| `Params::near_frames` | chart-analyzer | `src/params.rs:88` | frames around a beat in which kick, snare and onset strength are read: `src/back.rs:249` (find_beats +1), `src/back.rs:321` (meter_and_downbeats +1), `src/meter.rs:205` (accents +1), `src/meter.rs:288` (onset_levels) | no |
| `Params::meter_min_beats` | chart-analyzer | `src/params.rs:90` | beats needed before a meter is estimated: `src/back.rs:352` (meter_and_downbeats) | no |
| `Params::meters` | chart-analyzer | `src/params.rs:92` | candidate beats per bar and their priors: `src/back.rs:358` (meter_and_downbeats), `src/meter.rs:444` (search +1), `src/params.rs:605` (validate +1) | no |
| `Params::downbeat_weights` | chart-analyzer | `src/params.rs:94` | weights of the four beat features in the downbeat score: `src/back.rs:364` (meter_and_downbeats), `src/meter.rs:220` (accents), `src/params.rs:618` (validate) | no |
| `Params::meter_margin` | chart-analyzer | `src/params.rs:96` | score margin that gives the meter full confidence: `src/back.rs:378` (meter_and_downbeats), `src/meter.rs:780` (build), `src/params.rs:623` (validate) | no |
| `Params::strength_full` | chart-analyzer | `src/params.rs:98` | onset strength at which sound is as likely as not within 50 ms of a beat (the beat strength is 1/2 there): `src/back.rs:403` (beat_strength, read by meter_and_downbeats and meter.rs build), `src/params.rs:622` (validate) | no |
| `Params::percussive_sigma` | chart-analyzer | `src/params.rs:101` | smoothing of the percussive share curve: `src/back.rs:651` (percussive_curve), `src/params.rs:625` (validate) | no |
| `Params::bright_low_percentile` | chart-analyzer | `src/params.rs:103` | low percentile that scales the brightness curve: `src/back.rs:680` (brightness_curve), `src/params.rs:626` (validate +1) | no |
| `Params::bright_high_percentile` | chart-analyzer | `src/params.rs:104` | high percentile that scales the brightness curve: `src/back.rs:681` (brightness_curve), `src/params.rs:627` (validate +1) | no |
| `Params::bright_sound` | chart-analyzer | `src/params.rs:106` | loudness above which a frame counts for the brightness scale: `src/back.rs:673` (brightness_curve), `src/params.rs:633` (validate) | no |
| `Params::loud_top_percentile` | chart-analyzer | `src/params.rs:108` | top of the 0..1 loudness curve (percentile): `src/back.rs:191` (loudness01), `src/params.rs:634` (validate) | no |
| `Params::loud_floor_percentile` | chart-analyzer | `src/params.rs:109` | floor of the 0..1 loudness curve (percentile): `src/back.rs:192` (loudness01), `src/params.rs:635` (validate) | no |
| `Params::loud_range_db` | chart-analyzer | `src/params.rs:110` | widest span of the loudness curve in dB: `src/back.rs:192` (loudness01), `src/params.rs:636` (validate) | no |
| `Params::multiples` | chart-analyzer | `src/params.rs:128` | tempo multiples scored against the autocorrelation, with their weights: `src/params.rs:648` (validate +1), `src/tempo.rs:53` (acf_lags), `src/tempo.rs:101` (tempo_scores) | no |
| `Params::min_bpm` | chart-analyzer | `src/params.rs:129` | slowest tempo searched (the longest lag): `src/meter.rs:592` (plan), `src/params.rs:656` (validate +1), `src/prior.rs:106` (sanitize), `src/tempo.rs:51` (acf_lags), `src/tempo.rs:92` (tempo_lags) | no |
| `Params::max_bpm` | chart-analyzer | `src/params.rs:130` | fastest tempo searched (the shortest lag): `src/meter.rs:593` (plan), `src/params.rs:657` (validate +2), `src/prior.rs:106` (sanitize), `src/tempo.rs:92` (tempo_lags) | no |
| `Params::prior_bpm` | chart-analyzer | `src/params.rs:133` | centre of the log-tempo prior: `src/params.rs:673` (validate), `src/tempo.rs:289` (prior_challenger), `src/tempo.rs:322` (tempo_diag_with_prior) | no |
| `Params::tempo_win` | chart-analyzer | `src/params.rs:135` | window of the tempo autocorrelation: `src/params.rs:675` (validate), `src/tempo.rs:27` (tempo_window) | no |
| `Params::tempo_step` | chart-analyzer | `src/params.rs:136` | step between tempo windows: `src/params.rs:680` (validate), `src/tempo.rs:64` (window_acfs), `src/tempo.rs:518` (window_dt) | no |
| `Params::feel_win` | chart-analyzer | `src/params.rs:138` | window of the feel (modulation spectrum) measure: `src/params.rs:685` (validate), `src/tempo.rs:138` (feel) | no |
| `Params::feel_step` | chart-analyzer | `src/params.rs:139` | step between feel windows: `src/params.rs:690` (validate), `src/tempo.rs:139` (feel) | no |
| `Params::feel_band` | chart-analyzer | `src/params.rs:141` | modulation band (Hz) the feel is read from: `src/params.rs:694` (validate), `src/tempo.rs:144` (feel) | no |
| `Params::feel_fast` | chart-analyzer | `src/params.rs:144` | feel (Hz) from which a song counts as fast in the octave choice: `src/params.rs:695` (validate), `src/tempo.rs:357` (tempo_diag_with_prior); examples only: `examples/diag_report.rs:222` (tau_report) | no |
| `Params::fast_below` | chart-analyzer | `src/params.rs:145` | tempo under which a fast-feeling song is moved to the double octave: `src/params.rs:696` (validate), `src/tempo.rs:357` (tempo_diag_with_prior) | no |
| `Params::double_tolerance` | chart-analyzer | deleted (was `src/params.rs:147` at `bac2fbeff`) | how near twice a tempo had to be to count as its octave; now the octave is a lag the search has, within half a frame of `min_bpm`/`max_bpm`'s range: `src/tempo.rs:285` (prior_challenger +1), `src/tempo.rs:365` (tempo_diag_with_prior), `src/tempo.rs:508` (octave_evidence +1) | no |
| `Params::tempo_change` | chart-analyzer | `src/params.rs:148` | cost of a tempo change in the Viterbi tempo path: `src/params.rs:697` (validate), `src/tempo.rs:525` (viterbi) | no |
| `Params::anchor_width` | chart-analyzer | `src/params.rs:150` | width, in octaves, of the pull towards the home tempo in that path: `src/params.rs:698` (validate), `src/tempo.rs:438` (tempo_path) | no |
| `Params::evidence_floor` | chart-analyzer | `src/params.rs:152` | floor of the evidence before its log in that path: `src/params.rs:700` (validate), `src/tempo.rs:452` (tempo_path) | no |
| `Params::beat_tightness` | chart-analyzer | `src/params.rs:154` | tightness of the beat path's period penalty (dynamic programming): `src/back.rs:230` (find_beats), `src/meter.rs:406` (search), `src/params.rs:704` (validate); examples only: `examples/diag_measure.rs:321` (measure_front), `examples/diag_onset.rs:192` (measure), `examples/support/measure_report.rs:489` (sec_m2) | no |
| `Params::loud_weight` | chart-analyzer | `src/params.rs:158` | weight of loudness against chroma and timbre in the section features: `src/params.rs:706` (validate), `src/sections.rs:77` (feature_stack) | no |
| `Params::compare_seconds` | chart-analyzer | `src/params.rs:162` | length of the section novelty kernel in seconds: `src/params.rs:707` (validate), `src/sections.rs:202` (kernel_and_minlen) | no |
| `Params::min_kernel` | chart-analyzer | `src/params.rs:163` | smallest section novelty kernel in units: `src/params.rs:708` (validate), `src/sections.rs:201` (kernel_and_minlen) | no |
| `Params::section_seconds` | chart-analyzer | `src/params.rs:166` | shortest distance between section cuts in seconds: `src/params.rs:709` (validate), `src/sections.rs:205` (kernel_and_minlen) | no |
| `Params::min_section_units` | chart-analyzer | `src/params.rs:167` | shortest distance between section cuts in units: `src/params.rs:710` (validate), `src/sections.rs:204` (kernel_and_minlen) | no |
| `Params::section_threshold` | chart-analyzer | `src/params.rs:169` | novelty peak height that makes a section cut: `src/params.rs:711` (validate), `src/sections.rs:253` (sections) | no |
| `Params::seconds_per_section` | chart-analyzer | `src/params.rs:171` | most section cuts: one per this many seconds of the song: `src/params.rs:712` (validate), `src/sections.rs:259` (sections) | no |
| `Params::snap_confidence` | chart-analyzer | `src/params.rs:173` | meter confidence from which section cuts snap to downbeats: `src/params.rs:713` (validate), `src/sections.rs:264` (sections) | no |
| `Params::half_second` | chart-analyzer | `src/params.rs:175` | section unit, in seconds, when the song has no beats: `src/params.rs:715` (validate), `src/sections.rs:228` (sections) | no |
| `Params::same_section` | chart-analyzer | `src/params.rs:177` | similarity from which a section repeats an earlier one: `src/params.rs:720` (validate), `src/sections.rs:294` (sections) | no |
| `Params::phrase_unit` | chart-analyzer | `src/params.rs:180` | unit, in seconds, of the phrase analysis: `src/params.rs:725` (validate), `src/sections.rs:372` (phrase_starts) | no |
| `Params::phrase_kernel` | chart-analyzer | `src/params.rs:181` | novelty kernel width of the phrase starts: `src/params.rs:729` (validate), `src/sections.rs:378` (phrase_starts) | no |
| `Params::phrase_radius` | chart-analyzer | `src/params.rs:182` | peak radius of the phrase starts: `src/sections.rs:379` (phrase_starts) | no |
| `Params::phrase_threshold` | chart-analyzer | `src/params.rs:183` | peak height of a phrase start: `src/params.rs:730` (validate), `src/sections.rs:379` (phrase_starts) | no |
| `Params::phrase_min_loudness` | chart-analyzer | deleted (was `src/params.rs:184` at `c0ae77750`) | loudness under which a phrase start was dropped; now a phrase starts where the song has sound, that is where the momentary loudness is over the Tech 3342 relative gate (`SongLoudness::voiced`): `src/sections.rs` (phrase_starts) | no |
| `Params::pick_gaps` | chart-analyzer | `src/params.rs:187` | least gap between picked onsets of the low, mid, high and harmonic streams: `src/back.rs:450` (rhythm_with_prior +1), `src/back.rs:807` (back_impl +4), `src/diag.rs:144` (diagnostics), `src/params.rs:732` (validate); examples only: `examples/diag_measure.rs:202` (weight_a), `examples/diag_measure.rs:238` (measure_front +5), `examples/diag_onset.rs:165` (measure +2) (and 2 more functions) | no |
| `Params::pick_delta` | chart-analyzer | `src/params.rs:190` | how far a picked onset stands over the local mean: `src/params.rs:735` (validate), `src/streams.rs:28` (pick) | no |
| `Params::pick_average` | chart-analyzer | `src/params.rs:191` | span of the local mean around a picked onset: `src/params.rs:737` (validate), `src/streams.rs:27` (pick) | no |
| `Params::pick_floor` | chart-analyzer | `src/params.rs:192` | weakest onset kept by the picker and by the drum relabel: `src/drum.rs:219` (relabel), `src/params.rs:741` (validate), `src/streams.rs:28` (pick); examples only: `examples/diag_measure.rs:210` (kept), `examples/diag_pulse_report.rs:1456` (simulate), `examples/diag_pulse_report.rs:1526` (sec_relabel) (and 1 more functions) | no |
| `Params::min_lead` | chart-analyzer | `src/params.rs:194` | shortest lead-stream span before it is merged: `src/params.rs:742` (validate), `src/streams.rs:134` (lead_stream) | no |
| `Params::lead_step` | chart-analyzer | `src/params.rs:196` | time step of the lead stream: `src/params.rs:744` (validate), `src/streams.rs:100` (lead_stream) | no |
| `Params::busy_sigma` | chart-analyzer | `src/params.rs:198` | smoothing of the activity that weighs a stream's share of the lead: `src/params.rs:748` (validate), `src/streams.rs:81` (lead_stream) | no |
| `Params::busy_percentile` | chart-analyzer | `src/params.rs:200` | reference percentile of that activity: `src/params.rs:749` (validate), `src/streams.rs:86` (lead_stream) | no |
| `Params::busy_ceiling` | chart-analyzer | `src/params.rs:201` | cap of that activity: `src/params.rs:750` (validate), `src/streams.rs:91` (lead_stream) | no |
| `Params::share_sigma` | chart-analyzer | `src/params.rs:203` | smoothing of a stream's share of the onsets: `src/params.rs:751` (validate), `src/streams.rs:62` (lead_stream) | no |
| `Params::share_power` | chart-analyzer | `src/params.rs:204` | exponent of a stream's share: `src/params.rs:752` (validate), `src/streams.rs:64` (lead_stream) | no |
| `Params::share_base` | chart-analyzer | `src/params.rs:206` | floor of a stream's share: `src/params.rs:753` (validate), `src/streams.rs:90` (lead_stream) | no |
| `Params::silence` | chart-analyzer | deleted (was `src/params.rs:209` at `c0ae77750`) | loudness under which no stream led; now none leads where the song has no sound (`SongLoudness::voiced`): `src/streams.rs` (lead_stream) | no |
| `Params::min_salience` | chart-analyzer | `src/params.rs:208` | lowest salience with which a stream can lead: `src/params.rs:754` (validate), `src/streams.rs:106` (lead_stream) | no |
| `Params::takeover_ratio` | chart-analyzer | `src/params.rs:210` | how much a challenger must beat the lead stream by to take over: `src/params.rs:755` (validate), `src/streams.rs:109` (lead_stream) | no |
| `Params::takeover_steps` | chart-analyzer | `src/params.rs:211` | steps in a row a challenger must lead to take over: `src/params.rs:756` (validate), `src/streams.rs:112` (lead_stream) | no |
| `Params::lead_sound` | chart-analyzer | deleted (was `src/params.rs:215` at `c0ae77750`) | loudness above which a frame counted for the lead stream; now where the song has sound (`SongLoudness::voiced`): `src/streams.rs` (lead_stream) | no |
| `tempo lag window` | chart-analyzer | `src/tempo.rs:52` | how long the autocorrelation is kept; `window_acfs` (tempo.rs, line 62) calls `acf_lags` at line 64: `src/tempo.rs:52` (acf_lags: the clarity reads up to 2 lag_max + 2), `src/tempo.rs:54` (acf_lags: a multiple reaches round(m lag_max) + 0.5 (m - 1)) | no |
| `multiple search half-width` | chart-analyzer | `src/tempo.rs:102` | how wide a search around a multiple m of the lag is: `src/tempo.rs:102` (tempo_scores: the search radius around a multiple of a lag), `src/tempo.rs:54` (acf_lags: the same radius for the room beyond the longest multiple) | no |
| `clarity peak half-width` | chart-analyzer | `src/tempo.rs:398` | how a window's pulse clarity is read from its autocorrelation: `src/tempo.rs:398` (tempo_diag_with_prior: the best autocorrelation within 2 frames of the half, period and double) | no |
| `beat tail` | chart-analyzer | `src/tempo.rs:588` | where the beat path ends: `src/tempo.rs:588` (dp_beats: the beat path ends at the best score in the last 2 periods) | no |
| `spectral flux lag` | chart-analyzer | `src/front.rs:419` | the lag of the spectral flux that `feel` is measured from: `src/front.rs:411` (push_spectral_flux: the first 2 frames have no flux), `src/front.rs:419` (push_spectral_flux: each frame is compared with the one 2 before) | no |
| `section smoothing` | chart-analyzer | `src/sections.rs:335` | how the section features are smoothed: `src/sections.rs:335` (smooth: uniform filter of 2 units over each feature; `smooth` is called from `sections`) | no |
| `novelty taper` | chart-analyzer | `src/sections.rs:128` | the width of the novelty kernel's taper: `src/sections.rs:128` (novelty: the Gaussian taper of the checkerboard kernel; `novelty` is read by `sections` and `phrase_starts`) | no |
| `pick minimum average window` | chart-analyzer | `src/streams.rs:27` | the smallest averaging window of the onset peak picker: `src/streams.rs:27` (pick: the averaging window of the peak picker is at least 3 frames) | no |
| `HCDF silence guard` | chart-analyzer | `src/operators.rs:248` | what counts as digital silence for the harmonic change curve: `src/operators.rs:248` (tonal_centroid: a chroma whose L1 norm is under EPS32 has a zero centroid; reached through `curves::harmonic_change` (curves.rs, line 29)) | no |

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

Results (5c; pre-registration commit `ec9a9f1a4`; all runs on the 838 non-corpus dev tracks, nested 5-fold grouped OOF with `P5-FOLDS.json`).



#### `local_seconds`

Objective `beat_f`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G1/` (runs in `local_seconds/`, select output `local_seconds.beat_f.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.7345 | – | – | – | – | – |
| 1.5 | 0.7265 | -0.0080 [-0.0160, -0.0003] | FAIL (72 lines) | FAIL (73 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 2.25 | 0.7295 | -0.0050 [-0.0104, +0.0002] | FAIL (51 lines) | FAIL (52 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 4.5 | 0.7436 | +0.0091 [+0.0035, +0.0156] | FAIL (56 lines) | FAIL (55 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 6 | 0.7434 | +0.0089 [+0.0023, +0.0155] | FAIL (78 lines) | FAIL (77 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |

- DECISION: REJECT local_seconds (keep the current value; failed rules: 1.5: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 2.25: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 4.5: eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN
- Nested selection (beat_f, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 3, 4, 3, 4, 3; final choice: 3; folds that chose it: 3/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (14.5 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (709 groups in 20 cells).
- TOST 1.5 vs current within +-0.005: false (out-of-fold gain -0.0080, 90 % half-width 0.0065)
- TOST 2.25 vs current within +-0.005: false (out-of-fold gain -0.0050, 90 % half-width 0.0046)
- TOST 4.5 vs current within +-0.005: false (out-of-fold gain +0.0091, 90 % half-width 0.0052)
- TOST 6 vs current within +-0.005: false (out-of-fold gain +0.0089, 90 % half-width 0.0058)
- Outcome by the nested protocol: none (underpowered: beat_f, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 1.5: x1.192; 2.25: x1.209; 4.5: x1.219; 6: x1.224.

#### `local_floor`

Objective `beat_f`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G1/` (runs in `local_floor/`, select output `local_floor.beat_f.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.7345 | – | – | – | – | – |
| 0.05 | 0.7345 | +0.0000 [-0.0000, +0.0001] | PASS | PASS | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 0.075 | 0.7345 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 0.15 | 0.7345 | +0.0000 [-0.0000, +0.0001] | PASS | PASS | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 0.2 | 0.7344 | -0.0001 [-0.0006, +0.0003] | FAIL (6 lines) | FAIL (6 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT local_floor (keep the current value; failed rules: 0.05: objective (rung 3: lower bound > 0.002), eligible, plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 0.075: objective (rung 3: lower bound > 0.002), eligible, plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 0.15: objective (rung 3: lower bound > 0.002), eligible, plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 0.2: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval
- Nested selection (beat_f, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 0.05 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 0.075 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 0.15 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0001)
- TOST 0.2 vs current within +-0.005: true (out-of-fold gain -0.0001, 90 % half-width 0.0004)
- Outcome by the nested protocol: none (no response: beat_f, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 0.05: x1.220; 0.075: x1.236; 0.15: x1.281; 0.2: x1.266.

Verdicts:

| param | label | why |
|---|---|---|
| `Params::local_seconds` | none (underpowered) | 14.5 % of the out-of-fold tracks change. 4.5 gains +0.0091 [+0.0035, +0.0156] and 6 gains +0.0089 [+0.0023, +0.0155], both above MIN_GAIN 0.002, but the 90 % half-widths (0.0052 and 0.0058) are above 0.005 (the precondition `underpowered`), only 3 of 5 folds choose one value, and every candidate fails the `eval compare` step and cumulative gates (56 and 78 lines), `plan_eval` and `same_beat_presence`; the incumbent stays |
| `Params::local_floor` | none (no response) | 0.0 % of the tracks change at the chosen values |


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

Results (5c; pre-registration commit `ec9a9f1a4`; all runs on the 838 non-corpus dev tracks, nested 5-fold grouped OOF with `P5-FOLDS.json`).



#### `min_max_bpm`

Objective `acc2`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G2/` (runs in `min_max_bpm/`, select output `min_max_bpm.acc2.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.8966 | – | – | – | – | – |
| min_bpm=40, max_bpm=200 | 0.8918 | -0.0048 [-0.0131, +0.0047] | FAIL (24 lines) | FAIL (24 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| min_bpm=40, max_bpm=215 | 0.8966 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| min_bpm=40, max_bpm=250 | 0.8981 | +0.0016 [-0.0056, +0.0074] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=40, max_bpm=280 | 0.8970 | +0.0005 [-0.0071, +0.0063] | FAIL (21 lines) | FAIL (21 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=45, max_bpm=200 | 0.8918 | -0.0048 [-0.0132, +0.0046] | FAIL (24 lines) | FAIL (24 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| min_bpm=45, max_bpm=215 | 0.8966 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| min_bpm=45, max_bpm=250 | 0.8981 | +0.0016 [-0.0057, +0.0074] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=45, max_bpm=280 | 0.8970 | +0.0005 [-0.0069, +0.0064] | FAIL (21 lines) | FAIL (21 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=55, max_bpm=200 | 0.8918 | -0.0048 [-0.0135, +0.0042] | FAIL (24 lines) | FAIL (24 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| min_bpm=55, max_bpm=215 | 0.8966 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| min_bpm=55, max_bpm=250 | 0.8981 | +0.0016 [-0.0056, +0.0074] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=55, max_bpm=280 | 0.8970 | +0.0005 [-0.0066, +0.0070] | FAIL (21 lines) | FAIL (21 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=60, max_bpm=200 | 0.8918 | -0.0048 [-0.0133, +0.0044] | FAIL (24 lines) | FAIL (24 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| min_bpm=60, max_bpm=215 | 0.8966 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| min_bpm=60, max_bpm=250 | 0.8981 | +0.0016 [-0.0054, +0.0074] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=60, max_bpm=280 | 0.8970 | +0.0005 [-0.0073, +0.0064] | FAIL (21 lines) | FAIL (21 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |

- DECISION: REJECT min_max_bpm (keep the current value; failed rules: min_bpm=40, max_bpm=200: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); min_bpm=40, max_bpm=215: objective (rung 3: lower bound > 0.002), eligible; min_bpm=40, max_bpm=250: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; m
- Nested selection (acc2, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (709 groups in 20 cells).
- TOST min_bpm=40, max_bpm=200 vs current within +-0.005: false (out-of-fold gain -0.0048, 90 % half-width 0.0074)
- TOST min_bpm=40, max_bpm=215 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST min_bpm=40, max_bpm=250 vs current within +-0.005: false (out-of-fold gain +0.0016, 90 % half-width 0.0053)
- TOST min_bpm=40, max_bpm=280 vs current within +-0.005: false (out-of-fold gain +0.0005, 90 % half-width 0.0060)
- TOST min_bpm=45, max_bpm=200 vs current within +-0.005: false (out-of-fold gain -0.0048, 90 % half-width 0.0076)
- TOST min_bpm=45, max_bpm=215 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST min_bpm=45, max_bpm=250 vs current within +-0.005: false (out-of-fold gain +0.0016, 90 % half-width 0.0051)
- TOST min_bpm=45, max_bpm=280 vs current within +-0.005: false (out-of-fold gain +0.0005, 90 % half-width 0.0058)
- TOST min_bpm=55, max_bpm=200 vs current within +-0.005: false (out-of-fold gain -0.0048, 90 % half-width 0.0076)
- TOST min_bpm=55, max_bpm=215 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST min_bpm=55, max_bpm=250 vs current within +-0.005: false (out-of-fold gain +0.0016, 90 % half-width 0.0054)
- TOST min_bpm=55, max_bpm=280 vs current within +-0.005: false (out-of-fold gain +0.0005, 90 % half-width 0.0058)
- TOST min_bpm=60, max_bpm=200 vs current within +-0.005: false (out-of-fold gain -0.0048, 90 % half-width 0.0075)
- TOST min_bpm=60, max_bpm=215 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST min_bpm=60, max_bpm=250 vs current within +-0.005: false (out-of-fold gain +0.0016, 90 % half-width 0.0053)
- TOST min_bpm=60, max_bpm=280 vs current within +-0.005: false (out-of-fold gain +0.0005, 90 % half-width 0.0057)
- Outcome by the nested protocol: none (no response: acc2, 16 candidates)

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G2/` (runs in `min_max_bpm/`, select output `min_max_bpm.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| min_bpm=40, max_bpm=200 | 0.6415 | +0.0082 [-0.0021, +0.0191] | FAIL (24 lines) | FAIL (24 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| min_bpm=40, max_bpm=215 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| min_bpm=40, max_bpm=250 | 0.6259 | -0.0074 [-0.0161, -0.0010] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=40, max_bpm=280 | 0.6259 | -0.0074 [-0.0160, -0.0010] | FAIL (21 lines) | FAIL (21 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=45, max_bpm=200 | 0.6415 | +0.0082 [-0.0021, +0.0195] | FAIL (24 lines) | FAIL (24 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| min_bpm=45, max_bpm=215 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| min_bpm=45, max_bpm=250 | 0.6259 | -0.0074 [-0.0160, -0.0010] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=45, max_bpm=280 | 0.6259 | -0.0074 [-0.0164, -0.0010] | FAIL (21 lines) | FAIL (21 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=55, max_bpm=200 | 0.6415 | +0.0082 [-0.0020, +0.0192] | FAIL (24 lines) | FAIL (24 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| min_bpm=55, max_bpm=215 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| min_bpm=55, max_bpm=250 | 0.6259 | -0.0074 [-0.0160, -0.0010] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=55, max_bpm=280 | 0.6259 | -0.0074 [-0.0163, -0.0010] | FAIL (21 lines) | FAIL (21 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=60, max_bpm=200 | 0.6415 | +0.0082 [-0.0018, +0.0191] | FAIL (24 lines) | FAIL (24 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| min_bpm=60, max_bpm=215 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| min_bpm=60, max_bpm=250 | 0.6259 | -0.0074 [-0.0160, -0.0010] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| min_bpm=60, max_bpm=280 | 0.6259 | -0.0074 [-0.0160, -0.0010] | FAIL (21 lines) | FAIL (21 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |

- DECISION: REJECT min_max_bpm (keep the current value; failed rules: min_bpm=40, max_bpm=200: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); min_bpm=40, max_bpm=215: objective (rung 3: lower bound > 0.002), eligible; min_bpm=40, max_bpm=250: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; m
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 5, 0, 0; final choice: 0; folds that chose it: 4/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (1.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (709 groups in 20 cells).
- TOST min_bpm=40, max_bpm=200 vs current within +-0.005: false (out-of-fold gain +0.0082, 90 % half-width 0.0088)
- TOST min_bpm=40, max_bpm=215 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST min_bpm=40, max_bpm=250 vs current within +-0.005: false (out-of-fold gain -0.0074, 90 % half-width 0.0061)
- TOST min_bpm=40, max_bpm=280 vs current within +-0.005: false (out-of-fold gain -0.0074, 90 % half-width 0.0063)
- TOST min_bpm=45, max_bpm=200 vs current within +-0.005: false (out-of-fold gain +0.0082, 90 % half-width 0.0088)
- TOST min_bpm=45, max_bpm=215 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST min_bpm=45, max_bpm=250 vs current within +-0.005: false (out-of-fold gain -0.0074, 90 % half-width 0.0066)
- TOST min_bpm=45, max_bpm=280 vs current within +-0.005: false (out-of-fold gain -0.0074, 90 % half-width 0.0066)
- TOST min_bpm=55, max_bpm=200 vs current within +-0.005: false (out-of-fold gain +0.0082, 90 % half-width 0.0090)
- TOST min_bpm=55, max_bpm=215 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST min_bpm=55, max_bpm=250 vs current within +-0.005: false (out-of-fold gain -0.0074, 90 % half-width 0.0068)
- TOST min_bpm=55, max_bpm=280 vs current within +-0.005: false (out-of-fold gain -0.0074, 90 % half-width 0.0061)
- TOST min_bpm=60, max_bpm=200 vs current within +-0.005: false (out-of-fold gain +0.0082, 90 % half-width 0.0091)
- TOST min_bpm=60, max_bpm=215 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST min_bpm=60, max_bpm=250 vs current within +-0.005: false (out-of-fold gain -0.0074, 90 % half-width 0.0063)
- TOST min_bpm=60, max_bpm=280 vs current within +-0.005: false (out-of-fold gain -0.0074, 90 % half-width 0.0065)
- Outcome by the nested protocol: none (no response: acc1, 16 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 40,max_bpm=200: x1.029; 40,max_bpm=215: x1.034; 40,max_bpm=250: x1.034; 40,max_bpm=280: x1.035; 45,max_bpm=200: x1.019; 45,max_bpm=215: x1.025; 45,max_bpm=250: x1.014; 45,max_bpm=280: x1.035; 55,max_bpm=200: x1.013; 55,max_bpm=215: x1.020; 55,max_bpm=250: x1.040; 55,max_bpm=280: x1.025; 60,max_bpm=200: x1.027; 60,max_bpm=215: x1.026; 60,max_bpm=250: x1.023; 60,max_bpm=280: x1.025.

Verdicts:

| param | label | why |
|---|---|---|
| `Params::min_bpm` | none (no response) | the 4 x 4 joint grid (incl. madmom 40/250 and 55/215) changes 1.0 % (acc1) and 0.0 % (acc2) of the out-of-fold tracks |
| `Params::max_bpm` | none (no response) | same joint grid |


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

Results (5c; pre-registration commit `ec9a9f1a4`; all runs on the 838 non-corpus dev tracks, nested 5-fold grouped OOF with `P5-FOLDS.json`).



#### `prior_bpm`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G3/` (runs in `prior_bpm/`, select output `prior_bpm.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 100 | 0.6102 | -0.0231 [-0.0518, +0.0059] | FAIL (85 lines) | FAIL (86 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 120 | 0.6196 | -0.0136 [-0.0372, +0.0115] | FAIL (77 lines) | FAIL (78 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 160 | 0.5455 | -0.0877 [-0.1136, -0.0616] | FAIL (107 lines) | FAIL (107 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 180 | 0.5259 | -0.1073 [-0.1354, -0.0819] | FAIL (131 lines) | FAIL (131 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |

- DECISION: REJECT prior_bpm (keep the current value; failed rules: 100: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 120: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 160: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), 
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (709 groups in 20 cells).
- TOST 100 vs current within +-0.005: false (out-of-fold gain -0.0231, 90 % half-width 0.0248)
- TOST 120 vs current within +-0.005: false (out-of-fold gain -0.0136, 90 % half-width 0.0202)
- TOST 160 vs current within +-0.005: false (out-of-fold gain -0.0877, 90 % half-width 0.0197)
- TOST 180 vs current within +-0.005: false (out-of-fold gain -0.1073, 90 % half-width 0.0226)
- Outcome by the nested protocol: none (underpowered: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 100: x1.029; 120: x1.022; 160: x1.021; 180: x1.024.

#### `feel_fast`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G3/` (runs in `feel_fast/`, select output `feel_fast.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 11.6 | 0.6651 | +0.0318 [+0.0191, +0.0430] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 2.9 | 0.5368 | -0.0965 [-0.1215, -0.0719] | FAIL (110 lines) | FAIL (110 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 4.35 | 0.5560 | -0.0773 [-0.1025, -0.0526] | FAIL (94 lines) | FAIL (94 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 8.7 | 0.6651 | +0.0318 [+0.0195, +0.0433] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT feel_fast (keep the current value; failed rules: 11.6: step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 2.9: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 4.35: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cu
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 1, 1, 1, 1, 1; final choice: 1; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (3.7 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (709 groups in 20 cells).
- TOST 11.6 vs current within +-0.005: false (out-of-fold gain +0.0318, 90 % half-width 0.0098)
- TOST 2.9 vs current within +-0.005: false (out-of-fold gain -0.0965, 90 % half-width 0.0214)
- TOST 4.35 vs current within +-0.005: false (out-of-fold gain -0.0773, 90 % half-width 0.0205)
- TOST 8.7 vs current within +-0.005: false (out-of-fold gain +0.0318, 90 % half-width 0.0101)
- Outcome by the nested protocol: none (underpowered: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 11.6: x1.017; 2.9: x1.019; 4.35: x1.017; 8.7: x1.034.

#### `fast_below`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G3/` (runs in `fast_below/`, select output `fast_below.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 162 | 0.6307 | -0.0026 [-0.0108, +0.0048] | FAIL (32 lines) | FAIL (32 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 216 | 0.6307 | -0.0026 [-0.0114, +0.0047] | FAIL (32 lines) | FAIL (32 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 54 | 0.6651 | +0.0318 [+0.0191, +0.0430] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 81 | 0.6651 | +0.0318 [+0.0202, +0.0435] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT fast_below (keep the current value; failed rules: 162: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 216: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 54: step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 81: eligi
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 3, 3, 3, 3, 3; final choice: 3; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (3.7 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (709 groups in 20 cells).
- TOST 162 vs current within +-0.005: false (out-of-fold gain -0.0026, 90 % half-width 0.0066)
- TOST 216 vs current within +-0.005: false (out-of-fold gain -0.0026, 90 % half-width 0.0063)
- TOST 54 vs current within +-0.005: false (out-of-fold gain +0.0318, 90 % half-width 0.0099)
- TOST 81 vs current within +-0.005: false (out-of-fold gain +0.0318, 90 % half-width 0.0103)
- Outcome by the nested protocol: none (no response: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 162: x1.024; 216: x1.050; 54: x1.021; 81: x1.026.

Verdicts:

| param | label | why |
|---|---|---|
| `Params::prior_bpm` | none (underpowered) | the values change tracks, but the half-width is above 0.005 and no value beats the incumbent |
| `Params::feel_fast` | none (underpowered) | 3.7 % of the tracks change at the chosen value. 11.6 (and 8.7) gains +0.0318 [+0.0191, +0.0430] in 5 of 5 folds, but the half-width is 0.0098 to 0.0101 (`underpowered`), and the same 15 gate lines (O8 drum-track beat F drop, tempo class) and `plan_eval` fail; it is the same 3.7 % of tracks as `feel_band` 0.5 to 6 and `fast_below` 54 and 81 |
| `Params::fast_below` | none (no response) | 3.7 % of the tracks change, below the 5 % response bar, so the nested protocol stops with `no response`; 54 and 81 give +0.0318 [+0.0191, +0.0430] on those tracks (the same tracks as `feel_fast`), with a half-width of 0.0099 and 0.0103 and the same O8 drum-track and `plan_eval` failures |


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

Results (5c; pre-registration commit `ec9a9f1a4`; all runs on the 838 non-corpus dev tracks, nested 5-fold grouped OOF with `P5-FOLDS.json`).



#### `tempo_win`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G4/` (runs in `tempo_win/`, select output `tempo_win.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 12 | 0.6313 | -0.0019 [-0.0167, +0.0136] | FAIL (72 lines) | FAIL (73 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 16 | 0.6287 | -0.0045 [-0.0206, +0.0120] | FAIL (87 lines) | FAIL (88 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 4 | 0.5660 | -0.0672 [-0.0896, -0.0460] | FAIL (104 lines) | FAIL (103 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 6 | 0.6153 | -0.0180 [-0.0309, -0.0063] | FAIL (82 lines) | FAIL (82 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |

- DECISION: REJECT tempo_win (keep the current value; failed rules: 12: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 16: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 4: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumu
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (709 groups in 20 cells).
- TOST 12 vs current within +-0.005: false (out-of-fold gain -0.0019, 90 % half-width 0.0126)
- TOST 16 vs current within +-0.005: false (out-of-fold gain -0.0045, 90 % half-width 0.0137)
- TOST 4 vs current within +-0.005: false (out-of-fold gain -0.0672, 90 % half-width 0.0190)
- TOST 6 vs current within +-0.005: false (out-of-fold gain -0.0180, 90 % half-width 0.0101)
- Outcome by the nested protocol: none (underpowered: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 12: x1.102; 16: x1.071; 4: x1.051; 6: x1.093.

#### `tempo_step`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G4/` (runs in `tempo_step/`, select output `tempo_step.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 0.5 | 0.6287 | -0.0046 [-0.0091, -0.0011] | FAIL (39 lines) | FAIL (40 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 0.75 | 0.6311 | -0.0022 [-0.0055, +0.0000] | FAIL (30 lines) | FAIL (30 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 1.5 | 0.6323 | -0.0009 [-0.0066, +0.0048] | FAIL (39 lines) | FAIL (37 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 2 | 0.6309 | -0.0023 [-0.0102, +0.0045] | FAIL (29 lines) | FAIL (28 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |

- DECISION: REJECT tempo_step (keep the current value; failed rules: 0.5: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 0.75: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 1.5: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (709 groups in 20 cells).
- TOST 0.5 vs current within +-0.005: false (out-of-fold gain -0.0046, 90 % half-width 0.0038)
- TOST 0.75 vs current within +-0.005: false (out-of-fold gain -0.0022, 90 % half-width 0.0027)
- TOST 1.5 vs current within +-0.005: false (out-of-fold gain -0.0009, 90 % half-width 0.0046)
- TOST 2 vs current within +-0.005: false (out-of-fold gain -0.0023, 90 % half-width 0.0062)
- Outcome by the nested protocol: none (no response: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 0.5: x1.111; 0.75: x1.042; 1.5: x0.982; 2: x1.043.

#### `tempo_lag_window`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G4/` (runs in `tempo_lag_window/`, select output `tempo_lag_window.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 2 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 3 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 6 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 8 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT tempo_lag_window (keep the current value; failed rules: 2: objective (rung 3: lower bound > 0.002), eligible; 3: objective (rung 3: lower bound > 0.002), eligible; 6: objective (rung 3: lower bound > 0.002), eligible; 8: objective (rung 3: lower bound > 0.002), eligible)
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 2 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 3 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 6 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 8 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- Outcome by the nested protocol: none (no response: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 2: x1.071; 3: x1.071; 6: x1.067; 8: x1.067.

Verdicts:

| param | label | why |
|---|---|---|
| `Params::tempo_win` | none (underpowered) | the out-of-fold 90 % half-width is above 0.005, so neither a gain nor a plateau is proved |
| `Params::tempo_step` | none (no response) | 0.0 % of the tracks change at the chosen values |
| `tempo lag window` | none (no response) | all four values (2, 3, 6, 8 beats) leave every chart byte-equal |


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

Results (5c; pre-registration commit `ec9a9f1a4`; all runs on the 838 non-corpus dev tracks, nested 5-fold grouped OOF with `P5-FOLDS.json`).



#### `tempo_change`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G5/` (runs in `tempo_change/`, select output `tempo_change.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 15 | 0.6321 | -0.0011 [-0.0034, +0.0000] | FAIL (14 lines) | FAIL (14 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 22.5 | 0.6333 | +0.0000 [+0.0000, +0.0000] | FAIL (6 lines) | FAIL (6 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 45 | 0.6333 | +0.0000 [+0.0000, +0.0000] | FAIL (9 lines) | FAIL (9 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 60 | 0.6359 | +0.0026 [+0.0000, +0.0075] | FAIL (10 lines) | FAIL (10 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |

- DECISION: REJECT tempo_change (keep the current value; failed rules: 15: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 22.5: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 45: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 15 vs current within +-0.005: true (out-of-fold gain -0.0011, 90 % half-width 0.0017)
- TOST 22.5 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 45 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 60 vs current within +-0.005: false (out-of-fold gain +0.0026, 90 % half-width 0.0036)
- Outcome by the nested protocol: none (no response: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 15: x1.061; 22.5: x1.158; 45: x1.151; 60: x1.146.

#### `anchor_width`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G5/` (runs in `anchor_width/`, select output `anchor_width.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 0.375 | 0.6306 | -0.0026 [-0.0088, +0.0000] | FAIL (12 lines) | FAIL (12 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 0.5625 | 0.6359 | +0.0026 [+0.0000, +0.0075] | FAIL (1 lines) | FAIL (1 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 1.125 | 0.6333 | +0.0000 [+0.0000, +0.0000] | FAIL (6 lines) | FAIL (6 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 1.5 | 0.6332 | -0.0000 [-0.0047, +0.0044] | FAIL (18 lines) | FAIL (18 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT anchor_width (keep the current value; failed rules: 0.375: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 0.5625: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 1.125: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (comp
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 0.375 vs current within +-0.005: false (out-of-fold gain -0.0026, 90 % half-width 0.0039)
- TOST 0.5625 vs current within +-0.005: false (out-of-fold gain +0.0026, 90 % half-width 0.0036)
- TOST 1.125 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 1.5 vs current within +-0.005: true (out-of-fold gain -0.0000, 90 % half-width 0.0037)
- Outcome by the nested protocol: none (no response: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 0.375: x1.127; 0.5625: x1.113; 1.125: x1.128; 1.5: x1.119.

#### `multiples`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G5/` (runs in `multiples/`, select output `multiples.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 0.5 0.5 1 1 2 1 3 1 | 0.6256 | -0.0076 [-0.0259, +0.0112] | FAIL (92 lines) | FAIL (91 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 0.5 1 1 1 2 1 3 1 4 1 | 0.6142 | -0.0190 [-0.0401, +0.0029] | FAIL (80 lines) | FAIL (80 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 1 1 2 1 3 1 4 1 | 0.5882 | -0.0450 [-0.0681, -0.0234] | FAIL (99 lines) | FAIL (99 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |

- DECISION: REJECT multiples (keep the current value; failed rules: 0.5 0.5 1 1 2 1 3 1: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 0.5 1 1 1 2 1 3 1 4 1: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 1 1 2 1 3 1 4 1: objective (rung 3: lower bound > 0.00
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (709 groups in 20 cells).
- TOST 0.5 0.5 1 1 2 1 3 1 vs current within +-0.005: false (out-of-fold gain -0.0076, 90 % half-width 0.0156)
- TOST 0.5 1 1 1 2 1 3 1 4 1 vs current within +-0.005: false (out-of-fold gain -0.0190, 90 % half-width 0.0186)
- TOST 1 1 2 1 3 1 4 1 vs current within +-0.005: false (out-of-fold gain -0.0450, 90 % half-width 0.0193)
- Outcome by the nested protocol: none (underpowered: acc1, 3 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 0.5_0.5_1_1_2_1_3_1: x1.118; 0.5_1_1_1_2_1_3_1_4_1: x1.129; 1_1_2_1_3_1_4_1: x1.150.

#### `double_tolerance`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G5/` (runs in `double_tolerance/`, select output `double_tolerance.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 0.05 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 0.075 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 0.15 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 0.2 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT double_tolerance (keep the current value; failed rules: 0.05: objective (rung 3: lower bound > 0.002), eligible; 0.075: objective (rung 3: lower bound > 0.002), eligible; 0.15: objective (rung 3: lower bound > 0.002), eligible; 0.2: objective (rung 3: lower bound > 0.002), eligible)
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 0.05 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 0.075 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 0.15 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 0.2 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- Outcome by the nested protocol: none (no response: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 0.05: x1.123; 0.075: x1.117; 0.15: x1.118; 0.2: x1.136.

#### `evidence_floor`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G5/` (runs in `evidence_floor/`, select output `evidence_floor.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 0.0005 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 0.00075 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 0.0015 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 0.002 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT evidence_floor (keep the current value; failed rules: 0.0005: objective (rung 3: lower bound > 0.002), eligible; 0.00075: objective (rung 3: lower bound > 0.002), eligible; 0.0015: objective (rung 3: lower bound > 0.002), eligible; 0.002: objective (rung 3: lower bound > 0.002), eligible)
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 0.0005 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 0.00075 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 0.0015 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 0.002 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- Outcome by the nested protocol: none (no response: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 0.0005: x1.128; 0.00075: x1.125; 0.0015: x1.127; 0.002: x1.117.

#### `bpm_span`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G5/` (runs in `bpm_span/`, select output `bpm_span.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 12 | 0.6333 | +0.0000 [+0.0000, +0.0000] | FAIL (1 lines) | FAIL (1 lines) | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 24 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 32 | 0.6343 | +0.0010 [+0.0000, +0.0031] | FAIL (1 lines) | FAIL (1 lines) | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 8 | 0.6333 | +0.0000 [+0.0000, +0.0000] | FAIL (1 lines) | FAIL (1 lines) | unchanged beats | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT bpm_span (keep the current value; failed rules: 12: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN); 24: objective (rung 3: lower bound > 0.002), eligible; 32: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN); 8: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN))
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 12 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 24 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 32 vs current within +-0.005: true (out-of-fold gain +0.0010, 90 % half-width 0.0016)
- TOST 8 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- Outcome by the nested protocol: none (no response: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 12: x1.126; 24: x1.127; 32: x1.119; 8: x1.117.

#### `multiple_search_half_width`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G5/` (runs in `multiple_search_half_width/`, select output `multiple_search_half_width.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 0.25 | 0.6281 | -0.0051 [-0.0157, +0.0053] | FAIL (48 lines) | FAIL (48 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 0.375 | 0.6341 | +0.0008 [-0.0041, +0.0058] | FAIL (21 lines) | FAIL (21 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 0.75 | 0.6322 | -0.0011 [-0.0069, +0.0047] | FAIL (37 lines) | FAIL (37 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 1.0 | 0.6285 | -0.0048 [-0.0164, +0.0076] | FAIL (79 lines) | FAIL (79 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |

- DECISION: REJECT multiple_search_half_width (keep the current value; failed rules: 0.25: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 0.375: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 0.75: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (709 groups in 20 cells).
- TOST 0.25 vs current within +-0.005: false (out-of-fold gain -0.0051, 90 % half-width 0.0085)
- TOST 0.375 vs current within +-0.005: false (out-of-fold gain +0.0008, 90 % half-width 0.0043)
- TOST 0.75 vs current within +-0.005: false (out-of-fold gain -0.0011, 90 % half-width 0.0048)
- TOST 1.0 vs current within +-0.005: false (out-of-fold gain -0.0048, 90 % half-width 0.0105)
- Outcome by the nested protocol: none (no response: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 0.25: x1.131; 0.375: x1.121; 0.75: x1.085; 1.0: x1.041.

Verdicts:

| param | label | why |
|---|---|---|
| `Params::tempo_change` | none (no response) | no candidate changes 5 % of the tracks (response precondition), the nested protocol stops |
| `Params::anchor_width` | none (no response) | no candidate changes 5 % of the tracks (response precondition), the nested protocol stops |
| `Params::multiples` | none (underpowered) | the three variants change charts (162 to 240 of 838), but no variant has a half-width of 0.005 or a gain above the incumbent |
| `Params::double_tolerance` | none (no response) | all four values leave every chart byte-equal |
| `Params::evidence_floor` | none (no response) | no candidate changes 5 % of the tracks (response precondition), the nested protocol stops |
| `Params::bpm_span` | none (no response) | no candidate changes 5 % of the tracks (response precondition), the nested protocol stops |
| `multiple search half-width` | none (no response) | 128 to 238 charts change at the swept values, but the acc1 objective does not move by 5 % of the tracks |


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

Results (5c; pre-registration commit `ec9a9f1a4`; all runs on the 838 non-corpus dev tracks, nested 5-fold grouped OOF with `P5-FOLDS.json`).



#### `feel_win`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G6/` (runs in `feel_win/`, select output `feel_win.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 12 | 0.6334 | +0.0002 [-0.0032, +0.0032] | FAIL (8 lines) | FAIL (8 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 16 | 0.6322 | -0.0011 [-0.0053, +0.0025] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 4 | 0.6378 | +0.0046 [+0.0011, +0.0092] | FAIL (3 lines) | FAIL (3 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 6 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT feel_win (keep the current value; failed rules: 12: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 16: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 4: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN),
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 3, 0, 3; final choice: 3; folds that chose it: 2/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 12 vs current within +-0.005: true (out-of-fold gain +0.0002, 90 % half-width 0.0023)
- TOST 16 vs current within +-0.005: true (out-of-fold gain -0.0011, 90 % half-width 0.0033)
- TOST 4 vs current within +-0.005: false (out-of-fold gain +0.0046, 90 % half-width 0.0037)
- TOST 6 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- Outcome by the nested protocol: none (no response: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 12: x1.064; 16: x1.091; 4: x1.058; 6: x1.065.

#### `feel_step`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G6/` (runs in `feel_step/`, select output `feel_step.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 1 | 0.6333 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 1.5 | 0.6334 | +0.0002 [-0.0032, +0.0032] | FAIL (8 lines) | FAIL (8 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 3 | 0.6345 | +0.0012 [+0.0000, +0.0033] | FAIL (1 lines) | FAIL (1 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 4 | 0.6345 | +0.0012 [+0.0000, +0.0035] | FAIL (1 lines) | FAIL (1 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT feel_step (keep the current value; failed rules: 1: objective (rung 3: lower bound > 0.002), eligible; 1.5: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 3: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 4: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative g
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 1 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 1.5 vs current within +-0.005: true (out-of-fold gain +0.0002, 90 % half-width 0.0023)
- TOST 3 vs current within +-0.005: true (out-of-fold gain +0.0012, 90 % half-width 0.0016)
- TOST 4 vs current within +-0.005: true (out-of-fold gain +0.0012, 90 % half-width 0.0015)
- Outcome by the nested protocol: none (no response: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 1: x1.091; 1.5: x1.075; 3: x1.064; 4: x1.059.

#### `feel_band`

Objective `acc1`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G6/` (runs in `feel_band/`, select output `feel_band.acc1.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.6333 | – | – | – | – | – |
| 0.25 12 | 0.6401 | +0.0068 [+0.0010, +0.0128] | FAIL (6 lines) | FAIL (6 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 0.5 24 | 0.5417 | -0.0915 [-0.1173, -0.0672] | FAIL (102 lines) | FAIL (102 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 0.5 6 | 0.6651 | +0.0318 [+0.0191, +0.0430] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 1 12 | 0.6231 | -0.0102 [-0.0173, -0.0040] | FAIL (23 lines) | FAIL (23 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT feel_band (keep the current value; failed rules: 0.25 12: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 0.5 24: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 0.5 6: step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_
- Nested selection (acc1, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 3, 3, 3, 3, 3; final choice: 3; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (3.7 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (709 groups in 20 cells).
- TOST 0.25 12 vs current within +-0.005: false (out-of-fold gain +0.0068, 90 % half-width 0.0049)
- TOST 0.5 24 vs current within +-0.005: false (out-of-fold gain -0.0915, 90 % half-width 0.0209)
- TOST 0.5 6 vs current within +-0.005: false (out-of-fold gain +0.0318, 90 % half-width 0.0097)
- TOST 1 12 vs current within +-0.005: false (out-of-fold gain -0.0102, 90 % half-width 0.0055)
- Outcome by the nested protocol: none (underpowered: acc1, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 0.25_12: x1.067; 0.5_24: x1.061; 0.5_6: x1.036; 1_12: x1.038.

Verdicts:

| param | label | why |
|---|---|---|
| `Params::feel_win` | none (no response) | no candidate changes 5 % of the tracks (response precondition), the nested protocol stops |
| `Params::feel_step` | none (no response) | no candidate changes 5 % of the tracks (response precondition), the nested protocol stops |
| `Params::feel_band` | none (underpowered) | 3.7 % of the tracks change at the chosen value (the response precondition holds through another run) and the half-width is 0.0097. The chosen band 0.5 to 6 Hz gains +0.0318 [+0.0191, +0.0430] in 5 of 5 folds, but power is missing (`underpowered`); it also fails the O8 drum-track gate (15 gate lines, for example beat F fell by more than 0.1 on a Samba and a hiphop drum track) and `plan_eval` |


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

Results (5c; pre-registration commit `ec9a9f1a4`; all runs on the 838 non-corpus dev tracks, nested 5-fold grouped OOF with `P5-FOLDS.json`).



#### `beat_tightness`

Objective `beat_f`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G7/` (runs in `beat_tightness/`, select output `beat_tightness.beat_f.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.7345 | – | – | – | – | – |
| 150 | 0.7377 | +0.0032 [+0.0013, +0.0052] | FAIL (27 lines) | FAIL (25 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 200 | 0.7391 | +0.0046 [+0.0022, +0.0070] | FAIL (35 lines) | FAIL (35 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 50 | 0.7192 | -0.0153 [-0.0184, -0.0122] | FAIL (130 lines) | FAIL (131 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 75 | 0.7297 | -0.0048 [-0.0070, -0.0029] | FAIL (65 lines) | FAIL (66 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT beat_tightness (keep the current value; failed rules: 150: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 200: step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 50: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 75: o
- Nested selection (beat_f, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 2, 2, 2, 2, 2; final choice: 2; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (28.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 150 vs current within +-0.005: true (out-of-fold gain +0.0032, 90 % half-width 0.0017)
- TOST 200 vs current within +-0.005: false (out-of-fold gain +0.0046, 90 % half-width 0.0020)
- TOST 50 vs current within +-0.005: false (out-of-fold gain -0.0153, 90 % half-width 0.0027)
- TOST 75 vs current within +-0.005: false (out-of-fold gain -0.0048, 90 % half-width 0.0018)
- Outcome by the nested protocol: none (swept, unstable: beat_f, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 150: x0.999; 200: x0.991; 50: x1.013; 75: x1.004.

#### `skipped_beat`

Objective `beat_f`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G7/` (runs in `skipped_beat/`, select output `skipped_beat.beat_f.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.7345 | – | – | – | – | – |
| 1.25 | 0.7343 | -0.0001 [-0.0002, -0.0001] | FAIL (8 lines) | FAIL (8 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 1.375 | 0.7345 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 1.75 | 0.7345 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 2 | 0.7345 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT skipped_beat (keep the current value; failed rules: 1.25: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 1.375: objective (rung 3: lower bound > 0.002), eligible, plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 1.75: objective (rung 3: lower bound > 0.002), eligible; 2: objective (rung 3: lower bound > 0.002), eligible)
- Nested selection (beat_f, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 1.25 vs current within +-0.005: true (out-of-fold gain -0.0001, 90 % half-width 0.0001)
- TOST 1.375 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 1.75 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 2 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- Outcome by the nested protocol: none (no response: beat_f, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 1.25: x0.989; 1.375: x0.974; 1.75: x0.969; 2: x0.944.

#### `half_beat_span`

Objective `beat_f`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G7/` (runs in `half_beat_span/`, select output `half_beat_span.beat_f.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.7345 | – | – | – | – | – |
| 12 | 0.7302 | -0.0043 [-0.0058, -0.0027] | FAIL (56 lines) | FAIL (57 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 24 | 0.7368 | +0.0023 [+0.0012, +0.0035] | FAIL (9 lines) | FAIL (9 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 32 | 0.7376 | +0.0031 [+0.0016, +0.0048] | FAIL (12 lines) | FAIL (13 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 8 | 0.7273 | -0.0072 [-0.0096, -0.0049] | FAIL (84 lines) | FAIL (83 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT half_beat_span (keep the current value; failed rules: 12: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 24: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 32: objective (rung 3: lower bound > 0.002), step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), pl
- Nested selection (beat_f, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 3, 3, 3, 3, 3; final choice: 3; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (15.6 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 12 vs current within +-0.005: false (out-of-fold gain -0.0043, 90 % half-width 0.0013)
- TOST 24 vs current within +-0.005: true (out-of-fold gain +0.0023, 90 % half-width 0.0010)
- TOST 32 vs current within +-0.005: true (out-of-fold gain +0.0031, 90 % half-width 0.0013)
- TOST 8 vs current within +-0.005: false (out-of-fold gain -0.0072, 90 % half-width 0.0019)
- Outcome by the nested protocol: none (swept, unstable: beat_f, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 12: x0.894; 24: x0.867; 32: x0.852; 8: x0.899.

#### `half_beat_min`

Objective `beat_f`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G7/` (runs in `half_beat_min/`, select output `half_beat_min.beat_f.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.7345 | – | – | – | – | – |
| 12 | 0.7345 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 16 | 0.7345 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 4 | 0.7345 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 6 | 0.7345 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT half_beat_min (keep the current value; failed rules: 12: objective (rung 3: lower bound > 0.002), eligible; 16: objective (rung 3: lower bound > 0.002), eligible; 4: objective (rung 3: lower bound > 0.002), eligible; 6: objective (rung 3: lower bound > 0.002), eligible)
- Nested selection (beat_f, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 12 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 16 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 4 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 6 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- Outcome by the nested protocol: none (no response: beat_f, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 12: x0.802; 16: x0.846; 4: x0.856; 6: x0.843.

#### `near_frames`

Objective `beat_f`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G7/` (runs in `near_frames/`, select output `near_frames.beat_f.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.7345 | – | – | – | – | – |
| 1 | 0.7355 | +0.0010 [-0.0015, +0.0032] | FAIL (27 lines) | FAIL (26 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 2 | 0.7350 | +0.0005 [-0.0007, +0.0016] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 4 | 0.7341 | -0.0004 [-0.0010, +0.0003] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 6 | 0.7329 | -0.0016 [-0.0033, -0.0001] | FAIL (47 lines) | FAIL (46 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT near_frames (keep the current value; failed rules: 1: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 2: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 4: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN)
- Nested selection (beat_f, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 1, 0, 0, 0; final choice: 0; folds that chose it: 4/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (2.5 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 1 vs current within +-0.005: true (out-of-fold gain +0.0010, 90 % half-width 0.0021)
- TOST 2 vs current within +-0.005: true (out-of-fold gain +0.0005, 90 % half-width 0.0009)
- TOST 4 vs current within +-0.005: true (out-of-fold gain -0.0004, 90 % half-width 0.0005)
- TOST 6 vs current within +-0.005: true (out-of-fold gain -0.0016, 90 % half-width 0.0012)
- Outcome by the nested protocol: D (plateau)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 1: x0.855; 2: x0.850; 4: x0.852; 6: x0.842.

#### `beat_tail`

Objective `beat_f`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G7/` (runs in `beat_tail/`, select output `beat_tail.beat_f.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.7345 | – | – | – | – | – |
| 1 | 0.7327 | -0.0018 [-0.0022, -0.0016] | FAIL (20 lines) | FAIL (20 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 1.5 | 0.7335 | -0.0009 [-0.0013, -0.0007] | FAIL (10 lines) | FAIL (11 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 3 | 0.7358 | +0.0013 [+0.0011, +0.0017] | FAIL (4 lines) | FAIL (4 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 4 | 0.7358 | +0.0013 [+0.0010, +0.0017] | FAIL (6 lines) | FAIL (6 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT beat_tail (keep the current value; failed rules: 1: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 1.5: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 3: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN)
- Nested selection (beat_f, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 3, 4, 4, 4, 4; final choice: 4; folds that chose it: 4/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (25.5 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 1 vs current within +-0.005: true (out-of-fold gain -0.0018, 90 % half-width 0.0002)
- TOST 1.5 vs current within +-0.005: true (out-of-fold gain -0.0009, 90 % half-width 0.0002)
- TOST 3 vs current within +-0.005: true (out-of-fold gain +0.0013, 90 % half-width 0.0003)
- TOST 4 vs current within +-0.005: true (out-of-fold gain +0.0014, 90 % half-width 0.0003)
- Outcome by the nested protocol: D (plateau)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 1: x0.839; 1.5: x0.842; 3: x0.842; 4: x0.846.

Verdicts:

| param | label | why |
|---|---|---|
| `Params::beat_tightness` | none (swept, unstable) | 28.0 % of the tracks change and the power holds. 200 is chosen in 5 of 5 folds with +0.0046 [+0.0022, +0.0070] (lower bound above 0.002), but the `eval compare` step and cumulative gates fail on 35 lines (ASAP `tempo_acc2` lower bound -0.158, Ballroom `down_f` and others) and `plan_eval` fails, so the candidate is not eligible; response and power hold, the rejection is by the gates, hence `swept, unstable` |
| `Params::skipped_beat` | none (no response) | no candidate changes 5 % of the tracks (response precondition), the nested protocol stops |
| `Params::half_beat_span` | none (swept, unstable) | 15.6 % of the tracks change and the power holds. 32 is chosen in 5 of 5 folds, but its gain +0.0031 [+0.0016, +0.0048] has a lower bound below MIN_GAIN 0.002, and the `eval compare` gates fail on 12 and 13 lines and `plan_eval` fails; hence `swept, unstable` |
| `Params::half_beat_min` | none (no response) | no candidate changes 5 % of the tracks (response precondition), the nested protocol stops |
| `Params::near_frames` | D (plateau) | response, power and TOST within +-0.005 hold for every value (fold choices 0,1,0,0,0) |
| `beat tail` | D (plateau) | 25.5 % of the tracks change, power holds and TOST within +-0.005 holds for every value (the best, 4, gains +0.0014 < MIN_GAIN 0.002) |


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

Results (5c; pre-registration commit `ec9a9f1a4`; all runs on the 838 non-corpus dev tracks, nested 5-fold grouped OOF with `P5-FOLDS.json`).



#### `clarity_from_range`

Objective `ece_oof5`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G8/` (runs in `clarity_from_range/`, select output `clarity_from_range.ece_oof5.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.2084 | – | – | – | – | – |
| clarity_from=0.05, clarity_range=0.125 | 0.2387 | -0.0303 [-0.0405, -0.0154] | FAIL (17 lines) | FAIL (17 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.05, clarity_range=0.1875 | 0.2220 | -0.0136 [-0.0239, -0.0020] | FAIL (16 lines) | FAIL (16 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.05, clarity_range=0.375 | 0.1835 | +0.0249 [+0.0176, +0.0276] | FAIL (7 lines) | FAIL (7 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.05, clarity_range=0.5 | 0.1860 | +0.0224 [+0.0034, +0.0329] | FAIL (59 lines) | FAIL (59 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.075, clarity_range=0.125 | 0.2359 | -0.0276 [-0.0370, -0.0143] | FAIL (17 lines) | FAIL (17 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.075, clarity_range=0.1875 | 0.2216 | -0.0132 [-0.0212, -0.0032] | FAIL (15 lines) | FAIL (15 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.075, clarity_range=0.375 | 0.1905 | +0.0179 [+0.0071, +0.0249] | FAIL (37 lines) | FAIL (37 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.075, clarity_range=0.5 | 0.1972 | +0.0112 [-0.0104, +0.0242] | FAIL (81 lines) | FAIL (82 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.15, clarity_range=0.125 | 0.2384 | -0.0301 [-0.0351, -0.0227] | FAIL (40 lines) | FAIL (40 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.15, clarity_range=0.1875 | 0.2258 | -0.0174 [-0.0228, -0.0124] | FAIL (67 lines) | FAIL (67 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.15, clarity_range=0.375 | 0.2188 | -0.0104 [-0.0306, +0.0050] | FAIL (100 lines) | FAIL (100 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.15, clarity_range=0.5 | 0.2550 | -0.0466 [-0.0741, -0.0257] | FAIL (109 lines) | FAIL (109 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.2, clarity_range=0.125 | 0.2406 | -0.0322 [-0.0396, -0.0236] | FAIL (83 lines) | FAIL (83 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.2, clarity_range=0.1875 | 0.2346 | -0.0262 [-0.0375, -0.0152] | FAIL (99 lines) | FAIL (99 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.2, clarity_range=0.375 | 0.2553 | -0.0470 [-0.0746, -0.0269] | FAIL (135 lines) | FAIL (134 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| clarity_from=0.2, clarity_range=0.5 | 0.3027 | -0.0944 [-0.1236, -0.0677] | FAIL (145 lines) | FAIL (145 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |

- DECISION: REJECT clarity_from_range (keep the current value; failed rules: clarity_from=0.05, clarity_range=0.125: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; clarity_from=0.05, clarity_range=0.1875: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; clarity_
- Nested selection (ece_oof5, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 3, 4, 3, 3, 4; final choice: 3; folds that chose it: 3/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (71.1 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (709 groups in 20 cells).
- TOST clarity_from=0.05, clarity_range=0.125 vs current within +-0.005: false (out-of-fold gain -0.0303, 90 % half-width 0.0104)
- TOST clarity_from=0.05, clarity_range=0.1875 vs current within +-0.005: false (out-of-fold gain -0.0136, 90 % half-width 0.0090)
- TOST clarity_from=0.05, clarity_range=0.375 vs current within +-0.005: false (out-of-fold gain +0.0249, 90 % half-width 0.0043)
- TOST clarity_from=0.05, clarity_range=0.5 vs current within +-0.005: false (out-of-fold gain +0.0224, 90 % half-width 0.0126)
- TOST clarity_from=0.075, clarity_range=0.125 vs current within +-0.005: false (out-of-fold gain -0.0276, 90 % half-width 0.0092)
- TOST clarity_from=0.075, clarity_range=0.1875 vs current within +-0.005: false (out-of-fold gain -0.0132, 90 % half-width 0.0074)
- TOST clarity_from=0.075, clarity_range=0.375 vs current within +-0.005: false (out-of-fold gain +0.0179, 90 % half-width 0.0075)
- TOST clarity_from=0.075, clarity_range=0.5 vs current within +-0.005: false (out-of-fold gain +0.0112, 90 % half-width 0.0145)
- TOST clarity_from=0.15, clarity_range=0.125 vs current within +-0.005: false (out-of-fold gain -0.0301, 90 % half-width 0.0050)
- TOST clarity_from=0.15, clarity_range=0.1875 vs current within +-0.005: false (out-of-fold gain -0.0174, 90 % half-width 0.0044)
- TOST clarity_from=0.15, clarity_range=0.375 vs current within +-0.005: false (out-of-fold gain -0.0104, 90 % half-width 0.0149)
- TOST clarity_from=0.15, clarity_range=0.5 vs current within +-0.005: false (out-of-fold gain -0.0466, 90 % half-width 0.0217)
- TOST clarity_from=0.2, clarity_range=0.125 vs current within +-0.005: false (out-of-fold gain -0.0322, 90 % half-width 0.0072)
- TOST clarity_from=0.2, clarity_range=0.1875 vs current within +-0.005: false (out-of-fold gain -0.0262, 90 % half-width 0.0094)
- TOST clarity_from=0.2, clarity_range=0.375 vs current within +-0.005: false (out-of-fold gain -0.0470, 90 % half-width 0.0194)
- TOST clarity_from=0.2, clarity_range=0.5 vs current within +-0.005: false (out-of-fold gain -0.0944, 90 % half-width 0.0236)
- Outcome by the nested protocol: none (underpowered: ece_oof5, 16 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 0.05,clarity_range=0.125: x1.020; 0.05,clarity_range=0.1875: x1.014; 0.05,clarity_range=0.375: x1.008; 0.05,clarity_range=0.5: x1.003; 0.075,clarity_range=0.125: x1.010; 0.075,clarity_range=0.1875: x1.008; 0.075,clarity_range=0.375: x1.010; 0.075,clarity_range=0.5: x0.999; 0.15,clarity_range=0.125: x1.001; 0.15,clarity_range=0.1875: x0.998; 0.15,clarity_range=0.375: x1.002; 0.15,clarity_range=0.5: x1.001; 0.2,clarity_range=0.125: x1.023; 0.2,clarity_range=0.1875: x1.012; 0.2,clarity_range=0.375: x1.003; 0.2,clarity_range=0.5: x0.995.

#### `clarity_peak_half_width`

Objective `ece_oof5`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G8/` (runs in `clarity_peak_half_width/`, select output `clarity_peak_half_width.ece_oof5.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.2084 | – | – | – | – | – |
| 1 | 0.2103 | -0.0019 [-0.0038, -0.0009] | FAIL (8 lines) | FAIL (8 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence FAIL, drum_auc PASS |
| 3 | 0.2087 | -0.0003 [-0.0017, +0.0006] | FAIL (1 lines) | FAIL (1 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 4 | 0.2082 | +0.0002 [-0.0012, +0.0012] | FAIL (1 lines) | FAIL (1 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 5 | 0.2084 | -0.0000 [-0.0016, +0.0012] | FAIL (2 lines) | FAIL (2 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT clarity_peak_half_width (keep the current value; failed rules: 1: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN), constraint same_beat_presence; 3: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 4: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compar
- Nested selection (ece_oof5, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 25; failed or unpaired: 0.
- Fold choices (0 is the current run): 3, 0, 0, 0, 0; final choice: 0; folds that chose it: 4/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (2.3 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 1 vs current within +-0.005: true (out-of-fold gain -0.0019, 90 % half-width 0.0012)
- TOST 3 vs current within +-0.005: true (out-of-fold gain -0.0003, 90 % half-width 0.0010)
- TOST 4 vs current within +-0.005: true (out-of-fold gain +0.0002, 90 % half-width 0.0010)
- TOST 5 vs current within +-0.005: true (out-of-fold gain -0.0000, 90 % half-width 0.0012)
- Outcome by the nested protocol: D (plateau)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 1: x1.018; 3: x1.031; 4: x1.059; 5: x1.079.

Verdicts:

| param | label | why |
|---|---|---|
| `Params::clarity_from` | none (underpowered) | 71.1 % of the tracks change, the half-width is above 0.005; no value of the joint grid proves a gain |
| `Params::clarity_range` | none (underpowered) | same joint grid as `clarity_from` |
| `clarity peak half-width` | D (plateau) | response, power and TOST within +-0.005 hold for all four values (fold choices 3,0,0,0,0) |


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

Results (5c; pre-registration commit `ec9a9f1a4`; all runs on the 838 non-corpus dev tracks, nested 5-fold grouped OOF with `P5-FOLDS.json`).

`min_pulse`: the song pulse is clamped to 1, 233 of 813 beat-annotated tracks lie below it. The OOF Youden thresholds against the fixed `usable_grid` label are 0.95 in every fold on a 0.05 grid (in-sample J 0.17 at 0.3, 0.43 at 1.0). The select objective reads the run's own `pulse`, not the beat presence, so it shows 0.0 % response for the `min_pulse` run; the run itself changes 182 charts (1 pulse value differs) and the gates below decide.

#### `pulse_percentile`

Objective `youden_usable_grid`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G9/` (runs in `pulse_percentile/`, select output `pulse_percentile.youden_usable_grid.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.2185 | – | – | – | – | – |
| 50 | 0.2194 | +0.0008 [-0.0575, +0.0446] | FAIL (65 lines) | FAIL (65 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | drum_auc PASS |
| 62.5 | 0.2074 | -0.0111 [-0.0538, +0.0210] | FAIL (41 lines) | FAIL (41 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | drum_auc PASS |
| 87.5 | 0.2117 | -0.0068 [-0.0841, +0.0511] | FAIL (5 lines) | FAIL (5 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | drum_auc PASS |
| 95 | 0.1926 | -0.0259 [-0.1069, +0.0421] | FAIL (7 lines) | FAIL (7 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | drum_auc PASS |

- DECISION: REJECT pulse_percentile (keep the current value; failed rules: 50: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 62.5: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 87.5: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step 
- Nested selection (youden_usable_grid, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 0; failed or unpaired: 0; no beat truth: 25.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (709 groups in 20 cells).
- TOST 50 vs current within +-0.005: false (out-of-fold gain +0.0008, 90 % half-width 0.0446)
- TOST 62.5 vs current within +-0.005: false (out-of-fold gain -0.0111, 90 % half-width 0.0309)
- TOST 87.5 vs current within +-0.005: false (out-of-fold gain -0.0068, 90 % half-width 0.0564)
- TOST 95 vs current within +-0.005: false (out-of-fold gain -0.0259, 90 % half-width 0.0613)
- Outcome by the nested protocol: none (underpowered: youden_usable_grid, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 50: x1.083; 62.5: x1.173; 87.5: x1.083; 95: x1.069.

#### `min_pulse`

Objective `youden_usable_grid`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G9/` (runs in `min_pulse/`, select output `min_pulse.youden_usable_grid.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.2185 | – | – | – | – | – |
| 0.95 | 0.2185 | +0.0000 [+0.0000, +0.0000] | FAIL (130 lines) | FAIL (130 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | drum_auc PASS |

- DECISION: REJECT min_pulse (keep the current value; failed rules: 0.95: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN))
- Nested selection (youden_usable_grid, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 813 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 0; failed or unpaired: 0; no beat truth: 25.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (709 groups in 20 cells).
- TOST 0.95 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- Outcome by the nested protocol: none (no response: youden_usable_grid, 1 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 0.95: x0.985.

Verdicts:

| param | label | why |
|---|---|---|
| `Params::pulse_percentile` | none (underpowered) | the OOF Youden objective has a half-width above 0.005 for every percentile |
| `Params::min_pulse` | none (swept, unstable: OOF Youden threshold 0.95 in 5/5 folds rejected by the hard drum-beatless gate, 56 drum-tagged tracks drop to beatless) | the OOF Youden threshold is 0.95 in 5 of 5 folds (the song pulse is clamped to 1), but the run at 0.95 sends 56 drum-tagged tracks to no beat and changes the tempo class of 56 drum tracks: the drum-track gate rejects it |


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

Results (5c; pre-registration commit `ec9a9f1a4`; all runs on the 838 non-corpus dev tracks, nested 5-fold grouped OOF with `P5-FOLDS.json`).

`downbeat_weights` fit (design 5.2): table of the four z-scored beat features of `back::meter_and_downbeats` for every beat the analysis found, built by `eval --beat-features` (763 tracks with a meter; the features reproduce the meter of all 763 from the incumbent weights), label = a truth downbeat within 70 ms (760 tracks with truth downbeats, 61372 beats, 19.6 % positive); IRLS logistic, L2 1e-3, rescaled to the incumbent L1 norm 2.7. All-dev weights [0.7925, 1.1723, -0.3277, 0.4075] (incumbent [1.0, 0.7, -0.7, 0.3]); per-fold cosines with the all-dev fit 0.99976, 0.99988, 0.99991, 0.99990, 0.99968 (5/5 stable). The nested check runs each outer fold with the weights fitted without that fold (`oof`, composite of five runs) and goes through `eval select` as one candidate. Raw: `5c/G10/{fit.json,feat/,w0..w4/,wall/,oof/}`; tools `tools/p5c/p5c-fit.py`.

#### `meters`

Objective `down_f`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G10/` (runs in `meters/`, select output `meters.down_f.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.4730 | – | – | – | – | – |
| 4 1 3 0.4 | 0.4662 | -0.0069 [-0.0133, -0.0003] | FAIL (12 lines) | FAIL (12 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 4 1 3 0.6 | 0.4728 | -0.0002 [-0.0043, +0.0038] | FAIL (4 lines) | FAIL (4 lines) | step PASS, cumulative PASS | same_beat_presence PASS, drum_auc PASS |
| 4 1 3 1 | 0.4701 | -0.0030 [-0.0082, +0.0008] | FAIL (7 lines) | FAIL (7 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 4 1 3 1.2 | 0.4652 | -0.0078 [-0.0150, -0.0016] | FAIL (14 lines) | FAIL (14 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT meters (keep the current value; failed rules: 4 1 3 0.4: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 4 1 3 0.6: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN); 4 1 3 1: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 4 1 3 1.2:
- Nested selection (down_f, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 810 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 28; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (706 groups in 20 cells).
- TOST 4 1 3 0.4 vs current within +-0.005: false (out-of-fold gain -0.0069, 90 % half-width 0.0057)
- TOST 4 1 3 0.6 vs current within +-0.005: true (out-of-fold gain -0.0002, 90 % half-width 0.0035)
- TOST 4 1 3 1 vs current within +-0.005: false (out-of-fold gain -0.0030, 90 % half-width 0.0037)
- TOST 4 1 3 1.2 vs current within +-0.005: false (out-of-fold gain -0.0078, 90 % half-width 0.0056)
- Outcome by the nested protocol: none (underpowered: down_f, 4 candidates)

Objective `meter_acc`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G10/` (runs in `meters/`, select output `meters.meter_acc.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.8785 | – | – | – | – | – |
| 4 1 3 0.4 | 0.8794 | +0.0009 [-0.0190, +0.0264] | FAIL (12 lines) | FAIL (12 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 4 1 3 0.6 | 0.8754 | -0.0031 [-0.0155, +0.0090] | FAIL (4 lines) | FAIL (4 lines) | step PASS, cumulative PASS | same_beat_presence PASS, drum_auc PASS |
| 4 1 3 1 | 0.8592 | -0.0192 [-0.0348, -0.0079] | FAIL (7 lines) | FAIL (7 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 4 1 3 1.2 | 0.8362 | -0.0423 [-0.0645, -0.0206] | FAIL (14 lines) | FAIL (14 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT meters (keep the current value; failed rules: 4 1 3 0.4: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 4 1 3 0.6: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN); 4 1 3 1: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 4 1 3 1.2:
- Nested selection (meter_acc, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 352 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 486; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (250 groups in 9 cells).
- TOST 4 1 3 0.4 vs current within +-0.005: false (out-of-fold gain +0.0009, 90 % half-width 0.0192)
- TOST 4 1 3 0.6 vs current within +-0.005: false (out-of-fold gain -0.0031, 90 % half-width 0.0101)
- TOST 4 1 3 1 vs current within +-0.005: false (out-of-fold gain -0.0192, 90 % half-width 0.0104)
- TOST 4 1 3 1.2 vs current within +-0.005: false (out-of-fold gain -0.0423, 90 % half-width 0.0182)
- Outcome by the nested protocol: none (underpowered: meter_acc, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 4_1_3_0.4: x1.080; 4_1_3_0.6: x1.075; 4_1_3_1: x1.073; 4_1_3_1.2: x1.080.

#### `meter_min_beats`

Objective `down_f`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G10/` (runs in `meter_min_beats/`, select output `meter_min_beats.down_f.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.4730 | – | – | – | – | – |
| 12 | 0.4730 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 24 | 0.4730 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence FAIL, drum_auc PASS |
| 32 | 0.4730 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence FAIL, drum_auc PASS |
| 8 | 0.4730 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT meter_min_beats (keep the current value; failed rules: 12: objective (rung 3: lower bound > 0.002), eligible; 24: objective (rung 3: lower bound > 0.002), eligible, constraint same_beat_presence; 32: objective (rung 3: lower bound > 0.002), eligible, constraint same_beat_presence; 8: objective (rung 3: lower bound > 0.002), eligible)
- Nested selection (down_f, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 810 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 28; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (706 groups in 20 cells).
- TOST 12 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 24 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 32 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 8 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- Outcome by the nested protocol: none (no response: down_f, 4 candidates)

Objective `meter_acc`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G10/` (runs in `meter_min_beats/`, select output `meter_min_beats.meter_acc.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.8785 | – | – | – | – | – |
| 12 | 0.8785 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 24 | 0.8785 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence FAIL, drum_auc PASS |
| 32 | 0.8785 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence FAIL, drum_auc PASS |
| 8 | 0.8785 | +0.0000 [+0.0000, +0.0000] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT meter_min_beats (keep the current value; failed rules: 12: objective (rung 3: lower bound > 0.002), eligible; 24: objective (rung 3: lower bound > 0.002), eligible, constraint same_beat_presence; 32: objective (rung 3: lower bound > 0.002), eligible, constraint same_beat_presence; 8: objective (rung 3: lower bound > 0.002), eligible)
- Nested selection (meter_acc, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 352 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 486; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): true (250 groups in 9 cells).
- TOST 12 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 24 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 32 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- TOST 8 vs current within +-0.005: true (out-of-fold gain +0.0000, 90 % half-width 0.0000)
- Outcome by the nested protocol: none (no response: meter_acc, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 12: x1.098; 24: x1.095; 32: x1.079; 8: x1.079.

#### `downbeat_weights`

Objective `down_f`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G10/` (runs in `downbeat_weights/`, select output `downbeat_weights.down_f.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.4730 | – | – | – | – | – |
| 0.792537012648688 1.172284239339493 -0.32769921653582096 0.4074795314759977 | 0.4566 | -0.0164 [-0.0362, +0.0032] | FAIL (17 lines) | FAIL (17 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT downbeat_weights (keep the current value; failed rules: 0.792537012648688 1.172284239339493 -0.32769921653582096 0.4074795314759977: objective (rung 3: lower bound > 0.002), eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN))
- Nested selection (down_f, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 810 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 28; failed or unpaired: 0.
- Fold choices (0 is the current run): 0, 0, 0, 0, 0; final choice: 0; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (0.0 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (706 groups in 20 cells).
- TOST 0.792537012648688 1.172284239339493 -0.32769921653582096 0.4074795314759977 vs current within +-0.005: false (out-of-fold gain -0.0164, 90 % half-width 0.0164)
- Outcome by the nested protocol: none (underpowered: down_f, 1 candidates)

Objective `meter_acc`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G10/` (runs in `downbeat_weights/`, select output `downbeat_weights.meter_acc.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.8785 | – | – | – | – | – |
| 0.792537012648688 1.172284239339493 -0.32769921653582096 0.4074795314759977 | 0.9007 | +0.0222 [+0.0045, +0.0433] | FAIL (17 lines) | FAIL (17 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT downbeat_weights (keep the current value; failed rules: 0.792537012648688 1.172284239339493 -0.32769921653582096 0.4074795314759977: step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN))
- Nested selection (meter_acc, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 352 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 486; failed or unpaired: 0.
- Fold choices (0 is the current run): 1, 1, 1, 1, 1; final choice: 1; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): false (3.7 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (250 groups in 9 cells).
- TOST 0.792537012648688 1.172284239339493 -0.32769921653582096 0.4074795314759977 vs current within +-0.005: false (out-of-fold gain +0.0222, 90 % half-width 0.0165)
- Outcome by the nested protocol: none (no response: meter_acc, 1 candidates)

Verdicts:

| param | label | why |
|---|---|---|
| `Params::downbeat_weights` | none (underpowered) | the grouped logistic fit is stable (cosine with the all-dev fit at least 0.9996 in 5 of 5 folds) but its direction differs from the incumbent (cosine 0.905). Nested OOF `down_f` -0.0164 [-0.0362, +0.0032] (half-width 0.0164, `underpowered`), and `meter_acc` +0.0222 [+0.0045, +0.0433] chosen in 5 of 5 folds, which the `eval compare` gates stop (Ballroom `down_f` lower bounds -0.143 ChaChaCha, -0.219 Jive, -0.163 Rumba-International and others, 32 gate lines) and `plan_eval` fails; the incumbent stays |
| `Params::meters` | none (underpowered) | the OOF `down_f` and `meter_acc` half-widths are above 0.005 (no value within TOST except 0.6 for `down_f`, a plateau that is not powered for `meter_acc`) |
| `Params::meter_min_beats` | none (no response) | 0.0 % of the tracks change (every swept value leaves every chart byte-equal) |

R2 re-judgement without `--drum-truth` (design 7.3 limits the O8 drum-truth rule to G1 to G9; G10 and G11 are judged under the original `DRUM_CELL_RULES`). The cached runs of `5c/G10/` were selected again without `--drum-truth` (`p5c.py select G10`, `SELFLAGS_PLAIN`, and the `downbeat_weights` select by hand): every outcome is the same (`meters`: `none (underpowered)` for `down_f` and `meter_acc`; `meter_min_beats`: `none (no response)`; `downbeat_weights`: `none (underpowered)` for `down_f`, TOST gain -0.0164, half-width 0.0164, and `meter_acc` +0.0222, half-width 0.0165), and no value changes. The earlier outputs with the rule are kept in `5c/G10/with-drum-truth/`.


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

Results (5c; pre-registration commit `ec9a9f1a4`; all runs on the 838 non-corpus dev tracks, nested 5-fold grouped OOF with `P5-FOLDS.json`).

`slow_taken` is set on only 2 dev tracks, so no flip was logged at the incumbent; the candidates are judged by the ECE of the meter confidence (`meter_ece`).

#### `meter_margin`

Objective `meter_ece`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/G11/` (runs in `meter_margin/`, select output `meter_margin.meter_ece.select.txt`, tables in `tables/`).

| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |
|---|---|---|---|---|---|---|
| current | 0.2593 | – | – | – | – | – |
| 0.3 | 0.1562 | +0.1031 [+0.0779, +0.1188] | FAIL (4 lines) | FAIL (4 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 0.45 | 0.2082 | +0.0512 [+0.0388, +0.0613] | FAIL (4 lines) | FAIL (4 lines) | step FAIL (1 lines), cumulative FAIL (1 lines) | same_beat_presence PASS, drum_auc PASS |
| 0.9 | 0.3525 | -0.0932 [-0.1056, -0.0785] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |
| 1.2 | 0.4344 | -0.1751 [-0.1959, -0.1517] | PASS | PASS | unchanged beats | same_beat_presence PASS, drum_auc PASS |

- DECISION: REJECT meter_margin (keep the current value; failed rules: 0.3: step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 0.45: eligible, step gate (compare CUR -> RUN), cumulative gate (compare BASE -> RUN), plan_eval step (CUR -> RUN), plan_eval cumulative (BASE -> RUN); 0.9: objective (rung 3: lower bound > 0.002), eligible; 1.2: objective (rung 3: lower bound > 0.002), eligible)
- Nested selection (meter_ece, folds 99fbdb0e2446 of sizes [168, 167, 168, 167, 168], seed 0x5eed0005, 2000 group-bootstrap draws): 352 tracks scored; left out and reported only: 0 corpus rows (26 in the folds file); not scored (missing fields): 486; failed or unpaired: 0.
- Fold choices (0 is the current run): 1, 1, 1, 1, 1; final choice: 1; folds that chose it: 5/5 (4 needed).
- Response (>= 5 % of the tracks change, any run): true (53.1 % of the out-of-fold tracks change with the chosen runs); power (every run's out-of-fold 90 % half-width <= 0.005): false (250 groups in 9 cells).
- TOST 0.3 vs current within +-0.005: false (out-of-fold gain +0.1031, 90 % half-width 0.0176)
- TOST 0.45 vs current within +-0.005: false (out-of-fold gain +0.0512, 90 % half-width 0.0094)
- TOST 0.9 vs current within +-0.005: false (out-of-fold gain -0.0932, 90 % half-width 0.0115)
- TOST 1.2 vs current within +-0.005: false (out-of-fold gain -0.1751, 90 % half-width 0.0184)
- Outcome by the nested protocol: none (underpowered: meter_ece, 4 candidates)

Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): 0.3: x1.008; 0.45: x1.004; 0.9: x1.015; 1.2: x0.945.

Verdicts:

| param | label | why |
|---|---|---|
| `Params::meter_margin` | none (underpowered) | 53.1 % of the tracks change. 0.3 and 0.45 lower the ECE by +0.1031 [+0.0779, +0.1188] and +0.0512 [+0.0388, +0.0613] in 5 of 5 folds, but the 90 % half-widths (0.0176 and 0.0094) are above 0.005 (`underpowered`), and each flips `slow_taken` on one track, `ballroom/VienneseWaltz/Media-104409.wav` (0 to 1, 181.2 to 91.29 BPM, beat F 0.92973 to 0.60870), which fails the step and cumulative gates on that cell (beat F, down F, CMLt, AMLt) and `plan_eval`; `meter_acc` stays 301 of 352. What would lift it: a larger dev sample for the ECE half-width, and a fix for the VienneseWaltz track (or the cell) that the gate protects |

R2 re-judgement without `--drum-truth` (see G10): `meter_margin` selected again without the rule, outcome `none (underpowered: meter_ece, 4 candidates)` as before; the earlier output is kept in `5c/G11/with-drum-truth/`.

`slow_taken` flips against the current run (from `G11/cur/tracks.jsonl` and `meter_margin=*/tracks.jsonl`) and the `meter_acc` guard:

| value | flips | track | `slow_taken` | BPM | beat F | `meter_acc` (Ballroom, 352 tracks) |
|---|---|---|---|---|---|---|
| 0.3 | 1 | `ballroom/VienneseWaltz/Media-104409.wav` | 0 to 1 | 181.2 to 91.29 | 0.92973 to 0.60870 | 301 of 352 (unchanged) |
| 0.45 | 1 | `ballroom/VienneseWaltz/Media-104409.wav` | 0 to 1 | 181.2 to 91.29 | 0.92973 to 0.60870 | 301 of 352 (unchanged) |
| 0.9 | 0 | – | – | – | – | 301 of 352 |
| 1.2 | 0 | – | – | – | – | 301 of 352 |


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


### Phase 5c: the full `perf_gate` at the 5c head (Lead waiver for load noise)

Head: the 5c tree (`chart-analyzer/src` differs from `377e8dfa1` by the 5b changes recorded above and, from 5c, by `sweep.rs`, the four identity wrappers in `tempo.rs` and the `sweep-literals` feature; no value of any param changed in 5c). Driver `perf_gate` of the head tree built over each of `377e8dfa1`, `f57974b46` and `ae587d38e` (`--cfg perf_legacy`, chart cells only), 3 interleaved matrices (best of 5 per track, the first 16 tracks of the list: `--first 16`) and the 5-rep median RSS of all 19 tracks (38 rows: `chart_decode_none` and `bundle_decode_none`). Raw: `/Volumes/SSD2T2/tmp/viz-arch/p5c-perf/` (`*-m1..3.json`, `*-rss.json`, `verdict-head-vs-*.md`, `run.log`; verdict `rc=1`, kept as it came).

**Original verdict: `rc=1` (FAIL).** The host load average was 41 to 81 during the run (an external video export, a game, a browser and OrbStack), and `perf_gate.sh` runs with `nice -n 5`, which lowers the scheduling priority of the process under load. Matrix 1 ran in the quiet part (wall and CPU differ by at most 0.01 s); from the middle of matrix 2 the trees were slowed unequally, so the median of 3 compared a fast `377e8dfa1` cell with a slow head cell. This is why the verdict says 1.32 to 1.45 times. The three matrices, cell sums (wall s and CPU s over the 16 timing tracks), head against `377e8dfa1`:

Matrix 1 (quiet; wall and CPU differ by at most 0.01 s):

| cell | head wall s | 377e8dfa1 wall s | wall x | head cpu s | 377e8dfa1 cpu s | cpu x | cpu x vs f57974b46 | cpu x vs ae587d38e |
|---|---|---|---|---|---|---|---|---|
| bundle_compute_none | 17.06 | 16.90 | 1.010 | 17.06 | 16.89 | 1.010 | 0.724 | – |
| bundle_compute_some | 17.17 | 16.97 | 1.012 | 17.16 | 16.96 | 1.011 | 0.727 | – |
| bundle_decode_none | 21.64 | 21.50 | 1.007 | 21.63 | 21.49 | 1.006 | 0.774 | – |
| bundle_decode_some | 21.60 | 21.42 | 1.008 | 21.59 | 21.41 | 1.008 | 0.769 | – |
| chart_compute_none | 17.11 | 17.05 | 1.004 | 17.11 | 17.04 | 1.004 | 0.728 | 0.732 |
| chart_compute_some | 17.02 | 17.01 | 1.000 | 17.01 | 17.01 | 1.000 | 0.725 | – |
| chart_decode_none | 21.57 | 21.51 | 1.003 | 21.56 | 21.51 | 1.003 | 0.771 | 0.775 |
| chart_decode_some | 21.63 | 21.51 | 1.006 | 21.63 | 21.51 | 1.006 | 0.770 | – |

Matrix 2 (load rising in the middle of the matrix):

| cell | head wall s | 377e8dfa1 wall s | wall x | head cpu s | 377e8dfa1 cpu s | cpu x | cpu x vs f57974b46 | cpu x vs ae587d38e |
|---|---|---|---|---|---|---|---|---|
| bundle_compute_none | 32.62 | 22.18 | 1.471 | 29.38 | 21.17 | 1.387 | 0.910 | – |
| bundle_compute_some | 31.85 | 20.88 | 1.525 | 28.96 | 20.02 | 1.446 | 0.937 | – |
| bundle_decode_none | 42.00 | 29.38 | 1.429 | 37.98 | 27.67 | 1.373 | 0.975 | – |
| bundle_decode_some | 43.15 | 27.14 | 1.590 | 39.19 | 26.10 | 1.502 | 1.056 | – |
| chart_compute_none | 32.00 | 21.70 | 1.475 | 29.08 | 20.69 | 1.405 | 0.910 | 0.747 |
| chart_compute_some | 31.33 | 21.74 | 1.441 | 28.70 | 20.81 | 1.379 | 0.934 | – |
| chart_decode_none | 42.37 | 28.39 | 1.492 | 38.44 | 26.93 | 1.427 | 1.017 | 0.800 |
| chart_decode_some | 42.28 | 28.74 | 1.471 | 38.36 | 27.46 | 1.397 | 1.035 | – |

Matrix 3 (loaded):

| cell | head wall s | 377e8dfa1 wall s | wall x | head cpu s | 377e8dfa1 cpu s | cpu x | cpu x vs f57974b46 | cpu x vs ae587d38e |
|---|---|---|---|---|---|---|---|---|
| bundle_compute_none | 31.42 | 32.68 | 0.961 | 28.90 | 27.24 | 1.061 | 0.798 | – |
| bundle_compute_some | 33.28 | 31.78 | 1.047 | 30.24 | 27.59 | 1.096 | 0.759 | – |
| bundle_decode_none | 43.71 | 42.92 | 1.018 | 39.34 | 35.81 | 1.099 | 0.815 | – |
| bundle_decode_some | 41.61 | 42.99 | 0.968 | 37.68 | 36.30 | 1.038 | 0.768 | – |
| chart_compute_none | 29.93 | 33.17 | 0.902 | 27.39 | 26.74 | 1.024 | 0.688 | 0.692 |
| chart_compute_some | 32.89 | 34.73 | 0.947 | 30.12 | 27.26 | 1.105 | 0.813 | – |
| chart_decode_none | 40.75 | 40.44 | 1.008 | 37.07 | 32.78 | 1.131 | 0.757 | 0.758 |
| chart_decode_some | 41.27 | 44.14 | 0.935 | 37.28 | 35.80 | 1.041 | 0.822 | – |

Memory: 38 rows, summed median peak RSS 1121152 kB against 1115568 kB for `377e8dfa1` = 1.0050 times (limit 1.02), worst row +3472 kB. 6 rows are above the per-row limit +max(1 MB, 2 %) while the host was short of memory: bundle_decode_none jazz_jabberloop.flac 29376 kB over 27872 kB; chart_decode_none built_Session_Player_125.wav 23024 kB over 21712 kB; chart_decode_none rubato_piano_3.wav 20704 kB over 19360 kB; chart_decode_none Beethoven_Piano_Sonatas_7-1_WangY01M.wav 30800 kB over 28656 kB; chart_decode_none Rachmaninoff_Preludes_op_23_4_WuuE07M.wav 29056 kB over 27440 kB; bundle_decode_none Ravel_ValsesNoblesEtSentimentales_003_20090916-SMD.wav 63584 kB over 60112 kB.

Cross-check by bisection (4 tracks, best of 3, 2 rounds, load about 41; the sum of CPU seconds of `chart_compute_none`):

| tree | round 1 | round 2 |
|---|---|---|
| `377e8dfa1` | 8.61 | 8.3 |
| `ad8df1136` | 8.8 | 7.98 |
| `60929faf4` | 8.87 | 7.46 |
| `head` | 8.83 | 8.47 |

The round-to-round spread of one tree (up to 16 %: `60929faf4` went from 8.87 s to 7.46 s) is larger than the spread between trees: no step of 5b or 5c makes the code slower. Raw: `/Volumes/SSD2T2/tmp/viz-arch/p5c-bisect/`.

**Ruling.** The Lead ruled to take the quiet matrix 1 (18 of 18 cells within 1.02: against `377e8dfa1` 1.000 to 1.012 times on wall and CPU, against `f57974b46` 0.724 to 0.774, against `ae587d38e` 0.732 and 0.775 on the two chart cells), the load explanation of matrices 2 and 3 (high external load, load average 46 to 81, with `nice -n 5`; no hardware counter was read, so no single scheduler cause is claimed), the RSS sum 1.0050 times, the bisection and the static equivalence (the 5c production diff is the six helpers of `sweep.rs`: four `#[inline(always)]` identity functions and two `#[inline]` functions, `floor_of` and `peak`, with no change of value, control flow or allocation) as the 5c record, and to **waive the full 3-matrix rerun for Phase 5c only**, which changed no production value. The ruling covers these items, and nothing else: (a) `ad8df1136` (5b) was not a tree of the 4-tree `perf_gate.sh` matrix (it is covered by the machine-code equality below and by the bisection); (b) the RSS rows above the per-row limit, 6 of 38 against `377e8dfa1` and 8 of 38 against `f57974b46` (head 1121152 kB against 1115904 kB = 1.0047, worst +2736 kB), found while the host was short of memory; (c) the timing failures of matrices 2 and 3, including the medians against `f57974b46` of `bundle_decode_some` 1.061 and `chart_decode_some` 1.058 wall; (d) the rows of `ae587d38e`, which has chart cells only (RSS 19 rows, 1.0868, reference only, not gating). The original `verdict-head-vs-*.md` files keep their FAIL as written. The waiver ends with 5c: any later commit that changes `chart-analyzer` production logic or a param value must run the full 3 matrices again on a quiet host without `nice -n 5`.

**Machine-code equality (R2).** `chart-analyzer/tools/p5c/otool-equal.py` reads `otool -tvV` of the `perf_gate` binaries of `377e8dfa1`, `ad8df1136` (5b head), `60929faf4` (5c-1) and the 5c head, cuts out every function whose symbol names `chart_analyzer`, replaces addresses and branch targets with `ADDR`, drops the `17h<hash>E` suffix of the symbol and hashes the instruction text: 676 functions in each binary, 676 present in all, 676 equal against `377e8dfa1` for each of the three others, none differing and none on one side only (binaries kept in `/Volumes/SSD2T2/tmp/viz-arch/p5c-perf-bins/`; the R2 gate run repeats it for the R2 head in `p5c-r2-gates/otool.log`). So the compiled code that `perf_gate` reaches did not change between `377e8dfa1` and the 5c head, which is why matrices of equal code can differ only by load.

**Tools for a later rerun (R2).** `examples/support/perf_gate.sh` reads `PERF_NO_NICE=1` to run without `nice -n 5` (the default is unchanged). `tools/p5c/perf-run.sh` puts `f57974b46` (a baseline with all 38 RSS rows) first, so it gates the memory verdict, and the paths come from environment variables.

## Wave A A3 reports

Reports of the no-response audit (TASK-4.39 Wave A, A3). Raw files are under `/Volumes/SSD2T2/tmp/viz-arch/wave-a3/` (listed per section). Nothing here is a class label unless the ledger (`tests/ledger.rs`, `WAVE_A`) says so.

### A3a: what moved, what did not

| row | result |
|---|---|
| `Params::skipped_beat` | `none` to `C (derivation)`: 1.5 is the exact edge between one beat and two when a step is read as the nearest whole number of periods; the float expression `gap > 1.5 * period` is unchanged and both call sites share one function. Bytes-identical on dev 864 (none and some, `eval --strict` and `plan_eval --strict`: 0 differences, `wave-a3/a3a-bytes`). |
| `Params::half_beat_min` | deleted: `half_beat_span / 2` (a dedup into `half_beat_span`, which stays `none`). Differs from 8 only at a non-default span; dev 864 strict 0 differences (`wave-a3/a3b-bytes`). |
| `Params::double_tolerance` | deleted, see A3c-1 below. |
| `tempo lag window` | stays `none (no response)`. The reads of the autocorrelation end at lag 481 (`tempo_scores`: `round(4 lag_max) + 1` with `lag_max` 120; the clarity reads up to `2 lag_max + 2`) and the window is 485 lags; a test pins both and that a window of exactly the reach gives the same scores to the bit. But the literal 4 is the longest default multiple, and a window made of the reach alone would not be byte-equal where the row is longer than the segment (`tempo_win` under about 5 s) or where a multiple above 4 is cut at the segment's end (the sweep `tempo_lag_window` and `multiples` variants). So there is no derivation that holds in every regime the code has, and the row keeps its reason. One number is not a proof: 485 was not used as one. |
| `Params::feel_win` | stays `none`; its default shares `DEFAULT_WINDOW` with `tempo_win`, and it keeps its own field for sweeps. |
| multiple search half-width | stays `none`. The strict quantisation of the half-width at the multiples 2, 3 and 4 gives `(1, 2, 2)` frames either side; the code has `(0, 1, 1)`. They conflict, so no label. |

### A3a: continuous time and the step (sensitivity, not a label)

`tempo_path` now scores `emit * dt + max_i [score - tempo_change * (log2 bpm_j - log2 bpm_i)^2 / dt]`; `dt` is the actual hop in whole frames over the default hop's (1.0 at the default `tempo_step`, so the default analysis is unchanged to the bit). Dev 838 non-corpus tracks, one run per value (`wave-a3/a3a-sens/`, `SENS.md`). The numbers are a sensitivity report; by decision R3 they are not evidence for a class label and `tempo_step`, `feel_step`, `min_bpm` and `max_bpm` stay `none`.

tempo_step (reference tempo_step=1.0, 838 dev tracks, corpus left out)
| run | acc1 | acc2 | beat_f | tracks with another chart | tempo class changed | bpm changed >4 % |
|---|---|---|---|---|---|---|
| tempo_step=0.25 | 0.6371 | 0.9041 | 0.7385 | 552 | 7 | 10 |
| tempo_step=0.5 | 0.6371 | 0.9004 | 0.7386 | 543 | 5 | 8 |
| tempo_step=1.0 | 0.6396 | 0.8979 | 0.7393 | 0 | 0 | 0 |

feel_step (reference feel_step=2.0, 838 dev tracks, corpus left out)
| run | acc1 | acc2 | beat_f | tracks with another chart | tempo class changed | bpm changed >4 % |
|---|---|---|---|---|---|---|
| feel_step=0.5 | 0.6384 | 0.8979 | 0.7391 | 838 | 1 | 1 |
| feel_step=1.0 | 0.6396 | 0.8979 | 0.7393 | 838 | 0 | 0 |
| feel_step=2.0 | 0.6396 | 0.8979 | 0.7393 | 0 | 0 | 0 |

`feel_step` changes the sample points of `curves.feel`, so every chart differs (838 of 838) while the tempo hardly moves (1 track at 0.5); the default 2.0 is not changed.

### A3c-1: `double_tolerance` to a closed lag interval (merged)

Twice or half the choice's lag has to lie in `[lag_min - 0.5, lag_max + 0.5]` at all five call sites. It differs from the 0.1 tolerance at lag 52 (fast) and 61 to 63 (slow). Dev 864 none and some: `eval compare` with O8 PASS, `plan_eval compare` with the current tempo gate PASS (864 of 864 tempo identical), P3b gate PASS, and charts and bundles equal to the byte against the base run (`wave-a3/a3c-double-tol/REPORT.md`). The row is a dedup into `min_bpm` and `max_bpm` (both `none`): the field is gone, so there is no row to label.

### A3c-2: `meter_margin` (raw margin merged, then reverted after the first 888-test freeze run; calibration rejected, `0.6` stays `none`)

Step 1 (merged, then reverted): the decisions (`keeps_slow_grid`, the sections' snap to downbeats with the existing `snap_confidence`, the odd-meter plan) read the raw margin `m = s - rival`; `meter_margin` only scaled the reported confidence (`tests/meter_margin_scale.rs`). Dev 864: `eval compare` with O8 (C3) PASS, `plan_eval` current gate PASS, P3b PASS; 51 of 864 charts differed (`wave-a3/a3c-meter-margin/`). **Reverted before the final run.** The first 888-test run on the freeze commit `08dd4f4d9` found a regression that dev did not show: `gtzan/country/country.00064.wav` went from `66.17` to `132.35` bpm (the octave doubled), so `gtzan/country` failed the non-inferiority bounds on `beat_f`, `cmlt`, `info_gain` and `down_f`, and one track failed the `plan_eval` tempo gate; 44 of 888 charts differed from the P5 baseline. With the owner's approval the step is undone by the pre-registered stop rule, and no parameter was changed on test data. The decisions read the reported meter confidence again, as in P5, and `meter_margin` is a decision input again (class `none`, `0.6`). The Wave C step S4 replaces the meter confidence with a 5-parameter conditional logit and deletes `meter_margin`. Step 2 below stays as a report: it says what a calibrated scale would have been.

Step 2 (rejected): 5-fold grouped out-of-fold calibration on the 352 Ballroom dev tracks with a meter truth (the style's meter, 3 for Waltz and Viennese Waltz, else 4; 219 groups; folds of `P5-FOLDS.json`), Brier score as the objective with a 10-bin ECE guard, grid {0.10 ... 0.60} with both ends refused, 2000 group-bootstrap draws, 4 of 5 folds on one value. Every candidate value gives the same label (the decisions do not move), so only the reported probability changes.

| `meter_margin` | Brier | ECE (10 bins) |
|---|---|---|
| 0.10 | 0.0894 | 0.0937 |
| 0.15 | 0.0982 | 0.1069 |
| 0.20 | 0.1036 | 0.1073 |
| 0.25 | 0.1141 | 0.1212 |
| 0.30 | 0.1260 | 0.1413 |
| 0.35 | 0.1379 | 0.1628 |
| 0.40 | 0.1492 | 0.1720 |
| 0.45 | 0.1608 | 0.1921 |
| 0.50 | 0.1731 | 0.2100 |
| 0.60 | 0.1978 | 0.2513 |

| outer fold | test tracks | value chosen on the other four | train Brier | test Brier (chosen) | test Brier (0.60) |
|---|---|---|---|---|---|
| 0 | 69 | 0.10 | 0.0888 | 0.0917 | 0.2077 |
| 1 | 67 | 0.10 | 0.0769 | 0.1426 | 0.2571 |
| 2 | 75 | 0.10 | 0.0959 | 0.0651 | 0.1563 |
| 3 | 69 | 0.10 | 0.0947 | 0.0673 | 0.1669 |
| 4 | 72 | 0.10 | 0.0907 | 0.0840 | 0.2060 |

Out-of-fold Brier 0.0894 against 0.1978 at 0.60 (improvement +0.1084, 95 % interval [+0.0746, +0.1400]); ECE 0.0937 against 0.2513. All five folds choose 0.10, **the lower end of the grid**, which the protocol refuses: the loss falls with every step to the left, so the optimum is outside the pre-registered grid and a value inside it would be an arbitrary stop. Outcome: no new value, `meter_margin` stays 0.6 and `none (underpowered)`; no `policy-frozen` label. (A wider grid to the left would be a new pre-registration, not a change of this one.) Script and table: `wave-a3/a3c-meter-margin/oof.py`, `oof.json`.

### A3d: octave candidate (b), report only (not merged)

Candidate (b): the `feel_fast` rule with the extra condition `w_song >= 0.5` (the song's drum weight; the rule that doubles a slow-looking tempo to its fast octave). Run as an experiment build (`wave-a3/a3d-octave.patch`, a Params field `feel_fast_min_drum` that is not in the code), G3 protocol: the 838 non-corpus dev tracks, nested 5-fold grouped OOF with `P5-FOLDS.json`, 2000 group-bootstrap draws, `eval select` with the O8 drum-truth rule, `plan_eval` and the constraints `same_beat_presence` and `drum_auc` (`wave-a3/a3d-octave-b/select.txt`).

- acc1 0.6333 for both the current rule and (b); out-of-fold gain +0.0000 [+0.0000, +0.0000]; 0.0 % of the out-of-fold tracks change tempo; step and cumulative gates PASS, `plan_eval`: beats unchanged; `same_beat_presence` PASS, `drum_auc` 0.9719 to 0.9719.
- Outcome of the nested protocol: none (no response). On dev the extra condition changes no track, so it shows no truth improvement and no regression; the production rule is unchanged. (`select` exits with 1 because the decision is REJECT.)

## Wave B

Wave B asks one question: may any of four front-end fields of `Params::default()` leave `C (policy-frozen: v1_frozen)`? The four are `compression`, `raw_mid.lag`, `raw_harmonic.lag` and `chroma_compression`. The chart path and the scan path run separate fronts, and the model reads the front only through the literal `Params::v1_frozen()` (`compat_v1::Extractor`). So a new default for a field changes the charts and nothing in the 285-D vector. `v1_frozen`, `compat_v1.rs` and the model weights do not change in this wave.

### Pre-registration (Wave B)

This section is committed after the tools of B0 (the commits before it) and before the first B1 run. Nothing below may change after the first B1 run. A change is a new pre-registration for a later wave.

**Base.** `W_A = 1edd92fd8` (the Wave A freeze, branch `viz-wave-a`). Wave B is a stack on that commit. B0 changes no shipped byte: the 864-dev `chart_fnv` and `bundle_fnv` of `eval compare --strict` and `plan_eval compare --strict`, and the 285-D `features.jsonl`, are equal to those of `W_A`.

#### Background signal (not evidence)

The four candidates come from one earlier sensitivity scan (P5b, 54 rows, 838 non-corpus dev tracks, a build before Wave A). The paired differences below have no grouping and no cell balance. They only shaped the grids. Because the four were picked after that scan, the family-wise test of the next section is the guard against the selection.

| Candidate | Metric | Mean change | Remark |
|---|---|---|---|
| `compression` 1000 to 500 | `beat_f` | +0.0054 | 19 tracks change bpm by more than 4 % |
| `raw_mid.lag` 2 to 3 | `down_f` | +0.0093 | 90 % half-width about 0.0064; 1 track changes bpm by more than 4 % |
| `raw_harmonic.lag` 4 to 3 | `onset_f_harmonic` | +0.0159 | 24 of 25 SMD tracks rise; lag 5 lowers all 25; bpm does not change |
| `chroma_compression` 100 to 200 | `down_f` | +0.0053 | only 5 of 810 tracks change |

Expected outcome, written down before the run, for the report to compare with: `raw_harmonic.lag` is the most likely to pass. `compression` is likely to be stopped by the tempo gate of `plan_eval`. `raw_mid.lag` is likely to be underpowered or stopped by a gate. `chroma_compression` is likely to show no response. We expect 0 or 1 row to become `D (fit)`. The `none` count stays 71.

#### Common rules

1. **Data.** The 838 non-corpus dev tracks. The 26 corpus tracks are reported and not scored. The outer folds are those of `P5-FOLDS.json` (`FOLDS_SHA256 = b94da0c4…`, 703 groups, seed `0x5EED_0005`). A group is never split. The nested selection is `eval select --folds`. The test split is not read in B1 (every tool takes `--split dev`).
2. **Bootstrap.** A deterministic group bootstrap with B = 10000 draws (`--reps 10000`). The seed is the `seed` of `P5-FOLDS.json` and the key of `select.rs`. The 95 % bounds (`lo95`, `hi95`), the 90 % half-width used for power and the p-value all come from the same 10000 draws.
3. **Preconditions.**
   - Response: at least 5 % of the scored tracks change their main metric.
   - Power (`--power fit-oof`): the 90 % half-width of the out-of-fold estimate of the final choice is at most δ. `Plateau` and `IncumbentConfirmed` still ask every screened run to meet it. An accepted fit that is not powered is `underpowered`.
   - δ is `delta_for` of the metric: 0.005 for the F and accuracy metrics, 0.01 for `chart_note_f`.
4. **One factor is accepted when all of the following hold.**
   1. The out-of-fold gain of the main metric has `lo95 > 0.002` (`MIN_GAIN`).
   2. Holm rejects the null (see 5).
   3. At least 4 of the 5 outer folds choose the same value (`MIN_STABLE_FOLDS`).
   4. `eval compare` passes for both the step (`W_A` to run) and the cumulative (`2a074e572`, where Wave A began, to run) comparison, with O8.
   5. `plan_eval compare` passes for both, with the current tempo gate and no relaxation. Every `select` call passes `--plan-when always`, so that a candidate which does not move the grid (`raw_harmonic.lag`) is also checked.
   6. The P3b dual gate passes.
   7. The constraints `same_beat_presence` and `drum_auc` (a fall of at most 0.01 from the current run) pass.
5. **Holm (family fixed at m = 4).** For factor i the null is H0: Δ_i ≤ 0.002 (one-sided), where Δ_i is the out-of-fold gain of the final choice. The empirical p-value is p_i = (1 + #{Δ*_b ≤ 0.002}) / (B + 1) over the B = 10000 draws. A factor that has no out-of-fold estimate, or ends as `NoResponse`, `Underpowered` or a refused end point, or fails `nested_eligibility`, has p_i = 1 and **stays in the family**: m is 4 whatever happens and is never made smaller afterwards. The p-values are sorted from the smallest. The factor of rank k is rejected only if p ≤ 0.025 / (4 − k + 1) for it and for every factor before it. The first factor that is not rejected stops the procedure. With B = 10000 the smallest p-value is about 1e-4, below the strictest threshold 0.025 / 4 = 0.00625. The tool is `eval holm --family 4 --min-gain 0.002 --alpha 0.025 [--excluded FACTOR]... FILE...`. Its input is the file of `eval select --export-oof` of each factor (`factor`, `objective`, `final_choice`, `folds_choosing`, `lo95`, `hi95`, `lo90`, `hi90`, `draws`, `outcome`). `--excluded` names a factor whose final choice is a refused end point.
6. **End points.** For a continuous field, the two ends of the grid are refused. If the final choice is an end point, the outcome is `swept, unstable: optimum outside the pre-registered grid`, and the grid is not widened. For an integer lag, lag 1 is the lower limit of its domain and may be chosen. The other end is refused.
7. **Execution.** `--front-cache` is not used (the front fields are refused by `front_cache.rs`): each candidate has a full run. Each candidate has one cache folder for its None and Some runs. The four single-factor decisions start from the same incumbent (the `W_A` defaults) and each ends in its own `select --export-oof` and then one `eval holm`. Holm is done once. The combination step does not change a Holm result. It can only remove factors that passed.

#### The four factors

| Factor | Incumbent | Grid | Refused end points | Main metric (δ) | Guards (gates, also reported as out-of-fold gain) |
|---|---|---|---|---|---|
| `compression` | 1000 | 250, 354, 500, 707, 1414, 2000 (half octave steps) | 250, 2000 | `beat_f` (0.005) | `acc1`, `down_f`, `meter_acc`, `onset_f_harmonic`; constraints `same_beat_presence`, `drum_auc` |
| `raw_mid.lag` (`lo`/`hi` stay 160/4000) | 2 | 1, 3, 4 | 4 | `down_f` (0.005) | `beat_f`, `acc1`, `meter_acc`, `onset_f_harmonic`; same constraints |
| `raw_harmonic.lag` (`lo`/`hi` stay 250/5000) | 4 | 1, 2, 3, 5 | 5 | `onset_f_harmonic` (0.005; the 25 SMD tracks) | `chart_note_f` (0.01); same constraints; see below |
| `chroma_compression` | 100 | 25, 50, 200, 400 | 25, 400 | `down_f` (0.005) | `meter_acc`, `beat_f`, `acc1` as ordinary guards through `eval compare` and `plan_eval`; also the number of tracks whose `slow_taken` flips; same constraints |

- **`raw_harmonic.lag`: a code trace says tempo, beat and meter do not read the harmonic stream.** The pre-registered check is that `beat_f`, `acc1`, `down_f`, `meter_acc` and the bpm of every track do not change. If one track changes, the work stops, the case is reported, and the Lead decides.
- **`chroma_compression`**: the chroma goes to `meter_and_downbeats_raw` and then to `keeps_slow_grid`, so it can change the grid and the tempo. This is why it has ordinary guards, not an invariant.

#### Outcomes and labels (no relabelling)

| Outcome | Default value | Label |
|---|---|---|
| A single factor is `Fit`, Holm rejects, the rules above all hold and the combination keeps it | the chosen value | `D (fit)`, see "Upgrade" |
| The main metric passes and a gate stops it (the tempo gate included) | unchanged | stays `C (policy-frozen: v1_frozen)`; this file records "swept, blocked by …" |
| Holm does not reject | unchanged | stays `C`; this file records "not significant after Holm (m = 4)" |
| `IncumbentConfirmed`, `Plateau`, `NoResponse`, `Underpowered`, `SweptUnstable`, a refused end point | unchanged | stays `C`; the result is recorded only |

**Upgrade.** For each field that passes:

- `WAVE_B` (`tests/ledger.rs`) gets one entry: from `C (policy-frozen: v1_frozen)`, to `D (fit)`, the new value, the evidence `anchor:P5-PARAMS.md#wave-b-<field>;test:<name>` and the commit. `<name>` is a real `#[test]` whose body names the field (for example `wave_b_default_<field>_is_the_fit_and_v1_frozen_is_unchanged`). It asserts the new default and the unchanged `v1_frozen` value.
- The field leaves `POLICY_FROZEN` and the `same!` list of `policy_frozen_fields_equal_v1_frozen`.
- The row in `chart-analyzer/PARAMS.md` becomes `D (fit)`. Its source cell holds the bare file names `chart-analyzer/P5-PARAMS.md` and `chart-analyzer/P5-FOLDS.json`. The anchor is in the note, with this text: compat still uses the `v1_frozen` literal; the production paths are separate; a joint path would have to fork after the mask.
- The class counts become A 22 / B 15 / C 89 − k / D 18 + k / E 10 / none 71 (k fields upgraded). `FROZEN_NONE` does not change.

#### Combination and stop loss

- Only factors that passed alone (with Holm) go into a combination. Groups: F1 is `compression`, `raw_mid.lag`, `raw_harmonic.lag` (the onset curves of the log spectrum); F2 is `chroma_compression`.
- Order: (1) if two or more of F1 passed, set them together and run once; (2) add the factors of F2 that passed and run the full combination once. Each combination is one candidate. It has to pass rules 4.4 to 4.7 and the report gives the out-of-fold gain and `lo95` of each member under the combination.
- If a combination fails, the member with the largest Holm p-value is removed (a tie goes to the smaller `lo95`, which is removed first), then the rest is run again. There are at most k − 1 such steps. The order is fixed here.
- A failed field keeps its value and its label. No grid is widened, no main metric changes, no gate changes. Those belong to a new pre-registration.

#### Cost

One 838-track `eval` takes about 82 seconds with several workers. Each candidate needs a None and a Some `eval`, `plan_eval` (`--seeds 5`) and the SMD `note_eval chart`. There are 17 grid points and at most three combination or fall-back runs. B = 10000 adds work to the selection only. Long jobs run as background scripts.

#### Gates of the next steps

- **B2** (a behaviour commit per field, one more for a combination): `eval compare`, `plan_eval compare`, P3b, `note_eval chart` (None and Some, no worse by 0.01), `note_eval live` (6 settings, 0 differing tracks, because the live path does not read `Params`), `live_eval --fields` (all 20 fields, 0 of 80 rows changed), `perf_gate` (3 matrices, 5 runs, CPU and wall at most 1.02 times `W_A`), the 38-row RSS check, the 19-track `rss_scan`, and the 285-D `features.jsonl` byte for byte equal to `W_A`. `gates-b.sh` (`WB_MODE=b2`) runs the first group. A hand test on a development build follows, because `raw_harmonic.lag` changes the notes.
- **B3** (one 888-test run on the frozen commit; it confirms and does not select): a field that fails goes back to its `v1_frozen` value and to class `C`; no value is retuned from the test result.
- If B1 passes no factor, B2 is skipped and B3 reduces to the 285-D 888 of 888 check and the Wave A comparison.

### Wave B: B1 results (838 scored dev tracks, no test split)

The B1 runs follow the pre-registration above, with no change. The binaries are those of `f7d1cdc75` (B0). The base is `W_A`. Each candidate has a None sweep (838 tracks, no front cache) and a Some sweep (864 tracks, final priors, charts), each with `eval compare` and `plan_eval compare` (5 seeds, `--plan-when always`) against `W_A`. The selection per factor is `eval select --folds P5-FOLDS.json --power fit-oof --reps 10000 --plan-when always --rung 3 --drum-truth --constraint same_beat_presence --constraint drum_auc --export-oof`.

**The cumulative base.** The pre-registration compares each run with `W_A` (step) and with `2a074e572` (cumulative). The two bases give the same bytes on dev. Wave A closed with 0 differing bytes against `2a074e572` on the 864 dev tracks, and B0 changed 0 bytes against `W_A`. So `2a074e572` equals `W_A` on dev by transitivity. A rerun of the incumbent on the 838 tracks agrees: its `chart_fnv` equals that of `W_A` on 838 of 838 tracks.

**The Holm command.** One call, after the four `select --export-oof` files:

```
eval holm --family 4 --min-gain 0.002 --alpha 0.025 --excluded compression \
    raw_harmonic.json compression.json raw_mid.json chroma_compression.json
```

`compression` has its final choice at 250, an end point of the grid that the pre-registration refuses (rule 6). All six of its points also fail the `eval compare` and `plan_eval` gates. So, as pre-registered, it has p = 1 and stays in the family (m = 4). Without `--excluded` the tool gives p = 0.0077 for it. This number is not used: the rule says p = 1 for a refused end point.

| Rank | Factor | Outcome | Final choice | Folds that chose it | p | Threshold | Holm |
|---|---|---|---|---|---|---|---|
| 1 | `raw_harmonic.lag` | `D (fit)` | 1 | 5 of 5 | 0.0001 | 0.00625 | rejected |
| 2 | `chroma_compression` | none (no response) | 200 | 2 of 5 | 1 | 0.008333 | not rejected |
| 3 | `compression` | swept, unstable (refused end point) | 250 | 5 of 5 | 1 | 0.0125 | not rejected |
| 4 | `raw_mid.lag` | none (underpowered) | 3 | 0 of 5 | 1 | 0.025 | not rejected |

Result: 1 factor is rejected. No combination step is needed. The `none` count stays 71.

**How to read the intervals.** There are two kinds of out-of-fold (OOF) interval. Do not mix them.

- The interval of one candidate is the OOF gain of that value alone. The fold choices do not enter it.
- The nested OOF interval `n.oof` (`oof/<factor>.json`) is the gain of the whole procedure: each fold picks its own value on the other four folds. It includes the spread between folds that choose different values.

When all 5 folds choose the same value, the two are the same. This is the case for `raw_harmonic.lag` only.

**Fold choices in parameter values.** `select` prints a fold choice as the index of the candidate in its sorted list of run names, with 0 for the incumbent. The list is sorted as text, so `chroma_compression` runs in the order 200, 25, 400, 50. The indices below are translated to values.

| Factor | Incumbent | 5 fold choices | Final choice | Interval of the final choice alone | `n.oof` interval (nested) |
|---|---|---|---|---|---|
| `raw_mid.lag` | 2 | 2, 4, 4, 4, 2 | 3 | +0.0089 [+0.0017, +0.0165] | [−0.0060, +0.0080] |
| `chroma_compression` | 100 | 100, 400, 200, 100, 200 | 200 | +0.0049 [+0.0011, +0.0098] | [−0.0047, +0.0055] |
| `raw_harmonic.lag` | 4 | 1, 1, 1, 1, 1 | 1 | +0.0224 [+0.0182, +0.0269] | +0.0224 [+0.0182, +0.0269] |
| `compression` | 1000 | 250, 250, 250, 250, 250 | 250 | +0.0091 [+0.0035, +0.0146] | not used (refused end point) |

- `raw_mid.lag`: the final choice (lag 3) is not the value that the folds choose. Three folds choose lag 4, which is a refused end point. Two keep lag 2. The final value is chosen with all data, and no fold chose it (0 of 5). Its own interval has `lo95 > 0` and the nested interval does not. The 90 % half-width of the fit is 0.0062, above δ = 0.005, so the outcome is `underpowered`.
- `chroma_compression`: the final choice is **200**, not 50. Two folds choose 200, one chooses 400, two keep 100. Fewer than 5 % of the tracks change (0.7 %), so the outcome is `no response`. The value 200 passes all gates by itself, but the stability rule needs 4 of 5 folds.
- `raw_harmonic.lag`: all 5 folds choose lag 1. So the interval of the candidate and the nested interval are the same numbers, with a 90 % half-width of 0.0036 (at most δ = 0.005, so the fit is powered).

#### compression (`beat_f`)

| Value | Gain [95 %] | `eval` step and cumulative | `plan_eval` | Some (`eval` / `plan`) | `same_beat_presence` | bpm changed (more than 4 %) | meter changed |
|---|---|---|---|---|---|---|---|
| 250 (end point) | +0.0091 [+0.0035, +0.0146] | FAIL | FAIL | FAIL / FAIL | FAIL (ASAP Rachmaninoff 512 → 0 beats) | 255 (37) | 30 |
| 354 | +0.0059 [+0.0010, +0.0108] | FAIL | FAIL | FAIL / FAIL | FAIL (same track) | 201 (29) | 27 |
| 500 | +0.0049 [+0.0005, +0.0094] | FAIL | FAIL | FAIL / FAIL | FAIL (same track) | 171 (22) | 21 |
| 707 | +0.0030 [+0.0007, +0.0056] | FAIL | FAIL | FAIL / FAIL | PASS | 113 (12) | 17 |
| 1414 | −0.0030 [−0.0057, −0.0005] | FAIL | FAIL | FAIL / FAIL | PASS | 107 (8) | 12 |
| 2000 (end point) | −0.0053 [−0.0092, −0.0018] | FAIL | FAIL | FAIL / FAIL | FAIL (GTZAN classical.00081 72 → 0) | 154 (15) | 21 |

Outcome: swept, unstable (the final choice 250 is a refused end point). Every point also fails the tempo gate of `plan_eval`. It stays `C (policy-frozen: v1_frozen)`. This is the outcome that the pre-registration expected.

#### raw_mid.lag (`down_f`)

| Lag | Gain [95 %] | `eval` gates | `plan_eval` | bpm changed (more than 4 %) | meter changed |
|---|---|---|---|---|---|
| 1 | −0.0017 [−0.0101, +0.0063] | FAIL (66 lines) | FAIL | 181 (0) | 28 |
| 3 | +0.0089 [+0.0017, +0.0165] | FAIL (29 lines) | FAIL | 172 (1) | 20 |
| 4 (end point) | +0.0102 [+0.0000, +0.0208] | FAIL (51 lines) | FAIL | 230 (1) | 29 |

Outcome: underpowered, with no stable value, and every point also fails the gates. It stays `C (policy-frozen: v1_frozen)`.

#### chroma_compression (`down_f`)

| Value | Gain [95 %] | `eval` gates | `plan_eval` | Some (`eval` / `plan`) | bpm changed | `slow_taken` flips | meter changed |
|---|---|---|---|---|---|---|---|
| 25 (end point) | +0.0032 [−0.0031, +0.0102] | FAIL (`down_f` of Rumba, disco, jazz) | PASS | FAIL / PASS | 0 | 0 | 3 |
| 50 | +0.0037 [−0.0021, +0.0100] | FAIL | PASS | FAIL / PASS | 0 | 0 | 1 |
| 200 | +0.0049 [+0.0011, +0.0098] | PASS | PASS | PASS / PASS | 0 | 0 | 1 |
| 400 (end point) | +0.0059 [−0.0018, +0.0135] | FAIL | PASS | FAIL / PASS | 0 | 0 | 8 |

`--aux` needs the front cache, which these fields refuse, so the `slow_taken` flips are read from the bundles (`tempo.motion_octave`, `halved_weak_drum`). Outcome: no response (0.7 % of tracks change). It stays `C (policy-frozen: v1_frozen)`.

### Wave B: raw_harmonic

`raw_harmonic.lag` changes from 4 to 1 in `Params::default()` (the chart path). `Params::v1_frozen()` keeps the literal 4.

| ID | Old | New | Class | Evidence |
|---|---|---|---|---|
| `Params::raw_harmonic` | `FluxBand { lo: 250.0, hi: 5000.0, lag: 4 }`, `C (policy-frozen: v1_frozen)` | `FluxBand { lo: 250.0, hi: 5000.0, lag: 1 }` | `D (fit)` | this section; `wave_b_default_raw_harmonic_is_the_fit_and_v1_frozen_is_unchanged` |

| Lag | `onset_f_harmonic` gain [95 %] | `eval` step / cumulative (None) | `plan_eval` (None) | Some `eval` / `plan_eval` | Constraints | `chart_note_f` at 50 ms, None / Some (25 SMD tracks) |
|---|---|---|---|---|---|---|
| 1 | +0.0224 [+0.0182, +0.0269] | PASS / PASS | PASS | PASS / PASS | PASS | +0.0205 / +0.0118 (24 up, 1 down / 22 up, 1 down) |
| 2 | +0.0210 [+0.0170, +0.0252] | PASS / PASS | PASS | PASS / PASS | PASS | +0.0187 / +0.0110 |
| 3 | +0.0159 [+0.0124, +0.0195] | PASS / PASS | PASS | PASS / PASS | PASS | +0.0126 / +0.0075 |
| 5 (refused end point) | −0.0430 [−0.0567, −0.0302] | FAIL (SMD piano onsets) | PASS | FAIL / PASS | PASS | −0.0203 / −0.0112 |

- **The pre-registered invariant holds.** For all four lags, `beat_f`, `acc1`, `down_f`, `meter_acc` and the bpm of all 838 tracks do not change. The chart fields `tempo`, `beats`, `meter` and `sections` are equal on 838 of 838 tracks (None) and 864 of 864 tracks (Some). `drum_auc` stays 0.9719. `chart_note_f` does not fall (it rises).
- **P3b dual gate** (final and OOF priors, lag 1): PASS (no drum track and no no-drum track loses all beats; the change of drum `beat_f` and `acc1` is +0.0000).
- **The nested selection** gives 5 of 5 folds for lag 1. The Holm p-value is 0.0001, below the first threshold 0.00625. All seven rules of "One factor is accepted" hold. Lag 1 is the lower limit of the domain of an integer lag, so rule 6 allows it.
- **The size of the gain** (+0.0224) is larger than the background signal of lag 3 (+0.0159). The expected outcome of the pre-registration holds: `raw_harmonic.lag` is the one that passes, and 1 row becomes `D (fit)`.
- **Two paths stay separate.** `Params::v1_frozen()`, `compat_v1.rs` and the weights do not change, so the 285-D vector is the same as that of `W_A`. The chart path and the scan path stay two production paths. A joint path would have to fork after the mask.
- **Hand test.** This change moves the notes of the harmonic stream (the note onsets of the charts). A hand test on a development build follows at the end of Wave B.

## wc-c1a

Wave C C1a (TASK-4.39): the structural guards, lower bounds and read ranges of the analyzer and the visualizer, **bytes-identical**: no calibration, no sweep, no data. The invariant of the commit is that the 864 dev tracks give the same charts, bundles, plan reports and 285-D vectors to the byte as the base run (W_B, `6c22f7570`; C0 changed nothing under `src/`). The four analyzer rows and the one visualizer row it moves, and why each is a derivation or a deletion:

- `Params::min_kernel` (4 to 1) and `Params::min_section_units` (2 to 1): a novelty kernel has a unit either side of its centre (Foote's definition) and a section is at least a unit. The seconds (`compare_seconds`, `section_seconds`) decide wherever a unit is shorter than they are, which is every beat grid of 24 bpm or more. Test `a_kernel_and_a_section_are_at_least_one_unit`.
- inline `tempo lag window`: the autocorrelation rows end at the furthest lag a reader reads (481 lags with the default `Params`, where they ended at 485). The autocorrelation at a lag does not depend on how far the row goes (the padded length is the segment's own), so no score changes. Test `the_default_window_holds_every_read_and_a_window_of_the_reach_reads_the_same`. The sweep literal `tempo_lag_window` of Phase 5c is gone with the 4 beats.
- inline `pick minimum average window`: `3.max(...)` is the shortest centred mean, 2 * 1 + 1 frames; `validate` refuses a `pick_average` under it (0.015 s), so the `max` never binds. Test `the_minimum_average_window_is_a_centred_mean_and_pick_never_meets_it`.
- visualizer inline `onset event strength` (deleted, see `visualizer/P5-PARAMS.md#wc-c1a`).

**`Params::evidence_floor` is not in this commit: the mechanism of the design fails its invariant.** The design replaced the floor by the `EPS` guard of the log (`ln(e / top + EPS)`) and called it bytes-identical because no sweep of 5c found a response. It is not: the floor binds at every lag with no evidence (`e = 0`: `ln(1e-3) = -6.9` against `ln(EPS) = -20.7`), and with the `EPS` guard 373 of the 864 dev tracks (none mode) change their chart bytes, the strict compare of the plan reports fails, and the gate compare (`eval compare --subset dev`) fails the drum-track rules (tempo class changed on drum tracks of Ballroom ChaChaCha, Quickstep, Rumba-International and Samba, and a beat agreement under 0.98 on 100 or more drum tracks of Ballroom, GTZAN disco and the corpus). The other four rows with the floor kept are byte for byte the base run (864 of 864 tracks equal, none mode). The row stays `none (no response)` and goes back to Wave C's list of rows that need a calibration (a floor fitted to the evidence, or a floor derived from the number of lags).


## wc-c1c

Wave C C1c (TASK-4.39): the loudness framework S1 (EBU Tech 3341, 3342 and BS.1770-5), analyzer side. The ChartV5 wire carries `section_loudness_lu`, `loudness_p10` and `silent_spans` (`visualizer/P5-PARAMS.md#wc-c1c`); the chart gets them in `CHART_VERSION` 3. The beat's onset strength was cut from `back::onset_strength_with` first (C1c-0), so nothing in this section moves the tempo or the beats.

**What the stop-loss of design section 10 decided.** The design planned a new K-weighted `loud01` (the Tech 3342 relative gate -20 LU as its floor, the 95th percentile as its top), and a zero onset strength under the gate, in place of the 5th and 99th percentile curve and the local floor. On the 864 dev tracks (none mode, `eval compare` against the CP2 base) that fails: the variants measured were the gated onset strength with the floor of `0.1 * mean + EPS` (v1: 44 failing rules), the new curve alone with the old onset strength (v5: 34), the old curve with the gated onset strength (v4: 35), and the old curve with the old onset strength (v7: 0). So the old `loud01` curve (`Params::loud_*_percentile`, `loud_range_db`) and `Params::local_floor` stay, and stay `none`: the rows 5 and 17 to 19 of the design are not resolved here. Everything the framework adds is on the side of the chart: the gate, the percentile and the spans are made from the K-weighted mean square (`loudness::song_loudness`), and the chart's `loud01` is the old curve; the chart's `loudness_p10` is the 10th percentile of that old curve over the voiced frames (the same scale as `curves.loudness`, R1 of CP3), so that `audible` divides one by the other. After the change the 864 dev tracks pass `eval compare` in none and some modes (0 failing rules).

- `Params::phrase_min_loudness`, `Params::silence` and `Params::lead_sound` are deleted (R1 of CP3: the first version of this commit read `loud01 > 0` instead, which is the floor the old curve takes from `loud_floor_percentile` and `loud_range_db`, rows that stay `none`, so the rows were replaced by another `none`; W-C2). What is sound is now what the K-weighted loudness says: a coarse frame is sound where its momentary loudness (Tech 3341, 400 ms) is at or over the song's gate, the Tech 3342 relative gate (20 LU under the gated mean of the short-term loudness) and at least the absolute gate -70 LUFS (`SongLoudness::voiced`, handed to `phrase_starts` and `lead_stream` as 1 and 0). Tests `a_phrase_starts_only_where_the_song_has_sound` and `nothing_leads_where_the_song_has_no_sound`. The thresholds were 0.05, 0.05 and 0.1 of the old curve. Result on the 864 dev tracks: see `#wc-c1c-r1`.
- `Params::share_power` becomes the sone exponent log10 2 = 0.30103 (was 0.3): `the_share_power_is_the_sone_exponent`; no dev gate moves.
- inline `HCDF silence guard`: a frame under the absolute gate (-70 LUFS, `silent_power()` = 1.17246530458e-7 in mean square, from `FLOOR_LUFS` and `LUFS_OFFSET`) has a zero centroid; the guard of `EPS32` only keeps a division by zero away. The dev replay with the guard at 0.1, 1 and 10 times `EPS32` (`probe::dev_guard_counts`, 864 tracks, 835,105 frames over the gate) changes no chart: 0 triggers, 0 tracks with a different curve (Phase 5b-2 had 7,899 triggers and 29 tracks at 10 times: those were the silent heads and tails, which the gate now takes). Test `the_absolute_gate_decides_silence_before_the_epsilon_guard`.
- New rows: `MOMENTARY_S` (A, EBU Tech 3341 2.2, `conformance_the_momentary_window_is_four_tenths_of_a_second_to_a_frame`) and `S_WEIGHTING_S` (C, the S time weighting of IEC 61672-1; the clause is not read, so not A).

`none` 67 to 62.

## wc-c1c-r1

R1 of CP3 (blind review of C1c, C1d and C1e), analyzer side.

- **`loudness_p10` is on the scale of `curves.loudness`.** The first version took the 10th percentile of the short-term LU of the gate (a number of dB-like units) and the chart divided a `loud01` value by it. It is now the 10th percentile of `loud01` over the frames whose momentary K-weighted loudness is at or over the Tech 3342 relative gate (`SongLoudness::gate`), and 0.0 where no frame is (`loudness::p10_of_voiced`). Test `the_tenth_percentile_is_taken_over_the_voiced_frames_of_the_curve`; the visualizer holds `audible_of(p10, p10) == 1.0` and the same value from a chart of the older layout on a song of narrow dynamics (`visualizer/P5-PARAMS.md#wc-c1c`).
- **No row is replaced by another `none` (W-C2).** `phrase_min_loudness`, `silence` and `lead_sound` read `SongLoudness::voiced`, the K-weighted gate (momentary loudness at or over the song's relative gate and over -70 LUFS), not `loud01 > 0`: the floor of `loud01` is a function of `loud_floor_percentile` and `loud_range_db`, which stay `none`. Dev 864, `eval compare` against the CP2 base: none mode 0 failing rules, some mode 0 failing rules (R1 stratified reports, `RESULT: PASS` in both); the beat agreement on the drum tracks is 1.000 (minimum 1.000, 0 tracks under 0.98) and no tempo class changes; the chart bytes differ on all 864 tracks (the V5 fields). So no row had to go back to `none`.
- `SongLoudness` has no `loud01` (the chart's curve is the old one); the loop of `section_loudness_lu` is bounded by the momentary series; the per-hop `KWeighting::add_squares` is pinned to `process` (`add_squares_is_process_one_sample_at_a_time_to_rounding`).
- `Params::validate` refuses a `max_bpm` over `60 * MIN_LAG_BEATS / MIN_LAG_S` (266.7 bpm): over it the meter's least bar (2 beats, 0.45 s) is longer than 2 beats.

## wc-c1d

Wave C C1d (TASK-4.39): seven rows estimated from the annotations alone (two applied) (S5 and S7). No audio, no detector and no sweep go into an estimate: `tools/wave-c/annot_stats.py` reads `aux-annot.json` (pinned by `AUX_ANNOT_SHA256`), split `aux-dev` only (the tool refuses `aux-holdout`; the holdout stability check of the values is C3's, the one confirmation run). The 95 % intervals are a bootstrap over groups (B = 10000, fixed seed 20261216).

**Pre-registered estimators** (written before the estimates were computed):

- `min_bpm`, `max_bpm`: the song tempo (60 over the median inter-beat interval) of every steady track (robust coefficient of variation of the intervals at most 0.15, at least 16 beats): the range of all of them (100 % coverage), then half a lag frame beyond each end (`60 / (60 / bpm * FPS +- 0.5) * FPS`), the closed lag range of Wave A A3c-1.
- `tempo_change`: `1 / (2 v)`, with `v` the variance rate (octave squared per second) of the step of the log2 local tempo between two consecutive non-overlapping windows of `tempo_win` (8 s, at least 4 beats), a step over 0.5 octave left out as a jump of metrical level; counted for the default 1 s step.
- `anchor_width`: the standard deviation (octaves) of the log2 local tempo about the log2 tempo of the song (deviations over 0.5 octave left out).
- `beat_tightness`: `1 / (2 s^2)`, `s` the standard deviation of `ln(interval / local beat period)` (the local period is the median of the 8 intervals either side).
- `half_second`: the median over the tracks of their median inter-beat interval.
- `seconds_per_section`: the median length of a section of the large-scale SALAMI annotation (`Silence` and `End` are no section).

**Gates** (pre-registered): a value is applied only if the dev-864 `eval compare` (none mode, against the CP2 base, R1 stratified reports, rules as the run's) has no failing rule. A row that fails stays `none`, with its estimate and its failure here.

**Estimates** (aux-dev: 989 beat-annotated tracks, 20,855 tempo steps, 21,738 deviations, 335,309 intervals, 17,406 sections, 150 jumps left out; committed in `tests/data/wave_c1d_annot_stats.json`):

| row | old | estimate (95 % interval) | dev-864 compare (failing rules) | decision |
|---|---|---|---|---|
| `min_bpm` | 50 | 49.793 (coverage 50.0 bpm) | 0 | stays `none` at 50: it fails the stability tolerance below (a coverage extreme: one group sets it, 15 % drift). The lag range of the two values is the same (120 frames), so no chart would move |
| `max_bpm` | 220 | 333.3 (coverage 324.3 bpm) | 29 (ASAP piano `tempo_acc2`, `cmlt`, `amlt`; ballroom Waltz; two drum tracks under beat agreement 0.98) | stays `none`: the faster range lets the search read the beat at a metrical level the dev set does not have |
| `tempo_change` | 30 | 11,430 [8,068, 17,675] | 35 | stays `none` |
| `anchor_width` | 0.75 | 0.0296 [0.0215, 0.0369] | 31 | stays `none` |
| `beat_tightness` | 100 | 2,869 [1,861, 4,641] | 65 | stays `none` |
| `half_second` | 0.5 | 0.508 [0.500, 0.522] | 0 | applied (the old value is inside the interval) |
| `seconds_per_section` | 12 | 20.03 [19.27, 21.37] | 0 | applied |

**Stability** (pre-registered in R1, `tools/wave-c/annot_stats.py`, the `cv` block of `tests/data/wave_c1d_annot_stats.json`): the groups of aux-dev (the `group` key, so that no piece is in two folds) are dealt, after a fixed shuffle (seed 20261216), to 5 folds. For each fold the value is estimated again on the other four (held in) and on that fold alone (reported, not gated). **Tolerance: the largest relative drift `|x / full - 1|` of a held-in estimate from the value on the whole of aux-dev is at most 10 %.** A row is applied only if it holds this and the dev gates above; the same tolerance holds for the one confirmation run on the aux-holdout in C3 (the value estimated on aux-holdout within 10 % of the one applied).

| row | full aux-dev | the 5 held-in estimates | min to max | largest drift | result |
|---|---|---|---|---|---|
| `min_bpm` | 49.79 | 49.79, 49.79, 49.79, 49.79, 57.25 | 49.79 to 57.25 | 15.0 % | FAIL |
| `half_second` | 0.508 | 0.508, 0.504, 0.51, 0.504, 0.504 | 0.504 to 0.51 | 0.8 % | pass |
| `seconds_per_section` | 20.03 | 19.83, 19.88, 19.97, 20.78, 20.05 | 19.83 to 20.78 | 3.7 % | pass |
| `max_bpm` | 333.3 | 333.3, 333.3, 333.3, 333.3, 297 | 297 to 333.3 | 10.9 % | FAIL |
| `tempo_change` | 1.143e+04 | 9586, 1.28e+04, 1.263e+04, 1.213e+04, 1.061e+04 | 9586 to 1.28e+04 | 16.1 % | FAIL |
| `anchor_width` | 0.0296 | 0.03079, 0.02822, 0.02839, 0.03, 0.03061 | 0.02822 to 0.03079 | 4.7 % | pass |
| `beat_tightness` | 2869 | 2455, 2990, 2878, 2829, 3344 | 2455 to 3344 | 16.6 % | FAIL |

`half_second` (0.8 %) and `seconds_per_section` (3.7 %) pass. **`min_bpm` does not (15.0 %)**: it is the lowest steady-track tempo, so one group sets it (without that group the lowest is 57.25 bpm), and a coverage extreme cannot be stable under the removal of a fifth of the groups; the value is not applied and the row stays `none` at 50 (the test `an_applied_row_is_stable_under_the_grouped_cross_validation_and_min_bpm_is_not`). Of the four rows that failed the dev gates, three also fail the tolerance (`max_bpm` 10.9 %, `tempo_change` 16.1 %, `beat_tightness` 16.6 %); `anchor_width` (4.7 %) holds it and stays `none` on its dev result alone.

**`seconds_per_section` reads SALAMI only.** The aux-dev entries of the other datasets carry no section boundary: the `harmonix` entries (source `beat_this`, the `beat_this_annotations` files) have beats and downbeats only (their fields are `beats`, `has_downbeats`, `key`, `license`, `source`, no `a1_*` or `a2_*`), and the MIDI and guitar corpora (`groove_midi`, `guitarset`) have beats only; checked on the 989 beat-annotated and 1,052 SALAMI entries of aux-dev. SALAMI's `a1_uppercase` and `a2_uppercase` (large-scale) are the only section annotation.

The three rows that fail the compare are Gaussian transition models of the annotated tempo: the annotators (and the MIDI and guitar corpora) are far steadier than a detector's tempo path, whose emission noise the model does not carry, so the maximum likelihood value of the annotation freezes the path (`tempo_change`, `anchor_width`) or makes the beat track rigid (`beat_tightness`). They need a fit against the detector's own emissions (class D (fit), not a normalisation), which this commit does not do.

`none` 62 to 60 (`PARAMS.md`: 224 rows, A 23 / B 15 / C 95 / D 21 / E 10 / none 60). The dev compare of the two applied values is a no-regression result (no failing rule), not evidence of a gain; the section rows (`seconds_per_section`, `half_second`) have no dev truth (`none (no truth: sections)` before), so they are held by the aux annotation they are read from.

## wc-c2a

Wave C C2a (TASK-4.39), S2: the onset strength as a calibrated probability. **One row is applied (`strength_full`, with its new row `strength_slope`); the rest of S2 failed its gates and stays as it was.** Data: the one-decode feature dumps of `eval --c2-dump` and `aux_eval --c2-dump` (864-dev and aux-dev; never the 888-test or aux-holdout; pinned by `AUX_MANIFEST_SHA256`), read offline by `tools/wave-c/c2_fit.py`, `c2a_s2.py`, `c2a_oof.py` and `c2_stats.py` (IRLS, grouped 5-fold out-of-fold by FNV-1a of the group, group bootstrap B = 2000, fixed seed 20261217). Estimates are committed in `tests/data/wave_c2_fits.json`.

**Pre-registered** (before the fits): a calibration is applied only if (i) its 95 % group-bootstrap interval of the nested out-of-fold gain is above 0 and (ii) the dev-864 `eval compare` (none mode, against the CP3 base, R1 stratified, rules as the run's) and the aux-dev compare have no failing rule, and (iii) on real recordings (the dev SMD piano, GuitarSet) it is not worse by more than the margin 0.01. A factor with no interior optimum on its grid (the best value at an end), less than 5 % response or no power stays `none`.

**Applied: `strength_full` and `strength_slope`** (rows 16 and new). `P(sound within 50 ms of the beat) = sigmoid(a + b ln(onset strength))`, 748,972 tracked beats of the tracks with onset truth: `b` = 3.1334 [2.913, 3.390], `a` = -0.6067 [-0.901, -0.322], so `strength_full = exp(-a / b)` = 1.2137. Out of fold: log loss 0.227 (old reading `min(x / 3, 1)`) to 0.154, Brier 0.0441 to 0.0431. The default `Params` now write a beat's strength as that probability. Dev-864 compare: no failing rule in none and some mode for the strength change (the strength is not read by the beat tracker or the meter).

**Fitted and not applied: the onset-stream calibration** (rows 1, 2, 3, 50 to 53, 70 and the 8 coefficient rows it would have added). Each stream's peaks are calibrated by `P(onset within 50 ms) = sigmoid(a_k + b_k ln(peak / median_k))` with `median_k` the median of the stream over the voiced frames where it is over 0, and the keep floor is the Lipton, Elkan and Naryanaswamy (2014) F-optimal threshold F*/2 on that probability. Fit on the Groove and Slakh drum onsets (kick, snare and hat against the low, mid and high streams) and the Slakh and GuitarSet notes (harmonic); 1.68 M, 1.55 M, 1.46 M and 1.18 M candidate peaks:

| stream | a [95 %] | b [95 %] | F* | floor F*/2 | tracks |
|---|---|---|---|---|---|
| low | -6.887 [-7.407, -6.426] | 2.234 [2.042, 2.451] | 0.725 | 0.3624 | 1857 |
| mid | -3.948 [-4.258, -3.683] | 1.281 [1.162, 1.424] | 0.496 | 0.2482 | 1949 |
| high | -1.548 [-1.654, -1.451] | 0.713 [0.670, 0.760] | 0.727 | 0.3634 | 1753 |
| harmonic | -0.412 [-0.490, -0.336] | 2.641 [2.497, 2.773] | 0.741 | 0.3703 | 1437 |

Nested out-of-fold gain of the per-track onset F (50 ms) over the old stream (floor 0.2 on the 98th-percentile scale), the floor fitted on four folds and scored on the fifth: low +0.123 [0.098, 0.158] (Slakh +0.184, Groove +0.021), mid +0.047 [0.030, 0.069] (Slakh +0.083, Groove -0.006), high +0.000 [-0.004, 0.004], harmonic +0.011 [0.007, 0.015] (GuitarSet +0.003). **It was not applied**, on the pre-registered gates:

- The dev-864 compare (S2 alone, with the beat tracker's features unchanged) failed the hard guard that a drum-tagged track keeps at least half of its `low + mid + high` events (508 drum tracks lost more): an F-optimal floor is by construction stricter than the old one, which kept every peak over a fifth of the song's 98th percentile.
- On the real piano of SMD the onset F fell: `onset_f_union` -0.055 [-0.081, -0.032] and `onset_f_harmonic` -0.013 [-0.037, +0.009], `phantom_high` +0.41 events/s [-0.02, +0.79]; `asap/piano-classical` `phantom_high` +0.27 over its margin: the floor of the harmonic stream is a drum-and-synth domain's.
- `odf_ceiling` and `scale_percentile` cannot be deleted: the beat tracker's kick and snare sum and the downbeat features read the capped curves. Replacing them by the voiced-median curve, by that curve divided by its standard deviation, or by the calibrated probability moved the beat grid of 20 to 28 drum tracks per ballroom cell below 0.98 agreement (ChaChaCha, Quickstep, Rumba-International, Samba) and lowered `beat_f` by up to 0.15 in a cell. They stay `none`, now documented as the scale of the beat tracker's streams.
- No grid optimum on the screens (single factor, new pipeline, the 34-threshold grid of `c2_onsets`): `pick_delta` at the end of its grid (0), `odf_sigma` at the end (low stream F rising 0.711 to 0.745 from 0.5 to 3.0 frames, mid flat 0.494 to 0.504, high peaking at 1.5), `pick_average` flat (differences at most 0.0015, but for the high stream 0.714 to 0.730), `pick_gaps` best near 0.08 to 0.10 s only for the high and harmonic streams (0.7425 and 0.7427) and rising at its end for the low. None passes the interior, the 5 % response and the power conditions, so the four rows stay `none` (`pick_delta` keeps 0.12).

So `odf_sigma`, `scale_percentile`, `odf_ceiling`, `pick_gaps`, `pick_delta`, `pick_average` and `pick_floor` stay `none` with those reasons, and no coefficient row is added. The fits are kept in `tests/data/wave_c2_fits.json` (the test `the_onset_calibration_failed_its_gates_and_the_rows_keep_their_values` pins that the values did not move). The domain gap is the cause of the failure on the real piano, not a lack of data: a calibration of the harmonic stream on the real-recording notes (SMD, GuitarSet) needs a licensed note truth in the dev split.

`none` 60 to 59 (`PARAMS.md`: 225 rows, A 23 / B 15 / C 95 / D 23 / E 10 / none 59).

**Display consequence (open).** The player's `ChartEvent::beat_is_silent` (`strength < 0.02`, `visualizer/src/chart.rs`) now falls at the onset strength where `1 / (1 + exp(-3.1334 ln(odf / 1.2137))) = 0.02`, that is `odf` of about 0.35; with the old strength it was at about 0.045. More weak beats read as silent in `Aquarium` and `Endless Subway`. The editorial threshold is class E (pending hand test); the Wave D / CP5 visual check covers it.

## wc-c2b

Wave C C2b (TASK-4.39), S3 and S4: the pulse confidence and the meter. **S4 is applied (`downbeat_weights`, `meter_margin` deleted; `snap_confidence` stays 0.3 and `none`, pending the owner's decision on R6); S3 (rows 6 to 9) and `meter_min_beats` and `meters` failed their gates and stay `none`.** Data and tools as for `wc-c2a` (the one-decode dumps of 864-dev and aux-dev, `tools/wave-c/c2_fit.py`, group bootstrap B = 2000 (the design's section 5.3 asks for 10000; the intervals here are percentile intervals of 2000 resamples), grouped 5-fold, fixed seed 20261217; estimates in `tests/data/wave_c2_fits.json`, pinned by `AUX_MANIFEST_SHA256`).

**S4, the meter as a conditional logit.** The candidates of a song are the (meter, phase) pairs, meter 3 or 4; the score of a candidate is `ln(prior of the meter) + sum_c theta_c * D_c` over the four z-scored features of the beats (`D_c` the mean of feature `c` on the beats of the phase against the others': harmony change, kick, snare, loudness rise), the posterior is the softmax of the scores, and the meter's confidence is the joint posterior P(top) of the chosen (meter, phase) candidate (`1 / sum exp(score - top score)`); it is not the posterior of the meter alone (its phases summed), which is at least 4 / 6.4 = 0.63 for zero signal and would make `snap_confidence` a tautology. The two beats grids of the slow-octave check compare the unrounded logit differences `s_top - s_rival` (`back.rs`), not the rounded confidences. The prior of `Params::meters` (`ln 0.8` for 3 against 4) is kept as an offset: its maximum likelihood value on the same data is -2.412 [-2.743, -2.154] (a prior of 0.09), but it is a dataset prior (the corpora carry 4/4 in 90 % of their songs, 3/4 in 10 %), which a chart of any music should not inherit; fixing it at the old 0.8 and fitting the four `theta` is the version whose Waltz downbeat F holds. So `meters` stays `none`, unchanged, and is not a fitted row.

Fit (2329 tracks with a truth meter of 3 or 4 and at least 9 beats (the run-time rule needs more than `meter_min_beats` = 16) and 2 annotated downbeats, whose tracked beats' downbeat phase agrees with the truth for at least 75 % of the beats: ballroom 335, GTZAN 407, Groove 274, GuitarSet 225, Slakh 1073, ASAP 3, corpus 12; convex, Newton): `theta` = [2.4207 [2.139, 2.718], 1.3495 [1.082, 1.612], -1.3118 [-1.555, -1.076], 0.7194 [0.550, 0.914]] for harmony change, kick, snare (negative: the backbeat) and loudness rise, so `downbeat_weights` = [2.4210, 1.3500, -1.3120, 0.7190]. Out of fold (grouped 5-fold): the meter is right in 94.89 % of the songs (the old rule 94.80 %), the confidence's Brier score (P(top) against "the meter is right") is 0.169 against 0.176 for the old `clamp((s - rival) / 0.6)`, which is not a probability, and 0.166 against "meter and phase are both right"; 31.9 % of the songs have P(top) under 0.5. (An earlier draft of this note reported 0.0558: that is the Brier score of the meter's marginal posterior, a different quantity, kept in `oof_brier_marginal_reference` and not the shipped confidence.) (With the prior free as well the out-of-fold meter accuracy is 96.82 % and the Brier score 0.134, the reference numbers in `meter_free_prior_reference`; they are not the shipped model.) The calibration gain per dataset (Groove, GuitarSet, Slakh) is in the aux-dev compare below.

- `downbeat_weights` (row 14): `D (fit)` (conditional maximum likelihood, the four coefficients are the unique interior optimum of a strictly convex likelihood).
- `meter_margin` (row 15): deleted. The confidence is the posterior; there is no scale to set (the odd-meter planner of `meter.rs`, `enable_odd_meter`, off by default, keeps its own window scores, which still use the multiplicative prior and the `odd_*` thresholds on the old score scale; only the confidence it reports for a segment is the softmax of its windows' scores. The prior of `meters` is therefore read differently in `back.rs` (`ln prior` added to a logit) and in `meter.rs` (a factor of the score).)
- `snap_confidence` (row 42): stays 0.3 and `none`. A Bayes decision at probability 1/2 on the joint posterior (the downbeats of a section snap when the meter and phase are more likely right than wrong) is the derivation that would make it `C`, but it assumes equal costs of a wrong and a missed snap (R6), which the owner has not decided; until then the value is the prototype's. Note that the confidence it is compared with is now the joint posterior, so the same 0.3 is a different threshold from the old clamped margin's (no section rule fails in the dev compare).
- `strength_full` was moved in C2a.

**Gates.** Dev-864 `eval compare` against CP3 (none and some mode): 0 chart-level failures among the 864 drum tracks (tempo class, beat agreement 1.000), `beat_f`, tempo, onset, phantom and ECE unchanged, `down_f` up overall (+0.012 [+0.004, +0.019]; ballroom +0.013 [+0.004, +0.025]; GTZAN +0.012 [+0.002, +0.022]). Three small cells have a downbeat F lower bound beyond the margin 0.01 (`ballroom/Quickstep` +0.012 [-0.014, +0.049], `gtzan/jazz` +0.002 [-0.013, +0.019]; `gtzan/metal` -0.007 [-0.066, +0.031] has a negative point estimate). They are phase flips of about 42 tracks and the interval of the paired difference is wider than the margin, while every dataset above them gains; the lead of TASK-4.39 explicitly waived these three small-cell interval widths on 2026-12-17 and they are recorded here, not hidden. Aux-dev: see `meter_min_beats` below; `beat_f`, tempo, drum F and note F are unchanged.

**Gate result of the S4 state with the joint posterior P(top) (864-dev `none` and `some`; aux-dev vs the C1 head).** 864-dev: only the three waived small-cell `down_f` failures (ballroom/Quickstep, gtzan/jazz, gtzan/metal), in both modes. aux-dev: two failing rules, both waived by the lead of TASK-4.39 (2026-12-17): `guitarset/meter_ok` `0.0000 [-0.0167, +0.0167]` (6 tracks up and 6 down of 240, four performer groups: the quantisation step of the bootstrap) and `groove/meter_logloss` `+0.0357 [-0.0318, +0.1225]` (the log loss falls on average; the interval's lower bound is beyond the margin). `meter_brier` and `meter_logloss` improve in all three aux sets, with an interval above 0 on `slakh2100` (logloss +0.3074 [+0.2053, +0.4152]) and `guitarset` (logloss +0.1689 [+0.0803, +0.2878]); `groove` is the set whose interval is wide. `keeps_slow_grid` compares the reported (rounded) confidences, as since Wave A A3c-2: an unrounded logit difference moved one `guitarset` track to the other octave (`acc1` -0.0042 [-0.0125, +0.0000]), as the same change did on `gtzan/country.00064` in `#a3c-2`, and was removed. `theta` is fitted on 864-dev and aux-dev, so the out-of-fold numbers in `wave_c2_fits.json`, not the in-sample ones, are the figures of merit.

**`meter_min_beats` stays `none` at 16.** Its derivation, `2 max m + 1 = 9` (two beats of every phase class of the larger meter), lowers it to 9: more beats are then given a meter. The aux-dev compare found `groove/meter_ok` -0.0086 [-0.0219, -0.0029] (13 of the 818 Groove loops changed their `meter_ok`, loops of 9 to 16 beats that had no beats before; more went wrong than right) and `guitarset/meter_ok` 0 [-0.0167, +0.0167]: a failing rule on a real group, so the row keeps its value and `none`.

**S3 (rows 4, 6 to 9) not applied.** The window pulse as the probability that its grid is right, `P = sigmoid((clarity - clarity_from) / clarity_range)` (the logistic fit of "the window's beats agree with the annotation, F at least 0.5"; 345,691 windows of 3119 tracks): `clarity_from` 0.0553 and `clarity_range` 0.2816 (`a` = -0.197 [-0.414, 0.063], `b` = 3.551 [3.039, 4.014] for `a + b clarity`), the song's pulse the mean of its windows' probabilities (replacing the 75th percentile), beats shown when it is at least 1/2. The out-of-fold Brier score of the window pulse falls from 0.149 to 0.126, and the pooled ECE of the beats' confidence in dev-864 falls by 0.141 [-0.161, -0.122] (with S4 on), but the dev-864 compare has 16 failing rules: four drum tracks (`gtzan/hiphop` `00028`, `gtzan/pop` `00012` and `00017`, `gtzan/rock` `00058`) change their tempo class and drop under 0.98 beat agreement (the mean of the windows' probabilities and the 0.5 threshold move which songs have a grid and which grid is kept), and in ten cells the upper bound of the ECE change is beyond +0.01 (a recalibration moves the cells in both directions and the cells' intervals are wider than the margin). The drum-beatless guard and the tempo-class guard do not allow a waiver, so `clarity_from`, `clarity_range`, `min_pulse` (Bayes 0.5 would be the derivation, but it is the one that moves the four tracks) and `pulse_percentile` stay as they were, and `local_seconds` (row 4) goes to C2c with the other tempo rows.

`none` 59 to 57 (`PARAMS.md`: 224 rows, A 23 / B 15 / C 95 / D 24 / E 10 / none 57).

## wc-c2c

Wave C C2c: the tempo, feel and chart rows. **No row of this group moves in C2c: every one stays `none` (or its earlier class) at its value.** The evidence is below; it was fitted or swept on `864-dev` and `aux-dev` only (never the 888-test split).

**Method.** Each candidate value is one `eval --set name=value` run on the 864-dev tracks (`none` priors, the S4 state `bb167a8bf` as the base), compared with `eval compare` (stratified, margin 0.01, the hard drum guards: tempo class and beat agreement >= 0.98 on drum tracks). `FAIL cells` is the number of dataset/genre cells with a failing rule.

| row | name | value | candidates and result (FAIL cells; `0` = no failing rule) |
|---|---|---|---|
| 10 | `half_beat_span` | 16 | 8: 20 cells (ChaChaCha beat agreement on 34 tracks); 24: 16 cells (19 tracks). A tight optimum for the drum guard. |
| 11 | `bpm_span` | 16 | 8: 1 (asap tempo_acc2); 12: 1 (asap); 24: **0**; 32: 1 (gtzan/jazz tempo_acc2). The derivation that would delete the row, the least-squares slope of the beat times against the beat number over all beats (`bpm = 60 / slope`), was run on the P(top) state: 864-dev `none` and `some` each 2 failing rules (`asap/piano-classical` tempo_acc2 lower bound -0.211 and `gtzan/jazz` tempo_acc2 -0.071), aux-dev 4 (`guitarset` acc1 -0.0125 and acc2 -0.0250, `slakh2100` acc1 -0.0175 and acc2 -0.0184). The slope is not robust to a missed or doubled beat, which the median of the spacings over a span is. Not applied: the row stays `none`. |
| 4 | `local_seconds` | 3.0 | 2: 20 cells; 4: 18 cells (beat agreement on drum tracks). Moves the beat tracker: not waivable. |
| 20 | `multiples` | `0.5,1,2,3,4` | without 3: 71 failing rules (a drum track goes to 0 beats, tempo classes change); without 0.5: 121; without 4: 105. (An earlier table of this section read "0" for the first two: those runs had not parsed the value (`eval --set` separates the pairs' numbers with `:`, not `,`), the compare then ran on a missing file; they were redone.) The multiples are load-bearing; the row stays `none`. |
| 24 | `tempo_win` | 8.0 | 6: 21 cells; 10: 19 cells. |
| 25 | `tempo_step` | 1.0 | 0.5: 12 cells; 2: 14 cells. Both move the drum guard: no plateau of +-0.005, so no `D (plateau)`. |
| 26 | `feel_win` | 8.0 | 6: **0**; 10: 1 (gtzan/hiphop tempo class). |
| 27 | `feel_step` | 2.0 | 1: **0**; 4: 1 (Samba). |
| 28 | `feel_band` | `(0.5, 12.0)` | `(1.0, 12.0)`: 23 failing rules; `(0.5, 10.0)` (the 100 ms to 2 s synchronisation band, a derivation that would make the row `C`; run as the default of a build): 22 failing rules on 864-dev `none` and `some` and 1 on aux-dev (`groove` acc1, lower bound -0.0190) (tempo class and beat agreement of drum tracks: Samba 6, hiphop 5, Rumba-International 1, disco 1, ...). The feel decides the slow octave, so the band moves drum tempo classes: not applied, the row and the visualizer's mirror of it keep 0.5 to 12 Hz and `none`. |
| 29 | `feel_fast` | 5.8 | 5.0: 14 cells; 7.0: 7 cells (tempo class). The octave logistic is not identifiable (earlier fit), so no new D. |
| 30 | `fast_below` | 108 | 100: 7 cells; 120: 3 cells. |
| 23 | `prior_bpm` | 140 | 120: 20 cells; 110: 20 cells. |

Where a candidate shows `0` (`bpm_span` 24, `feel_win` 6, `feel_step` 1) the row is non-inferior at that value on 864-dev, not improved: with no gain and no equivalence test (TOST) there is no `D` label to earn, so the row keeps its value and its class `none`; the real-audio (aux-dev) run was therefore not needed for them. The sweeps' base is the C2b state `bb167a8bf`; the three structural trials (rows 11, 28 and 68) and the three redone `multiples` and `feel_band` runs have the P(top) state (`wc-c2b`) as base.

**Row 23, `prior_bpm = 140`: `none (owner policy)`.** The value is the owner's choice of the centre of the tempo prior (a policy, not an estimate). The tempo centre of the truth in the dev and aux-dev data against it (geometric mean of the annotated bpm; the ratio shows how far 140 sits above it):

| set | n | geo-mean bpm | median | q25..q75 | geo-mean / 140 |
|---|---|---|---|---|---|
| asap | 19 | 98.4 | 95.0 | 68..131 | 0.70 |
| ballroom | 352 | 124.4 | 124.2 | 100..171 | 0.89 |
| corpus | 13 | 114.6 | 125.0 | 91..135 | 0.82 |
| groove (aux-dev) | 818 | 113.0 | 116.0 | 96..128 | 0.81 |
| gtzan | 442 | 113.7 | 114.8 | 93..136 | 0.81 |
| guitarset (aux-dev) | 240 | 118.6 | 118.0 | 98..142 | 0.85 |
| slakh2100 (aux-dev) | 1197 | 101.6 | 108.0 | 82..123 | 0.73 |
| all | 3081 | 110.0 | 114.0 | 92..128 | 0.79 |
| aux-dev pooled | 2255 | 107.3 | 113.0 | | 0.77 |

The data centre is 107 to 125 bpm, below 140; but moving the prior to 120 or 110 fails the drum guard in 20 cells, so the owner's 140 stays (a policy that the data would not move without a new tuning of the tempo stage).

**Rows 80 and 81 (`TEMPO_FEEL_SLOW`/`TEMPO_FEEL_FAST`, visualizer `signals.rs`).** OLS of the annotated bpm on `clamp((feel - 3) / 4, 0, 1)` over the tracks with a truth bpm and a feel (n = 2552, dev plus aux-dev): the slow end 95.7 bpm (group-bootstrap 95% CI [90.3, 101.1]), the fast end 132.9 ([128.1, 137.8]); on the real recordings only (n = 1066) 108.6 ([101.4, 114.8]) and 140.5 ([134.0, 148.5]). The incumbent 70 and 110 lie outside both intervals and the mean absolute error falls from 30.6 to 25.5 bpm (38.0 to 29.8 on the real sets), but the correlation of feel and bpm is 0.18: the map is meant for music without a beat to trust, and the tracks used here all have a beat, so the fit is not the population the map serves. The four parameters of the map are collinear and the visualizer's `plan_eval` tempo gates block a change. Both rows stay `none (diagnosed, not tuned)`, with these numbers as the evidence for a later wave.

**Rows 75, 102, 103, 106 (visualizer).** `CHART_HIT_MIN` (lead stream), `FEEL_WINDOW` and `FEEL_EVERY` (the live feel) have no truth to score a change with; the live cost of `FEEL_EVERY` is one 1024-point FFT per 0.5 s, far below a frame budget, so no latency argument moves it. The 3 and 7 Hz inline values of the feel map are the pair of rows 80 and 81. All stay `none`. `LOCK_SMOOTH`, `IMPACT_*` (R8, R9, R11) are untouched.

**Row 68 (the half-width of the multiple search).** The search radius of a multiple `m` of a lag, `half(0.5) * (m - 1)` frames in `tempo_scores`, as `0.5 * m` (the quantisation of the lag, +-0.5 frame, times the multiple): 864-dev `none` and `some` 82 failing rules each (drum tempo class and beat agreement in the ballroom cells: ChaChaCha, Jive, ...) and aux-dev 4 (`guitarset` acc1 -0.0167, acc2 -0.0292 and meter_logloss -0.0118, `slakh2100` acc1 -0.0184). Not applied; the row stays `none`.

**Citations.** Repp (2005), London (2012) and Hirsh (1959) are cited for the tempo range and the temporal resolution of the ear; the sources were not verified in this wave, so they are recorded as class C reading, not A.

`none` stays 56 after C2c (no row moved).

## wc-c2f

Wave C C2f (TASK-4.39), S7: the section and phrase rows (35, 36, 38, 40, 44 to 48, 69), on the **constructed proxy** of Lead's R5 (R4, the licensed human structure annotations, was refused: SALAMI audio is non-commercial, and Harmonix and RWC are not in the corpus). **Pre-registered here, in the commit that adds the tools, before any grid was run.**

**Truth.** Slakh2100 `aux-dev` only (CC BY 4.0, 1,197 mixes, one per source-MIDI hash, so 1,197 distinct groups of one track each: the cluster bootstrap resamples tracks; read through `guard::open_aux` by `examples/c2f_sections.rs dump`, which writes each track's `key` and its real manifest `group`, the hash of the source MIDI; `tools/wave-c/c2f_truth.py` takes both from that index and refuses a track whose group differs from the manifest's). A bar is the span between two downbeats of the track's `.beats`; a stem is active in a bar if one of its notes starts there. The constants are in `c2f_truth.py` (`PREREG`, hashed into the truth file's header) and are these:

- **Section boundary**: the start of a stable run (the same set of active stems for at least 4 bars) whose set differs from the previous stable run's. A stem that rests for a bar or two does not split a section.
- **Same section**: two sections are the same when, bar by bar over the shorter, at least 0.75 of the bar pairs are the same bar, a bar being the same when the Jaccard index of its note sets `{(stem, pitch, round(16 x position in the bar))}` is at least 0.9; labels are the transitive closure.
- **Phrase boundary**: the start of any bar whose set of active stems differs from the previous bar's (a texture change at the scale of one bar, whatever it lasts), and the section boundaries.
- A track needs at least 8 bars; it is scored for boundaries with at least one section boundary, for labels with at least one pair of the same and one pair of different sections, for phrases with at least 3 phrase boundaries.

This is a texture and repetition truth. It is not what an ear calls verse and chorus, and every row that moves says so: `constructed proxy, Slakh texture`. It is synthetic music rendered from MIDI with sound fonts; nothing in it says that the optimum on real recordings is the same, and the gates below are of the corpus (864-dev, aux-dev) only.

**Metrics.** Section boundaries: HR.5F and HR3F (F of the one-to-one hit rate within 0.5 s and 3 s, the start and end of the song not counted; MIREX). Labels: the pairwise F of 0.5 s frames (Levy and Bello 2008). Phrases: the boundary HR.5F (HR3F is reported). The score of a cell on a track: group 1: (HR.5F + HR3F) / 2; groups 2 and 5: that and the pairwise F, averaged; groups 3 and 4: the phrase HR.5F. Only tracks where the truth is scored for every part of the score count.

**Five groups, at most three fields each, the others at their incumbent (so that the groups are independent).**

| group | fields (values; the incumbent is in each) | cells |
|---|---|---|
| G1 | `loud_weight` {0.5, 1, 2, 3, 4} x `compare_seconds` {5, 7.5, 10, 15, 20} x `section_threshold` {0.1, 0.15, 0.2, 0.3, 0.4} | 125 |
| G2 | `section_seconds` {4, 6, 8, 12, 16} x `same_section` {0.5, 0.6, 0.75, 0.85, 0.95} | 25 |
| G3 | `phrase_kernel` {4, 6, 8, 12, 16} x `phrase_radius` {3, 4, 6, 8, 12} x `phrase_threshold` {0.15, 0.2, 0.3, 0.4, 0.5} | 125 |
| G4 | `phrase_unit` {0.1, 0.15, 0.25, 0.5, 1.0} s (2, 3, 5, 10 and 20 coarse frames) | 5 |
| G5 | the section smoothing {1 (deleted), 2 (incumbent), 3} units | 3 |

**Rule** (`tools/wave-c/c2f_fit.py`). Out of fold by whole groups of tracks (5 folds, the FNV-1a of the group): on each fold the cell with the best mean on the other four is scored on it; its per-track gain over the incumbent is resampled over whole groups (cluster bootstrap, B = 2,000, seed 20261217), `p = (1 + #{gain_b <= 0}) / (B + 1)`, Holm step-down over the five groups at alpha = 0.025. A group **moves** (class `D (fit: constructed proxy, Slakh texture)`, and the section smoothing is deleted if its cell 1 wins) only if: the Holm rejection holds; the best cell is not the incumbent and is interior (no varied field at an end of its grid); the out-of-fold gain is positive on at least 4 of 5 folds; the best cell changes the score of at least 5 % of the tracks. A group that does not move is a **plateau** (class `D (plateau: constructed proxy, Slakh texture)`, value kept) if the incumbent is interior and the upper 97.5 % bound of the gain of the in-sample best cell over the incumbent is at most 0.01 (the margin of `aux_compare.py`); otherwise the rows stay `none`. A move must then pass the regression gates of the head (864-dev `eval compare` none and some, `aux_compare`, the 285-D byte-equal, `plan_eval` structure): a failing gate returns the row to `none` with the frozen JSON as the evidence, and the label is never washed.

**Not done, on purpose.** C2g (the 10 lead-stream rows): R4 refused non-commercial data and Lead's R5 refused the construction (it has the definition of the algorithm's own score), so they stay `none (no truth: lead stream)`. C2i (`LOCK_SMOOTH`, `IMPACT_*`): R8 and R9 keep them as they are.

### Results (1,197 Slakh2100 `aux-dev` mixes, 1,197 groups; scored: 960 for boundaries, 94 for labels, 1,197 for phrases)

Truth file `c2f_truth.py` (prereg sha256 `46abf51760f9adb3448338c73f031fced3f85bf36dc1d5bfdba2cb3b2c325108`), dump index sha256 `1ad76cb4646fc15bd379435bc0e9ffb5c5747e5f7e5fa56d8946dc97db3ff9ba`, `AUX_MANIFEST_SHA256` `d81f2c455c17ceef2f73ba1d7365d415f045e247bcc2fd3af0f167eeab19a42f`, `AUX_SPLIT_SHA256` `d26b5c9aaac41317cd9ff895ce6ee94bc914dffd4e20a7d15cea80dfe671a3a1`. Tool commit `fc28e3fa7` (the grids ran after it). The numbers are the committed `tests/data/wave_c2f_fits.json`, read by `tests/wave_c_c2f.rs`.

| group | incumbent score | best cell (in sample) | best score | out-of-fold gain [95 %] | p (Holm threshold) | folds > 0 | response | outcome |
|---|---|---|---|---|---|---|---|---|
| G1 | 0.1875 | compare_seconds 20.0, loud_weight 4.0, section_threshold 0.15 | 0.2127 | +0.0237 [+0.0175, +0.0298] | 0.0005 (0.0050) | 5/5 | 77.0 % | none |
| G2 | 0.4241 | same_section 0.95, section_seconds 12.0 | 0.4285 | -0.0072 [-0.0200, +0.0044] | 0.8661 (0.0250) | 0/5 | 98.9 % | none |
| G3 | 0.4778 | phrase_kernel 8, phrase_radius 4, phrase_threshold 0.15 | 0.4981 | +0.0203 [+0.0170, +0.0236] | 0.0005 (0.0063) | 5/5 | 99.9 % | none |
| G4 | 0.4778 | phrase_unit 0.15 | 0.4802 | +0.0024 [-0.0017, +0.0064] | 0.1319 (0.0125) | 4/5 | 99.7 % | plateau |
| G5 | 0.4241 | smooth 3 | 0.4319 | +0.0078 [+0.0009, +0.0153] | 0.0125 (0.0083) | 5/5 | 62.8 % | none |

**Reading.**

- **G1 (`loud_weight`, `compare_seconds`, `section_threshold`) did not move.** The out-of-fold gain is real and the Holm rejection holds, but the best cell is `loud_weight` 4 and `compare_seconds` 20 s, the ends of both grids, so the rule's interior condition fails. On the proxy a wider kernel and a higher loudness weight score better: that is the scale of the proxy (a stable run of at least 4 bars, 8 s or more at 120 bpm), not an estimate of an interior optimum, and a 20 s half-width kernel is 40 s of song. Section HR.5F at the incumbent is 0.123 and HR3F 0.252 (0.142 and 0.283 at the best cell): the analyzer finds few of the proxy's boundaries either way. The grid was not extended: a longer kernel would only track the proxy's own 4-bar constant.
- **G2 (`section_seconds`, `same_section`) did not move.** Only 94 mixes have a repeated section on the proxy's definition, and no cell gains out of fold (-0.0072 [-0.0200, +0.0044], p 0.87); the pairwise F of the labels is 0.52 at the incumbent.
- **G3 (`phrase_kernel`, `phrase_radius`, `phrase_threshold`) did not move.** The out-of-fold gain is +0.0203 (HR.5F of the phrase starts, 0.478 to 0.498), chosen on every fold (kernel 8, radius 4, threshold 0.15), but `phrase_threshold` 0.15 is the end of its grid. The proxy has a phrase boundary at about every second bar (61 of 110 bars), so a denser output scores higher, and the gain is a property of that density, not of the music.
- **G4 (`phrase_unit`) is a plateau, value kept (class `D (constructed proxy)`, `proxy:constructed`).** 0.1 s scores 0.451, 0.15 s 0.480, **0.25 s 0.478**, 0.5 s 0.368 and 1 s 0.221: the incumbent is interior and the best cell (0.15 s) gains +0.0024 [-0.0017, +0.0064] over it, the upper bound under the 0.01 margin. The row is kept at 0.25 s and moves from `none` to the proxy class. It says that 0.25 s is on the plateau of this proxy, and nothing about verse and chorus.
- **G5 (the section smoothing) was not deleted and not moved.** A window of 1 (no smoothing) scores 0.419, the incumbent window of 2 scores 0.424 and 3 scores 0.432 (94 mixes): deleting it is worse on the proxy, and 3 is the end of the grid and fails the Holm step (p = 0.0125, threshold 0.0083). Row `section smoothing` stays `none`. The hook `sections::sections_smoothed(.., Some(window))` is kept for the fit only (the analysis calls it with `None`, which is `smooth`).
- **`section_seconds` as a normalisation (D, SALAMI) was considered and not done.** The only statistic the annotations give is a quantile of the section length, and which quantile is a free number of its own (the 10th? the 25th?): it would be a new `none` under another name. `seconds_per_section` (the median) is the one normalisation the C1d protocol supports (`#wc-c1d`).

**Label.** The ledger's rule W-C4 fixes the label of a D row on a constructed proxy as `D (constructed proxy)` (with `proxy:constructed` and an `AUX_*_SHA256` in its evidence); the longer spellings of the pre-registration above (`D (fit: constructed proxy, Slakh texture)`, `D (plateau: ...)`) are the same class. The test `new_label_ok` of `tests/p5_ledger/mod.rs` did not take that label yet (no row had used it): it takes it now, as `wave_c_label_ok` already did.

**Gates of the move (`phrase_unit`).** Its value is unchanged, so every analysis output of the head is the base's: the 864-dev `eval compare` (none and some), `aux_compare`, `features-bytes-equal` and the plan structure of the CP6 gate run (`WC_STAGE=c2fh`) are the check.

The Phase 5b residual table above keeps its historical snapshot (16 rows of `no truth: sections`, `Total: 42 rows`); `phrase_unit` left `none` in Wave C, here.

`none` 57 to 56 (`PARAMS.md`: 224 rows, A 23 / B 15 / C 95 / D 25 / E 10 / none 56).

## wc-c3

The frozen final check (design section 5.5), run once on `3d58a0d6aab554982f5d0d55f927e9cfb059330a`: the 888-test (`eval compare` L1 to L3 and the cumulative lines against Wave A, the non-inferiority and ECE checks, the 285-D, `note_eval`, `plan_eval`) and the aux-holdout against the Wave C start `b35c79c93`. Nothing was tuned on it.

**C2b's S4 failed and is rolled back as one unit.** S4 had three parts: `downbeat_weights` as a conditional-logit fit (`[2.421, 1.35, -1.312, 0.719]`), the prior of `meters` as the log offset of the score, and the meter's confidence as the joint posterior P(top) of the chosen (meter, phase) with `meter_margin` deleted. The failures that point to it:

- 888-test, prior None, Wave C against Wave B (`verify_test.md` of the first run): `meter_ece` 0.2589 to 0.3132 (+0.0543 [+0.0271, +0.0882]); `meter_acc` on 333 ballroom tracks -0.0007 [-0.0131, +0.0100]; the cell rules of `eval compare` L1, L2, L1A and L2A (11 each: `down_f` of Tango, Waltz, blues, country, disco, metal and reggae, the ECE of Waltz, and the beat F, `cmlt` and `info_gain` of country).
- aux-holdout against `b35c79c93`: `groove/meter_ok` -0.0110 [-0.0256, -0.0040] (the whole interval is negative), and six more `meter_*` and `guitarset/acc1` lower bounds beyond -0.01. Every drum and note score is +0.0000 [+0.0000, +0.0000].

What is rolled back: `downbeat_weights` is `[1.0, 0.7, -0.7, 0.3]` again, `meter_margin` is `0.6` again and the meter's confidence is the clamped score margin (`back.rs`, `meter.rs`), the score is `sum * prior` again. Both rows are `none (underpowered)` as in the Phase 5c sweep (`#g10`, `#g11`); the values given in the brief of the rollback (`[0.55, 0.15, 0.2, 0.1]` and 0.15) are not the Wave C start's values, which are the ones in the code. The fit stays in `tests/data/wave_c2_fits.json` as a record. Not rolled back: `strength_full` and `strength_slope` (the beat strength; the 888-test moved no beat, tempo or meter field through them), `beat_features` and `beat_strength` (the NaN guard), and every other Wave C change.

The `none` count of `PARAMS.md` is 58 again (it was 56), and `NONE_CEILING_CA` is 58: 71 less the 13 rows that left `none` in the analyzer. The rest of the final check is in `chart-analyzer/WAVE-C-REPORT.md`.

