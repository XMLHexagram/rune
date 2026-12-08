# Parameter ledger of `chart-analyzer`

Every number the analysis depends on, with where it comes from. Stage 0a of the visualizer analysis
work (plan-v4, TASK-4.39). The code is unchanged in behaviour: `Params::default()` is today's values,
bit for bit, and the tunable ones can be injected (`analyze_with`, `back_with`, `front_with`).

`tests/ledger.rs` checks that every `const` in `back.rs`, `tempo.rs`, `sections.rs`, `streams.rs`,
`front.rs`, `ndimage.rs` and `decode.rs` and every field of `Params` has exactly one row here, that no
row names something that is gone, that the `file:line` of a row is the line that declares it, that the
value cell is the code's (the right-hand side of a constant, `{:?}` of the default for a field), and
that the class is one of A, B, C, D, E or none. Rows of the inline table are not checked.

`Params::validate()` says whether a set of numbers can be analysed with (odd median, ordered ranges,
steps of at least one frame, fractions between 0 and 1). The `*_with` entry points call it.

## Classes

- **A**: a paper gives the value, converted to seconds or Hz here.
- **B**: the default of a mainstream library, checked in its source (library, version, file, line).
- **C**: a derivation from other rows or from a standard.
- **D**: swept on the dev split of public annotated data.
- **E**: editorial, a visual design choice (not used in this crate).
- **none**: no source. Most rows. Where the value was tuned by hand on the prototype corpus the note says
  "hand-tuned 2026-10, TASK-4.7": there was no public dataset and no protocol, so it is not class D.

A value that matches a paper or a library only in its number is `none`, with the match recorded as an
"anchor" in the source column and a note on the mismatch (a different hop, filterbank or method).
Stages 1 to 3 of the plan are meant to move rows out of `none`.

## Units

One fine frame is 220 samples at 22050 Hz = 9.977 ms (100.23 frames/s). One coarse frame is 1102
samples = 49.98 ms (20.01 frames/s). A time in seconds becomes frames by multiplying by 100.23 and
truncating (`as usize`), except in `sections.rs`, which rounds half to even (`round_half_even`). A fine-spectrum bin is 21.53 Hz wide (N = 1024), a coarse one 5.383 Hz (CN = 4096); a
frequency becomes a bin by rounding half to even, and a band `lo..hi` holds the bins from `hz_bin(lo)`
up to but not including `hz_bin(hi)`.

Sources checked: librosa 0.11.0 from GitHub (`librosa/beat.py`, `librosa/feature/rhythm.py`,
`librosa/onset.py`, `librosa/core/audio.py`, `librosa/decompose.py`), scipy 1.18.1
(`scipy/ndimage/_filters.py`), madmom (`madmom/audio/spectrogram.py`, branch main), and the paper
Fitzgerald, DAFx-10. The prototype is `tools/chart/analyze.py` (read only) and
the tuning history is TASK-4.7 (read only); both are in the outer repository.

## Constants that stay `const` (structural)

| name | file:line | value | unit and conversion | class | source | note |
|---|---|---|---|---|---|---|
| `SR` | `front.rs:32` | `22050` | 22050 Hz; Nyquist 11025 Hz | B | librosa 0.11.0 `core/audio.py:61`, `load(sr=22050)` default (checked in the GitHub source) | The rate every file is resampled to. Only the value is a library default. |
| `N` | `front.rs:34` | `1024` | 1024 samples; 46.4 ms window; 21.53 Hz per bin | none | none | Fine-frame FFT size, chosen for the prototype (`analyze.py:26`). Not matched to a source. Structural: array lengths depend on it. |
| `HOP` | `front.rs:35` | `220` | 220 samples; 9.977 ms; 100.23 frames/s | none | none | "10 ms frames" of the prototype (TASK-4.7, 2026-10-23). Not matched to a source. Structural. |
| `FPS` | `front.rs:37` | `SR as f64 / HOP as f64` | SR / HOP; 100.23 frames/s | C | derivation: `SR / HOP` | One fine frame is 9.977 ms. Every time in seconds below is multiplied by this and truncated to whole frames. |
| `MEASURE_BAND` | `drum.rs:21` | `1` | band index: 0 low, 1 mid, 2 high | D | dev split, `/Volumes/SSD2T2/tmp/stage1-diag/SIM.md` §D: of the three bands the mid band's percussive share separated drum from no-drum tracks best | The band whose percussive share the song's drum measure reads (`drum::song_measure`). Not swept further; the low band does not separate (windowed AUC 0.42 to 0.49 per event). |
| `CN` | `front.rs:39` | `4096` | 4096 samples; 185.8 ms window; 5.383 Hz per bin | none | none | Coarse-frame FFT size (chroma, timbre, curves), prototype choice (`analyze.py:28`). Structural. |
| `CHOP` | `front.rs:40` | `1102` | 1102 samples; 49.98 ms; 20.01 frames/s | none | none | Coarse hop, about 50 ms, prototype choice. Structural: it is the `hop` written in `curves`. |
| `CFPS` | `front.rs:42` | `SR as f64 / CHOP as f64` | SR / CHOP; 20.009 frames/s | C | derivation: `SR / CHOP` | One coarse frame is 49.98 ms. |
| `EPS` | `front.rs:44` | `1e-9` | 1e-9 | none | none | Numerical guard against division by zero. Structural. |
| `EPS32` | `front.rs:46` | `1e-9` | 1e-9 (`f32`) | none | none | `EPS` where the Python adds it to a `float32` array. Structural. |
| `BLOCK` | `front.rs:54` | `256` | 256 frames; 2.55 s of fine frames | none | none | How many frames the streaming front end works through at a time. Changes memory use only: `blocks_give_the_whole_array_front_end_exactly` shows the result is the same for any block. |
| `PUSH` | `front.rs:56` | `8192` | 8192 samples; 0.371 s | none | none | Samples the STFT takes at a time. Changes memory use only. |
| `TIMBRE_BANDS` | `front.rs:50` | `24` | 24 bands | none | none | Log-spaced bands of the timbre. An array length, so structural. Not matched to a library default. |
| `TIMBRE_COEFFS` | `front.rs:51` | `12` | 12 coefficients | none | none | DCT coefficients the timbre keeps. An array length, so structural. Not matched to a library default. |
| `GAUSSIAN_TRUNCATE` | `ndimage.rs:99` | `4.0` | 4.0 sigmas; the kernel of a Gaussian filter reaches 4 sigma | B | scipy 1.18.1 `scipy/ndimage/_filters.py:689`, `gaussian_filter1d(..., truncate=4.0)` (checked in the GitHub source, tag v1.18.1) | The port of `gaussian_filter1d` keeps scipy's default so that its output matches the prototype's. |
| `MAX_CONSECUTIVE_DECODE_ERRORS` | `decode.rs:41` | `16` | 16 packets | none | none | How many packets in a row may fail to decode before the file is given up on. Robustness limit, not an analysis number. |
| `SINC_LEN` | `decode.rs:43` | `256` | 256 taps | none | none | The resampler's filter length (rubato `SincFixedIn`). Chosen for quality; not matched to a source. Moves every analysed sample slightly, so it is not free to sweep. |
| `OVERSAMPLING` | `decode.rs:44` | `256` | 256 filters | none | none | The number of oversampled filters of the resampler. As `SINC_LEN`. |
| `CHUNK` | `decode.rs:46` | `4096` | 4096 frames | none | none | Frames the resampler takes at a time. Changes buffering only. |
| `MIN_SAMPLE_RATE` | `decode.rs:49` | `1000` | 1000 Hz | none | none | The lowest sample rate taken, so that a few frames are not resampled up to a huge number of samples. A guard. |
| `MAX_SAMPLE_MAGNITUDE` | `decode.rs:52` | `1.0e12` | 1e12 | none | none | A decoded sample above this makes the file rejected. A guard against non-finite or absurd samples. |
| `HELD` | `decode.rs:260` | `2 * CHUNK` | 2 x CHUNK; 8192 samples held back | none | none | Output held back until more has come, so that the end of the resampled signal can be trimmed. Buffering only. |
| `FEATURES` | `sections.rs:23` | `25` | 25 | C | derivation: 12 chroma + 12 timbre + 1 loudness | Length of a section feature. Structural. |
| `LABELS` | `sections.rs:27` | `26` | 26 | C | derivation: the letters A to Z | Section labels cycle through the alphabet. |
| `LEAD_NAMES` | `streams.rs:35` | `["low", "mid", "high", "harmonic"]` | 4 names | C | derivation: the four streams of `Front` | The streams the lead chooses between, in the order of `Front`'s four. |
| `MIN_SECONDS` | `back.rs:23` | `6.0` | 6.0 s; 6 s = 601 frames | none | none | Not used anywhere in the code. Its comment says a prefix shorter than this is too short for the tempo windows, which are 8 s (`tempo_win`): the two disagree. Kept as it is. |
| `CANDIDATES` | `onset_diag.rs:30` | `["today", "superflux", "complex", "hfc", "flux"]` | 5 names | C | derivation: plan-v4 §4 1a and §7.4, the committee's members in a fixed order | **Diagnostics only** (stage 2.0-O): nothing in the analysis reads the candidate curves. `today` is `onset_strength`; the others are made by `onset_diag`. |
| `FILTER_BANDS_PER_OCTAVE` | `onset_diag.rs:33` | `24` | 24 bands per octave; a band step of 2^(1/24) = 2.93 % (a quarter tone) | A | Böck and Widmer 2013 (DAFx-13), as the authors' reference code `SuperFlux.py` (github.com/CPJKU/SuperFlux, master, read from GitHub), `Filter(..., bands=24, ...)` at `:67`; madmom's `superflux` docstring (`onsets.py:219-223`) says the same | **Diagnostics only.** The ratio is independent of the sample rate, so no conversion. |
| `FILTER_FMIN` | `onset_diag.rs:36` | `30.0` | 30 Hz | A | Böck and Widmer 2013 (DAFx-13), as the authors' reference code `SuperFlux.py` (github.com/CPJKU/SuperFlux, master, read from GitHub), `fmin=30` at `:67` (madmom `FMIN = 30.`, `audio/filters.py:685`) | **Diagnostics only.** |
| `FILTER_FMAX` | `onset_diag.rs:37` | `17000.0` | 17 kHz, cut to the Nyquist frequency 11025 Hz at 22050 Hz | A | Böck and Widmer 2013 (DAFx-13), as the authors' reference code `SuperFlux.py` (github.com/CPJKU/SuperFlux, master, read from GitHub), `fmax=17000` at `:67`, reduced to `fs / 2` at `:82` (madmom `FMAX = 17000.`, `filters.py:686`) | **Diagnostics only.** At 22050 Hz and 512 bins this gives 125 bands (`ref/check_onsets.py` loads the reference `Filter`: shape (512, 125)). |
| `FILTER_REFERENCE_HZ` | `onset_diag.rs:39` | `440.0` | 440 Hz | B | the reference code's `frequencies(bands, fmin, fmax, a=440)` at `SuperFlux.py:109`; madmom `A4 = 440.` (`filters.py:17`) | **Diagnostics only.** The tuning pitch the log-spaced centres are aligned to. |
| `LOG_MUL` | `onset_diag.rs:41` | `1.0` | factor 1 on the raw FFT magnitude | A | Böck and Widmer 2013 (DAFx-13), as the authors' reference code `SuperFlux.py` (github.com/CPJKU/SuperFlux, master, read from GitHub), `mul=1` at `:231`; madmom `MUL = 1.` (`audio/spectrogram.py:475`) | **Diagnostics only.** The magnitudes are the unscaled FFT of the 1024-sample Hann window (the paper's is 2048 samples at 44.1 kHz): a steady tone reads half as large as in the paper, a noise a factor sqrt(2) less. Recorded, not corrected. |
| `LOG_ADD` | `onset_diag.rs:42` | `1.0` | the 1 of `log10(X + 1)` | A | Böck and Widmer 2013 (DAFx-13), as the authors' reference code `SuperFlux.py` (github.com/CPJKU/SuperFlux, master, read from GitHub), `add=1` at `:231`; madmom `ADD = 1.` (`spectrogram.py:476`) | **Diagnostics only.** |
| `DIFF_RATIO` | `onset_diag.rs:44` | `0.5` | the window's half height; the lag it gives here is 1 frame = 9.98 ms (the paper's 2048 samples at 200 fps give 2) | A | Böck and Widmer 2013 (DAFx-13), as the authors' reference code `SuperFlux.py` (github.com/CPJKU/SuperFlux, master, read from GitHub), `ratio=0.5` at `:370`; madmom `DIFF_RATIO = 0.5` (`spectrogram.py:827`) | **Diagnostics only.** The lag is derived from the window and the hop (`diff_frames`: hops from the window's centre to its first sample above half height, rounded half to even, at least 1), as the reference does, so that a different hop gives its own lag. Test: `the_lag_follows_the_window_and_the_hop`. |
| `MAX_BANDS` | `onset_diag.rs:46` | `3` | 3 bands (the band and its two neighbours) | A | Böck and Widmer 2013 (DAFx-13), as the authors' reference code `SuperFlux.py` (github.com/CPJKU/SuperFlux, master, read from GitHub), `max_bins=3` at `:370` | **Diagnostics only.** The maximum filter over the earlier frame, here on a log filterbank, so the paper's 3 bins are 3 bands (`Params::flux_max_size` is the linear-bin variant of the same idea). |

## `Params` fields (tunable)

One row per field of `Params` in `params.rs`; "Was" names the constant (or literal) the field replaced. `Params::default()` has the values in the value column, which the ledger test checks against `{:?}` of the defaults.

| name | file:line | value | unit and conversion | class | source | note |
|---|---|---|---|---|---|---|
| `Params::median_size` | `params.rs:29` | `17` | 17; 17 frames = 169.6 ms over time; 17 bins = 366 Hz over frequency | none | none. Anchor: Fitzgerald, "Harmonic/percussive separation using median filtering", DAFx-10, examples section (read 2026-12-08, http://dafx10.iem.at/papers/DerryFitzGerald_DAFx10_P15.pdf) | Was `MEDIAN_SIZE`. HPSS median kernel for both axes. The paper used an FFT of 4096 at 44.1 kHz with a hop of 1024 and a median length of 17 for both filters, and says the separation did not vary much for lengths from 15 to 30. There 17 frames are 394.8 ms (17 x 1024 / 44100) and 17 bins are 183.0 Hz (17 x 44100 / 4096). Here they are 169.6 ms and 366 Hz, so the same number covers another span: not class A. The old comment at `front.rs:47-49` said 80 ms; the true value is 169.6 ms (17 x 9.977 ms), and the prototype's comment at `analyze.py:292` says 80 ms too. Must be odd (`validate`). |
| `Params::compression` | `params.rs:31` | `1000.0` | 1000 | none | none | Was `COMPRESSION`. `log1p(1000 * magnitude)` of the spectra, magnitude divided by N/4 (`analyze.py:300`). No tuning record, not matched to a source. |
| `Params::chroma_range` | `params.rs:33` | `(80.0, 5000.0)` | 80 to 5000 Hz; bins 15 to 928 of 4096 (5.383 Hz each) | none | none | Was `CHROMA_RANGE`. Bins in this range vote for a pitch class (`analyze.py:246`). No tuning record. |
| `Params::chroma_compression` | `params.rs:35` | `100.0` | 100 | none | none | Was `CHROMA_COMPRESSION`. `log1p(100 * power)` before a bin votes (`analyze.py:250`). No tuning record. |
| `Params::timbre_range` | `params.rs:37` | `(60.0, 10000.0)` | 60 to 10000 Hz; 24 log-spaced bands, 25 edges | none | none | Was `TIMBRE_RANGE`. `geomspace(60, 10000, 25)` (`analyze.py:253`). No tuning record. |
| `Params::timbre_floor` | `params.rs:39` | `1e-8` | 1e-8 | none | none | Was `TIMBRE_FLOOR`. Keeps the log of an empty band finite. A guard. |
| `Params::loud_floor` | `params.rs:41` | `1e-10` | 1e-10; -100 dB floor of the loudness | none | none | Was `LOUD_FLOOR`. Keeps the log of a silent frame finite. A guard. |
| `Params::raw_low` | `params.rs:43` | `FluxBand { lo: 30.0, hi: 160.0, lag: 2 }` | 30 to 160 Hz, lag 2; bins 1..7 (end excluded) = 21.5 Hz to the edge at 150.7 Hz; lag 19.95 ms | none | none | Onset curve of the percussive part, low band (kick). SuperFlux (Böck and Widmer 2013) is the model, but the plan says its lag and max filter are given for 200 fps on a 24-band-per-octave log filterbank; here they run on linear bins at 100 fps. A simplified variant. Band edges and lag: no tuning record (`analyze.py:306`). Possible class-B anchor for the lag in stage 1 (not applied): madmom computes it from the window, `_diff_frames` in `madmom/audio/spectrogram.py:834-868` with `DIFF_RATIO = 0.5` (`:828`), as the number of hops between the window centre and the first sample above half the maximum, at least 1 (checked in the GitHub source, branch main, PyPI 0.16.1). For this Hann window (N 1024, hop 220) that is 256 / 220 = 1.16, so 1 frame; for the paper's 2048 at 200 fps (hop 220.5) it is 512 / 220.5 = 2.3, so 2. `Params` keeps 2. The madmom docstring (`:904-905`) pairs `diff_max_bins` with a 24-band log filterbank. |
| `Params::raw_mid` | `params.rs:44` | `FluxBand { lo: 160.0, hi: 4000.0, lag: 2 }` | 160 to 4000 Hz, lag 2; bins 7..186 (end excluded) = 150.7 Hz to the edge at 4005.2 Hz; lag 19.95 ms | none | none | Mid band (snare). Same remark as `raw_low`. |
| `Params::raw_high` | `params.rs:45` | `FluxBand { lo: 5000.0, hi: 11000.0, lag: 2 }` | 5000 to 11000 Hz, lag 2; bins 232..511 (end excluded) = 4995.7 Hz to the edge at 11003.5 Hz; lag 19.95 ms | none | none | High band (hats). Same remark as `raw_low`. |
| `Params::raw_harmonic` | `params.rs:47` | `FluxBand { lo: 250.0, hi: 5000.0, lag: 4 }` | 250 to 5000 Hz, lag 4; bins 12..232 (end excluded) = 258.4 Hz to the edge at 4995.7 Hz; lag 39.9 ms | none | none | Note onsets of the harmonic part, from 250 Hz so that melody counts more than bass (`analyze.py:308`). Same remark as `raw_low`. |
| `Params::band_low` | `params.rs:49` | `FluxBand { lo: 30.0, hi: 160.0, lag: 2 }` | 30 to 160 Hz, lag 2; as `raw_low` (bins 1..7) | none | none | Whole-spectrum band for the beat's onset strength (`analyze.py:310`). Same remark as `raw_low`. |
| `Params::band_mid` | `params.rs:50` | `FluxBand { lo: 160.0, hi: 4000.0, lag: 2 }` | 160 to 4000 Hz, lag 2; as `raw_mid` (bins 7..186) | none | none | As `band_low`. |
| `Params::band_high` | `params.rs:51` | `FluxBand { lo: 5000.0, hi: 11000.0, lag: 2 }` | 5000 to 11000 Hz, lag 2; as `raw_high` (bins 232..511) | none | none | As `band_low`. |
| `Params::flux_max_size` | `params.rs:53` | `3` | 3 bins; 64.6 Hz | none | none | Width of the maximum filter over the earlier frame. SuperFlux uses 3 bins of a log filterbank; here they are linear bins, so the Hz width differs. librosa's `onset_strength` default is `max_size=1` (`onset.py:222`), which is plain flux. |
| `Params::energy_low_end` | `params.rs:56` | `160.0` | 160 Hz; bin 7 = 150.7 Hz | none | none | End of the percussive energy's low part (`analyze.py:315`). The same number as the `raw_low` edge, but not tied to it. |
| `Params::energy_mid_end` | `params.rs:57` | `4000.0` | 4000 Hz; bin 186 = 4005.2 Hz | none | none | End of the mid part (`analyze.py:316`). |
| `Params::energy_high_start` | `params.rs:58` | `5000.0` | 5000 Hz; bin 232 = 4995.7 Hz | none | none | Start of the high part (`analyze.py:317`). |
| `Params::odf_sigma` | `params.rs:62` | `1.0` | 1.0 frame; 9.98 ms (Gaussian sigma) | none | none | Was `ODF_SIGMA`. Smooths each raw onset curve (`analyze.py:337`). No tuning record. |
| `Params::scale_percentile` | `params.rs:64` | `98.0` | 98 | none | none | Was `SCALE_PERCENTILE`. A song's strong onsets read about 1 (`analyze.py:78`). No tuning record. |
| `Params::odf_ceiling` | `params.rs:66` | `1.5` | 1.5 | none | none | Was `ODF_CEILING`. No onset reads more than this (`analyze.py:337`). No tuning record. |
| `Params::local_seconds` | `params.rs:68` | `3.0` | 3.0 s; 300 frames = 2.99 s | none | none | Was `LOCAL_SECONDS`. A band's level is measured against this window for the beat's onset strength. TASK-4.7 (2026-10-24) found that this per-band normalisation flattens onset density; it is why `feel` uses the raw flux. |
| `Params::local_floor` | `params.rs:70` | `0.1` | 0.1 | none | none | Was `LOCAL_FLOOR`. Floor of the local level, as a fraction of the song's mean (`analyze.py:345`). No tuning record. |
| `Params::clarity_from` | `params.rs:72` | `0.1` | 0.1 | none | none | Was `CLARITY_FROM`. hand-tuned 2026-10, TASK-4.7. The comment says "calibrated on the built and rubato test songs, see evaluate.py": the 24 built songs of the prototype, no public data (`analyze.py:355`). |
| `Params::clarity_range` | `params.rs:73` | `0.25` | 0.25 | none | none | Was `CLARITY_RANGE`. hand-tuned 2026-10, TASK-4.7. As `clarity_from`. |
| `Params::min_pulse` | `params.rs:75` | `0.3` | 0.3 | none | none | Was `MIN_PULSE`. hand-tuned 2026-10, TASK-4.7. Below it the song has no beats (TASK-4.7, 2026-10-23; `analyze.py:361`). Beethoven 7 (clarity 0.22) was judged beatless by it. |
| `Params::pulse_percentile` | `params.rs:77` | `75.0` | 75 | none | none | Was `PULSE_PERCENTILE`. hand-tuned 2026-10, TASK-4.7 (`analyze.py:357`). |
| `Params::skipped_beat` | `params.rs:79` | `1.5` | 1.5 periods | none | none | Was `SKIPPED_BEAT`. hand-tuned 2026-10, TASK-4.7. Added 2026-10-24 so that kick and snare on every other beat do not halve the tempo (TASK-4.7; `analyze.py:370`). |
| `Params::half_beat_span` | `params.rs:81` | `16` | 16 beats | none | none | Was `HALF_BEAT_SPAN`. hand-tuned 2026-10, TASK-4.7 (`analyze.py:376`). |
| `Params::half_beat_min` | `params.rs:83` | `8` | 8 beats | none | none | Was `HALF_BEAT_MIN`. hand-tuned 2026-10, TASK-4.7 (`analyze.py:375`). |
| `Params::bpm_span` | `params.rs:85` | `16` | 16 beats | none | none | Was `BPM_SPAN`. Beats sit on 10 ms frames, so the tempo is read over 16 beats to be finer than one frame (`analyze.py:381`). |
| `Params::near_frames` | `params.rs:87` | `3` | 3 frames; +-29.9 ms | none | none | Was `NEAR`. Kick and snare strength are read this close to a beat (`analyze.py:235`). No tuning record. |
| `Params::meter_min_beats` | `params.rs:89` | `16` | 16 beats | none | none | Was `METER_MIN_BEATS`. (`analyze.py:394`.) No tuning record. |
| `Params::meters` | `params.rs:91` | `[(4, 1.0), (3, 0.8)]` | (4, 1.0), (3, 0.8) | none | none | Was `METERS`. hand-tuned 2026-10, TASK-4.7. A bar of three is given a prior of 0.8 (`analyze.py:409`). |
| `Params::downbeat_weights` | `params.rs:93` | `[1.0, 0.7, -0.7, 0.3]` | 1.0, 0.7, -0.7, 0.3 | none | none | Was `DOWNBEAT_WEIGHTS`. hand-tuned 2026-10, TASK-4.7. Harmony change, kick, snare (negative: the backbeat), loudness rise (`analyze.py:407`). |
| `Params::meter_margin` | `params.rs:95` | `0.6` | 0.6 | none | none | Was `METER_MARGIN`. hand-tuned 2026-10, TASK-4.7 (`analyze.py:417`). |
| `Params::strength_full` | `params.rs:97` | `3.0` | 3.0 | none | none | Was `STRENGTH_FULL`. A beat's strength reads 1 at this onset strength (`analyze.py:422`). No tuning record. |
| `Params::percussive_sigma` | `params.rs:99` | `0.1` | 0.1 s; 10.02 frames | none | none | Was `PERCUSSIVE_SIGMA`. Smooths the percussive and harmonic energy for the share curve (`analyze.py:494`). No tuning record. |
| `Params::bright_low_percentile` | `params.rs:101` | `5.0` | 5 | none | none | Was `BRIGHT_LOW_PERCENTILE`. (`analyze.py:491`.) No tuning record. |
| `Params::bright_high_percentile` | `params.rs:102` | `95.0` | 95 | none | none | Was `BRIGHT_HIGH_PERCENTILE`. (`analyze.py:491`.) No tuning record. |
| `Params::bright_sound` | `params.rs:104` | `0.1` | 0.1 | none | none | Was `SOUND` in `back.rs`. A moment has sound above this loudness (0 to 1) (`analyze.py:491`). No tuning record. `lead_sound` is the same number in `streams.rs`, kept separate. |
| `Params::loud_top_percentile` | `params.rs:107` | `99.0` | 99 | none | none | Was `LOUD_TOP_PERCENTILE`. (`analyze.py:389`.) No tuning record. |
| `Params::loud_floor_percentile` | `params.rs:108` | `5.0` | 5 | none | none | Was `LOUD_FLOOR_PERCENTILE`. (`analyze.py:390`.) No tuning record. |
| `Params::loud_range_db` | `params.rs:109` | `40.0` | 40 dB | none | none | Was `LOUD_RANGE_DB`. The loudness curve spans at most this many dB (`analyze.py:390`). No tuning record. |
| `Params::drum_a` | `params.rs:113` | `0.0405` | 0.0405 (a share, 0 to 1) | D | **Provisional.** Dev split only (864 tracks: 539 drum-tagged, 94 tagged without drums, the rest unknown); candidate B of the stage-1 sweep: the cell-balanced no-drum p50 of measure (iii) (each cell weighs the same). Evidence: `/Volumes/SSD2T2/tmp/stage1-a/REPORT-stage1-a.md`, `/Volumes/SSD2T2/tmp/stage1-diag/BALANCED.md` (pointers only). | The song's drum weight is 0 at or below this measure. The measure is the median, over the low stream's events, of the windowed mid-band percussive share (`drum.rs`); AUC drum vs no drum 0.975 cell-balanced and 0.967 per track, on dev. **Status: provisional.** Nothing reads the weight yet (stage 1 only records it), so the test split has not judged these values. **Why B:** it was chosen on the fewest gate failures in sweep chains whose steps did not ship. By the rev-2 protocol (the lowest drum = no phantom rate under the 1 % cap on drum tracks with w < 1), B is the worst of the passing candidates: candidate A (measure (i), a step at 0.0544) has ASAP phantom 2.44 ev/s against B's 4.08. **Operating point** (share of no-drum tracks with w = 1, i.e. still read as having drums; recomputed from `/Volumes/SSD2T2/tmp/stage1-gate/eval/tracks.jsonl`): dev / test: ASAP piano 9/19 and 10/20; SMD 13/25 and 14/25; GTZAN classical 27/48 and 17/51; rubato 0/2 and 0/2; all no-drum 49/94 and 41/98. 4 of 539 dev drum tracks have w < 1. **Stage 2:** re-pick by the rev-2 protocol once a step reads w. The measure is not the plan-v4 §7.3 definition (a per-event share against a reference): it is song-level and is computed on the low stream's events before the drum weight is applied. |
| `Params::drum_b` | `params.rs:114` | `0.0482` | 0.0482 (a share, 0 to 1) | D | **Provisional.** Candidate B, dev split only: the cell-balanced drum p1 of measure (iii) (same data and rule as `drum_a`; evidence pointers as there). | The song's drum weight is 1 at or above this measure, and ramps linearly from `drum_a`; where `drum_a == drum_b` it is a step at `drum_b`. Provisional for the reasons in the `drum_a` row (nothing reads w yet; B is not the rev-2 protocol's pick; re-pick in stage 2). With drum p1, about 1 % of dev drum tracks are exceptions by construction (4 of 539 at w < 1). |
| `Params::drum_stream` | `params.rs:117` | `0` | 0 = the low stream's events, 1 = the mid stream's | D | **Provisional.** Dev split only: measure (iii), the low stream, against (i), the mid stream (candidate A uses (i)); evidence pointers as in `drum_a`. | Whose events the song's measure reads. Stage 1 only records the weight in the chart; no analysis step reads it yet, so the choice stays open until stage 2 re-picks (a, b, stream) by the rev-2 protocol. |
| `Params::multiples` | `params.rs:121` | `[(0.5, 0.5), (1.0, 1.0), (2.0, 1.0), (3.0, 1.0), (4.0, 1.0)]` | (0.5, 0.5), (1, 1), (2, 1), (3, 1), (4, 1); lag multiples and weights | none | none | Was `MULTIPLES`. The tempo scoring of the real-time tracker (`rhythm.rs`) "with its multiples" (TASK-4.7). Not matched to a library; librosa's tempo averages a windowed autocorrelation instead. |
| `Params::min_bpm` | `params.rs:122` | `50.0` | 50 bpm; lag 120 frames = 1.197 s (50.1 bpm) | none | none | Was `MIN_BPM`. No tuning record. librosa `tempo` has a `max_tempo=320` (`feature/rhythm.py:291`) and no minimum. |
| `Params::max_bpm` | `params.rs:123` | `220.0` | 220 bpm; lag 27 frames = 269 ms (222.7 bpm) | none | none | Was `MAX_BPM`. No tuning record. |
| `Params::prior_bpm` | `params.rs:126` | `140.0` | 140 bpm; log2 distance, sigma 1 octave | none | none | Was `PRIOR_BPM`. Centre of the tempo prior. Moved from 120 to 140 on 2026-10-24 on the owner's decision to read fast rather than slow (TASK-4.7); 150 was tried and gave 222 for a 110 bpm song. The shape of the prior (log-normal in log2 bpm, sigma 1 octave) is librosa's, see the inline row below, but its centre is not (librosa `start_bpm=120`, `feature/rhythm.py:288`). |
| `Params::tempo_win` | `params.rs:128` | `8.0` | 8.0 s; 801 frames = 7.99 s | none | none. Anchor: librosa 0.11.0 `feature/rhythm.py:290`, `tempo(ac_size=8.0)`, used at `:413` (checked in the GitHub source) | Was `TEMPO_WIN`. The number is the same as librosa's, but the method is not: librosa takes a Hann-windowed autocorrelation tempogram and averages it, here each window is scored and the path is found by Viterbi. So it is not class B. No tuning record. |
| `Params::tempo_step` | `params.rs:129` | `1.0` | 1.0 s; 100 frames = 0.998 s | none | none | Was `TEMPO_STEP`. Windows are a second apart. No tuning record. |
| `Params::feel_win` | `params.rs:131` | `8.0` | 8.0 s; 801 frames = 7.99 s; resolution 0.125 Hz | none | none | Was `FEEL_WIN`. hand-tuned 2026-10, TASK-4.7 (the E metric of 2026-10-24: 8 s window, modulation spectrum 0.5 to 12 Hz). |
| `Params::feel_step` | `params.rs:132` | `2.0` | 2.0 s; 200 frames | none | none | Was `FEEL_STEP`. hand-tuned 2026-10, TASK-4.7. |
| `Params::feel_band` | `params.rs:134` | `(0.5, 12.0)` | 0.5 to 12 Hz | none | none | Was `FEEL_BAND`. hand-tuned 2026-10, TASK-4.7. Picked among variants A to G on 21 real songs by how well the order agreed with the owner's (TASK-4.7); the songs are not public. |
| `Params::feel_fast` | `params.rs:137` | `5.8` | 5.8 Hz | none | none | Was `FEEL_FAST`. hand-tuned 2026-10, TASK-4.7. 5.6 and 115 bpm were tried and turned the 8-bit 100 and 110 bpm test songs into 200 and 220. |
| `Params::fast_below` | `params.rs:138` | `108.0` | 108 bpm | none | none | Was `FAST_BELOW`. hand-tuned 2026-10, TASK-4.7. See `feel_fast`. |
| `Params::double_tolerance` | `params.rs:140` | `0.1` | 0.1 | none | none | Was `DOUBLE_TOLERANCE`. No tuning record (`analyze.py:180`). |
| `Params::tempo_change` | `params.rs:143` | `30.0` | 30 per octave squared; per 1 s step between windows | none | none | Was `TEMPO_CHANGE`. hand-tuned 2026-10, TASK-4.7 (2026-10-24: tempo follows the song by Viterbi; a 134 to 100 bpm change is 0.42 octave). |
| `Params::anchor_width` | `params.rs:145` | `0.75` | 0.75 octave | none | none | Was `ANCHOR_WIDTH`. hand-tuned 2026-10, TASK-4.7. 0.5 could not follow the 134 to 100 bpm change; without the anchor King Gnu went from 186 to 93 and Queen from 163 to 81 (TASK-4.7). |
| `Params::evidence_floor` | `params.rs:147` | `0.001` | 1e-3 | none | none | Was `EVIDENCE_FLOOR`. The log of any weaker evidence is the same (`analyze.py:188`). No tuning record. |
| `Params::beat_tightness` | `params.rs:149` | `100.0` | 100; per squared log ratio of interval to period | none | none. Anchor: librosa 0.11.0 `beat.py:43` (`beat_track(tightness=100)`) and `beat.py:589` (`cumscore[loc] - tightness * (log(i - loc) - log(frames_per_beat))**2`), checked in the GitHub source | Was `BEAT_TIGHTNESS`. The penalty has the same form as `dp_beats`'s (Ellis 2007's, as librosa ports it), and the number is librosa's, but the setup differs, so it is not class B. librosa divides the onset envelope by its standard deviation and smooths it with a local Gaussian window (`__beat_local_score` in `beat.py`). Here `period_steered` adds a second unit-std signal (kick + snare over their std) to the onset strength, which is itself unit-std. The sum has a std of sqrt(2 + 2 rho), between 1.41 (rho 0) and 2 (rho 1) for correlation rho >= 0, so the effective tightness against a unit-std envelope is 100 / std: between 71 and 50. Derived, not measured per song (plan-v4 stage 2b: record the effective tightness). |
| `Params::loud_weight` | `params.rs:153` | `2.0` | 2.0 | none | none | Was `LOUD_WEIGHT`. The loudness's weight against chroma and timbre in the section feature (`analyze.py:426`). No tuning record. |
| `Params::compare_seconds` | `params.rs:156` | `10.0` | 10 s; 20 units (0.5 s each without a beat) either side | none | none | Was `COMPARE_SECONDS`. hand-tuned 2026-10, TASK-4.7. The novelty kernel is the Gaussian-tapered checkerboard of Foote's novelty measure (named in the code; the paper was not re-checked here), but its width is the prototype's own (TASK-4.7: 10 s either side). |
| `Params::min_kernel` | `params.rs:157` | `4` | 4 units | none | none | Was `MIN_KERNEL`. (`analyze.py:438`.) No tuning record. |
| `Params::section_seconds` | `params.rs:159` | `8.0` | 8 s | none | none | Was `SECTION_SECONDS`. hand-tuned 2026-10, TASK-4.7. Sections are at least 8 s long (TASK-4.7). |
| `Params::min_section_units` | `params.rs:160` | `2` | 2 units | none | none | Was `MIN_SECTION_UNITS`. (`analyze.py:438`.) No tuning record. |
| `Params::section_threshold` | `params.rs:162` | `0.2` | 0.2 | none | none | Was `SECTION_THRESHOLD`. hand-tuned 2026-10, TASK-4.7 (`analyze.py:443`). |
| `Params::seconds_per_section` | `params.rs:164` | `12.0` | 12 s | none | none | Was `SECONDS_PER_SECTION`. hand-tuned 2026-10, TASK-4.7. At most one boundary per 12 s of song (TASK-4.7). |
| `Params::snap_confidence` | `params.rs:166` | `0.3` | 0.3 | none | none | Was `SNAP_CONFIDENCE`. (`analyze.py:445`.) No tuning record. |
| `Params::half_second` | `params.rs:168` | `0.5` | 0.5 s; 10 coarse frames = 0.4998 s | none | none | Was `HALF_SECOND`. Section unit without a beat (`analyze.py:432`). No tuning record. |
| `Params::same_section` | `params.rs:170` | `0.75` | 0.75; cosine similarity | none | none | Was `SAME_SECTION`. A section is the same as an earlier one from this similarity (`analyze.py:457`). No tuning record. |
| `Params::phrase_unit` | `params.rs:173` | `0.25` | 0.25 s; 5 coarse frames = 0.2499 s | none | none | Was `PHRASE_UNIT`. hand-tuned 2026-10, TASK-4.7. Phrase starts use a 2 s scale novelty (TASK-4.7). |
| `Params::phrase_kernel` | `params.rs:174` | `8` | 8 units; 2 s either side | none | none | Was `PHRASE_KERNEL`. hand-tuned 2026-10, TASK-4.7 (`analyze.py:482`). |
| `Params::phrase_radius` | `params.rs:175` | `6` | 6 units; 1.5 s | none | none | Was `PHRASE_RADIUS`. hand-tuned 2026-10, TASK-4.7 (`analyze.py:484`). |
| `Params::phrase_threshold` | `params.rs:176` | `0.3` | 0.3 | none | none | Was `PHRASE_THRESHOLD`. hand-tuned 2026-10, TASK-4.7 (`analyze.py:484`). |
| `Params::phrase_min_loudness` | `params.rs:177` | `0.05` | 0.05 | none | none | Was `PHRASE_MIN_LOUDNESS`. (`analyze.py:484`.) No tuning record. The same number as `silence`. |
| `Params::pick_gaps` | `params.rs:181` | `[0.06, 0.06, 0.04, 0.1]` | 0.06, 0.06, 0.04, 0.1 s; 6, 6, 4, 10 frames = 60, 60, 40, 100 ms either side | none | none | Was `GAPS`. Peak picking window of the low, mid, high and harmonic streams (`analyze.py:338`). Its first two values are also the half-width of the measure window in `drum.rs` (`song_measure`: the share is taken over the frames this many seconds either side of an event of the low or mid stream; stage 1, class D with `drum_stream`). No tuning record. |
| `Params::pick_delta` | `params.rs:184` | `0.12` | 0.12 | none | none | Was `DELTA`. A peak is this far above the local mean (`analyze.py:83`). The structure is common peak picking; the values are the prototype's, with no tuning record. |
| `Params::pick_average` | `params.rs:185` | `0.25` | 0.25 s; mean over 50 frames = 0.499 s | none | none | Was `AVERAGE`. (`analyze.py:83`.) No tuning record. |
| `Params::pick_floor` | `params.rs:186` | `0.2` | 0.2 | none | none | Was `FLOOR`. Onsets weaker than 0.2 are left out (TASK-4.7: "弱于 0.2 的不要"). No tuning record beyond that. |
| `Params::min_lead` | `params.rs:188` | `1.5` | 1.5 s | none | none | Was `MIN_LEAD`. A lead span shorter than this is merged (`analyze.py:555`). No tuning record. |
| `Params::lead_step` | `params.rs:190` | `0.25` | 0.25 s; 25 frames = 0.249 s | none | none | Was `LEAD_STEP`. (`analyze.py:528`.) No tuning record. |
| `Params::busy_sigma` | `params.rs:192` | `0.7` | 0.7 s | none | none | Was `BUSY_SIGMA`. (`analyze.py:525`.) No tuning record. |
| `Params::busy_percentile` | `params.rs:194` | `95.0` | 95 | none | none | Was `BUSY_PERCENTILE`. (`analyze.py:526`.) No tuning record. |
| `Params::busy_ceiling` | `params.rs:195` | `1.5` | 1.5 | none | none | Was `BUSY_CEILING`. (`analyze.py:527`.) No tuning record. |
| `Params::share_sigma` | `params.rs:197` | `1.0` | 1.0 s | none | none | Was `SHARE_SIGMA`. (`analyze.py:516`.) No tuning record. |
| `Params::share_power` | `params.rs:198` | `0.3` | 0.3 | none | none | Was `SHARE_POWER`. Makes the share flatter so that a loud bass does not swallow the rest (`analyze.py:516`). No tuning record. |
| `Params::share_base` | `params.rs:200` | `0.3` | 0.3 | none | none | Was `SHARE_BASE`. (`analyze.py:527`.) No tuning record. |
| `Params::silence` | `params.rs:202` | `0.05` | 0.05 | none | none | Was `SILENCE`. Below this loudness nothing leads (`analyze.py:533`). The visualizer's `SILENT_LOUDNESS` copies it. |
| `Params::min_salience` | `params.rs:203` | `0.15` | 0.15 | none | none | Was `MIN_SALIENCE`. (`analyze.py:533`.) No tuning record. |
| `Params::takeover_ratio` | `params.rs:205` | `1.3` | 1.3 | none | none | Was `TAKEOVER_RATIO`. hand-tuned 2026-10, TASK-4.7 ("1.3 倍、连续 1 s 才换"). |
| `Params::takeover_steps` | `params.rs:206` | `4` | 4 steps; 4 x 0.25 s = 1 s | none | none | Was `TAKEOVER_STEPS`. hand-tuned 2026-10, TASK-4.7. |
| `Params::lead_sound` | `params.rs:208` | `0.1` | 0.1 | none | none | Was `SOUND` in `streams.rs`. What counts as sound when a stream's busiest moments are looked for (`analyze.py:526`). Same number as `bright_sound`, kept separate. |

## Inline literals

Numbers written inside functions, not named constants. They are not fields of `Params` and are not checked by the ledger test; they are listed so that no number is hidden. Rows for the ones that matter to a sweep may become fields in a later stage.

| name | where | value | in s or Hz | class | source | note |
|---|---|---|---|---|---|---|
| prior width | tempo.rs:`tempo` | 1 octave (sigma of the log2 prior) |  | B | librosa 0.11.0 `feature/rhythm.py:289` (`std_bpm=1.0`) and `:437` (`-0.5 * ((log2(bpms) - log2(start_bpm)) / std_bpm) ** 2`), checked in the GitHub source | Same form as `exp(-0.5 * log2(b / prior_bpm)^2)`. The centre is `prior_bpm`, which differs. |
| beat offset range | tempo.rs:`dp_beats` | from p/2 to 2p frames back |  | B | librosa 0.11.0 `beat.py:585` (`range(i - round(frames_per_beat / 2), i - 2 * frames_per_beat - 1, -1)`), checked in the GitHub source | Same window of earlier beats. |
| tempo lag window | tempo.rs:`window_acfs` | 4 beats of the slowest tempo |  | none | none | The autocorrelation is kept up to 4 x 60 / `min_bpm` s. No tuning record. |
| multiple search half-width | tempo.rs:`tempo_scores` | int(0.5 (m - 1)) frames for the multiple m |  | none | none | The longer the multiple the wider. No tuning record. |
| clarity peak half-width | tempo.rs:`tempo` | +-2 frames = 20 ms |  | none | none | Clarity is the best autocorrelation within 2 frames of the half, the period and the double (`analyze.py:204`). No tuning record. |
| beat tail | tempo.rs:`dp_beats` | the last 2 periods |  | none | none | The beat path ends at the best score in the last 2 periods (`analyze.py:227`). librosa uses another rule. |
| A4 reference | front.rs:`ChromaTimbreStage::new` | 440 Hz = MIDI 69 |  | C | derivation: the standard tuning pitch | Pitch class is `round(12 log2(f / 440) + 69) mod 12`. |
| timbre basis | front.rs:`ChromaTimbreStage::new` | cos(pi / 24 (k + 0.5) j), j = 1..12 |  | C | derivation: a DCT-II basis over the 24 bands | Written as `PI / 24.0`, the 24 being `TIMBRE_BANDS`. The j = 0 term is left out. |
| spectral flux lag | front.rs:`push_spectral_flux` | 2 frames back | = 19.95 ms | none | none | The flux `feel` measures compares each frame with the one two before (`analyze.py:136`). No tuning record. Not a field of `Params`: `feel` is tied to it (TASK-4.7 measured it so). |
| magnitude scale | front.rs:`Stft::new` | magnitudes divided by N / 4 | N / 4 = 256 (fine), 1024 (coarse) | C | derivation: a Hann window sums to N / 2 and a real sine splits its amplitude over two bins, so a sine of amplitude A reads A | Keeps the spectra in units of sample amplitude, which `compression`, `timbre_floor` and the visualizer's live `feel` (TASK-4.7: "按分析器定标") rely on. |
| HPSS mask exponent | front.rs:`Hpss::make` | 2 (`h2 / (h2 + p2)`) |  | B | librosa 0.11.0 `decompose.py:217` (`hpss(power=2.0)`) and `:397-402` (`softmask(..., power=power)`), checked in the GitHub source | A soft mask of the squared median-filtered magnitudes. librosa's default `margin=1.0` matches (no margin here). |
| section smoothing | sections.rs:`smooth` | uniform filter of 2 units |  | none | none | Each unit averaged with the one before (`analyze.py:441`). No tuning record. |
| novelty taper | sections.rs:`novelty` | Gaussian, sigma 0.5 of the half-width |  | none | none | `exp(-0.5 (2 v)^2)` over v in [-1, 1] (`analyze.py:270`). The structure is Foote's; the width is the prototype's. |
| pick minimum average window | streams.rs:`pick` | 3 frames |  | none | none | `max(3, ...)` (`analyze.py:88`). |
| complex-domain, HFC and flux forms | onset_diag.rs:`CandidateStage::push` | `sum_k abs(X(n) - abs(X(n-1)) exp(j (2 phi(n-1) - phi(n-2))))`; `sum_k k abs(X)^2`; `sum_k max(0, abs(X(n)) - abs(X(n-1)))` | no constants: the whole spectrum (513 bins), look-back 2, 0 and 1 frames | A | Duxbury et al. 2003 and Bello et al. 2004 (IEEE SPL 11(6), the form of madmom's `_complex_domain`, `onsets.py:525-548`, Dixon 2006); Masri 1996 (PhD thesis, Bristol: madmom's `high_frequency_content` weights the magnitude, `onsets.py:102-127`; the energy form `k abs(X)^2` is Dixon 2006's); Dixon 2006 (DAFx-06) | **Diagnostics only.** I could check Bello 2004, Masri 1996 and Dixon 2006 only through madmom's docstrings; Duxbury 2003 is from memory (no source read). Checked numerically (`ref/check.log`) against numpy formulas, librosa 0.11.0 `onset_strength` (flux) and madmom (complex domain, flux; HFC on its spectrum, `k abs(X)^2`). The first 1 (flux), 2 (complex domain) frames are 0. |
| IG tie resolution | examples/diag_onset.rs:`tie_epsilon` | `log2(n) / (n log2 41)` for `n` beats | about 0.007 for 200 beats | C | derivation: one beat moving one bin of the 41-bin error histogram changes the entropy by about `log2(n) / n` at most; divided by the IG normaliser `log2(41)` | **Diagnostics only** (the example). plan-v4 §7.4 says "within the IG resolution" without a value; stage 2 must set one. The report gives the selection with this resolution and with none. |

## Class counts

A / B / C / D / E / none over all rows above (constants, fields and inline literals): **A 8 / B 6 / C 10 / D 4 / E 0 / none 118** (stage 1 adds four class D rows: `drum_a`, `drum_b`, `drum_stream` and `MEASURE_BAND`; stage 2.0-O adds eleven diagnostics-only rows for the candidate onset functions: 8 A, 1 B, 2 C, none of them read by the analysis).
