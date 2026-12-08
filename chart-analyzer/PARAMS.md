# Parameter ledger of `chart-analyzer`

Every number the analysis depends on, with where it comes from. Stage 0a of the visualizer analysis
work (plan-v4, TASK-4.39). The code is unchanged in behaviour: `Params::default()` is today's values,
bit for bit, and the tunable ones can be injected (`analyze_with`, `back_with`, `front_with`).

`tests/ledger.rs` checks that every `const` in `back.rs`, `tempo.rs`, `sections.rs`, `streams.rs` and
`front.rs` and every field of `Params` has exactly one row here, that no row names something that is
gone, and that the `file:line` of a row is the line that declares it. Rows of the inline table are
not checked.

## Classes

- **A**: a paper gives the value, converted to seconds or Hz here.
- **B**: the default of a mainstream library, checked in its source (library, version, file, line).
- **C**: a derivation from other rows or from a standard.
- **D**: swept on the dev split of public annotated data.
- **E**: editorial, a visual design choice (not used in this crate).
- **none**: no source. Most rows. Where the value was tuned by hand on the prototype corpus the note says
  "hand-tuned 2026-10, TASK-4.7": there was no public dataset and no protocol, so it is not class D.

A value that matches a paper at a different hop or filterbank is `none`, with a note on the mismatch.
Stages 1 to 3 of the plan are meant to move rows out of `none`.

## Units

One fine frame is 220 samples at 22050 Hz = 9.977 ms (100.23 frames/s). One coarse frame is 1102
samples = 49.98 ms (20.01 frames/s). A time in seconds becomes frames by multiplying by 100.23 and
truncating. A fine-spectrum bin is 21.53 Hz wide (N = 1024), a coarse one 5.383 Hz (CN = 4096); a
frequency becomes a bin by rounding.

Sources checked: librosa 0.11.0 from GitHub (`librosa/beat.py`, `librosa/feature/rhythm.py`,
`librosa/onset.py`, `librosa/core/audio.py`). The prototype is `tools/chart/analyze.py` (read only) and
the tuning history is TASK-4.7 (read only); both are in the outer repository.


## Constants that stay `const` (structural)

| name | file:line | value and unit | in s or Hz | class | source | note |
|---|---|---|---|---|---|---|
| `SR` | `front.rs:32` | 22050 Hz | Nyquist 11025 Hz | B | librosa 0.11.0 `core/audio.py:61`, `load(sr=22050)` default (checked in the GitHub source) | The rate every file is resampled to. Only the value is a library default. |
| `N` | `front.rs:34` | 1024 samples | 46.4 ms window; 21.53 Hz per bin | none | none | Fine-frame FFT size, chosen for the prototype (`analyze.py:26`). Not matched to a source. Structural: array lengths depend on it. |
| `HOP` | `front.rs:35` | 220 samples | 9.977 ms; 100.23 frames/s | none | none | "10 ms frames" of the prototype (TASK-4.7, 2026-10-23). Not matched to a source. Structural. |
| `FPS` | `front.rs:37` | SR / HOP | 100.23 frames/s | C | derivation: `SR / HOP` | One fine frame is 9.977 ms. Every time in seconds below is multiplied by this and truncated to whole frames. |
| `CN` | `front.rs:39` | 4096 samples | 185.8 ms window; 5.383 Hz per bin | none | none | Coarse-frame FFT size (chroma, timbre, curves), prototype choice (`analyze.py:28`). Structural. |
| `CHOP` | `front.rs:40` | 1102 samples | 49.98 ms; 20.01 frames/s | none | none | Coarse hop, about 50 ms, prototype choice. Structural: it is the `hop` written in `curves`. |
| `CFPS` | `front.rs:42` | SR / CHOP | 20.009 frames/s | C | derivation: `SR / CHOP` | One coarse frame is 49.98 ms. |
| `EPS` | `front.rs:44` | 1e-9 |  | none | none | Numerical guard against division by zero. Structural. |
| `EPS32` | `front.rs:46` | 1e-9 (`f32`) |  | none | none | `EPS` where the Python adds it to a `float32` array. Structural. |
| `BLOCK` | `front.rs:54` | 256 frames | 2.55 s of fine frames | none | none | How many frames the streaming front end works through at a time. Changes memory use only: `blocks_give_the_whole_array_front_end_exactly` shows the result is the same for any block. |
| `PUSH` | `front.rs:56` | 8192 samples | 0.371 s | none | none | Samples the STFT takes at a time. Changes memory use only. |
| `TIMBRE_BANDS` | `front.rs:50` | 24 bands |  | none | none | Log-spaced bands of the timbre. An array length, so structural. Not matched to a library default. |
| `TIMBRE_COEFFS` | `front.rs:51` | 12 coefficients |  | none | none | DCT coefficients the timbre keeps. An array length, so structural. Not matched to a library default. |
| `FEATURES` | `sections.rs:23` | 25 |  | C | derivation: 12 chroma + 12 timbre + 1 loudness | Length of a section feature. Structural. |
| `LABELS` | `sections.rs:27` | 26 |  | C | derivation: the letters A to Z | Section labels cycle through the alphabet. |
| `LEAD_NAMES` | `streams.rs:35` | 4 names |  | C | derivation: the four streams of `Front` | The streams the lead chooses between, in the order of `Front`'s four. |
| `MIN_SECONDS` | `back.rs:21` | 6.0 s | 6 s = 601 frames | none | none | Not used anywhere in the code. Its comment says a prefix shorter than this is too short for the tempo windows, which are 8 s (`tempo_win`): the two disagree. Kept as it is. |

## `Params` fields (tunable)

One row per field of `Params` in `params.rs`; "was" names the constant the field replaced. `Params::default()` has the values below.

| name | file:line | value and unit | in s or Hz | class | source | note |
|---|---|---|---|---|---|---|
| `Params::median_size` | `params.rs:22` | 17 (was `MEDIAN_SIZE`) | 17 frames = 169.6 ms over time; 17 bins = 366 Hz over frequency | none | none | HPSS median kernel for both axes. The old comment at `front.rs:47-49` said 80 ms; the true value is 169.6 ms (17 x 9.977 ms), the same as the prototype's comment at `analyze.py:292`. plan-v4 §4 stage 0 says Fitzgerald 2010 used about 394 ms hops, so the value is not class A here (that figure is the plan's, not re-checked). Must be odd. |
| `Params::compression` | `params.rs:24` | 1000 (was `COMPRESSION`) |  | none | none | `log1p(1000 * magnitude)` of the spectra, magnitude divided by N/4 (`analyze.py:300`). No tuning record, not matched to a source. |
| `Params::chroma_range` | `params.rs:26` | 80 to 5000 Hz (was `CHROMA_RANGE`) | bins 15 to 928 of 4096 (5.383 Hz each) | none | none | Bins in this range vote for a pitch class (`analyze.py:246`). No tuning record. |
| `Params::chroma_compression` | `params.rs:28` | 100 (was `CHROMA_COMPRESSION`) |  | none | none | `log1p(100 * power)` before a bin votes (`analyze.py:250`). No tuning record. |
| `Params::timbre_range` | `params.rs:30` | 60 to 10000 Hz (was `TIMBRE_RANGE`) | 24 log-spaced bands, 25 edges | none | none | `geomspace(60, 10000, 25)` (`analyze.py:253`). No tuning record. |
| `Params::timbre_floor` | `params.rs:32` | 1e-8 (was `TIMBRE_FLOOR`) |  | none | none | Keeps the log of an empty band finite. A guard. |
| `Params::loud_floor` | `params.rs:34` | 1e-10 (was `LOUD_FLOOR`) | -100 dB floor of the loudness | none | none | Keeps the log of a silent frame finite. A guard. |
| `Params::raw_low` | `params.rs:36` | 30 to 160 Hz, lag 2 | bins 1..7 of 1024 = 21.5 to 150.7 Hz; lag 19.95 ms | none | none | Onset curve of the percussive part, low band (kick). SuperFlux (Böck and Widmer 2013) is the model, but the plan says its lag and max filter are given for 200 fps on a 24-band-per-octave log filterbank; here they run on linear bins at 100 fps. A simplified variant. Band edges and lag: no tuning record (`analyze.py:306`). |
| `Params::raw_mid` | `params.rs:37` | 160 to 4000 Hz, lag 2 | bins 7..186 = 150.7 to 4003 Hz; lag 19.95 ms | none | none | Mid band (snare). Same remark as `raw_low`. |
| `Params::raw_high` | `params.rs:38` | 5000 to 11000 Hz, lag 2 | bins 232..511 = 4994 to 11003 Hz; lag 19.95 ms | none | none | High band (hats). Same remark as `raw_low`. |
| `Params::raw_harmonic` | `params.rs:40` | 250 to 5000 Hz, lag 4 | bins 12..232 = 258 to 4994 Hz; lag 39.9 ms | none | none | Note onsets of the harmonic part, from 250 Hz so that melody counts more than bass (`analyze.py:308`). Same remark as `raw_low`. |
| `Params::band_low` | `params.rs:42` | 30 to 160 Hz, lag 2 | as `raw_low` | none | none | Whole-spectrum band for the beat's onset strength (`analyze.py:310`). Same remark as `raw_low`. |
| `Params::band_mid` | `params.rs:43` | 160 to 4000 Hz, lag 2 | as `raw_mid` | none | none | As `band_low`. |
| `Params::band_high` | `params.rs:44` | 5000 to 11000 Hz, lag 2 | as `raw_high` | none | none | As `band_low`. |
| `Params::flux_max_size` | `params.rs:46` | 3 bins (was a literal in `Superflux::push`) | 64.6 Hz | none | none | Width of the maximum filter over the earlier frame. SuperFlux uses 3 bins of a log filterbank; here they are linear bins, so the Hz width differs. librosa's `onset_strength` default is `max_size=1` (`onset.py:222`), which is plain flux. |
| `Params::energy_low_end` | `params.rs:49` | 160 Hz (was a literal in `energy_sums`) | bin 7 | none | none | End of the percussive energy's low part (`analyze.py:315`). The same number as the `raw_low` edge, but not tied to it. |
| `Params::energy_mid_end` | `params.rs:50` | 4000 Hz (was a literal in `energy_sums`) | bin 186 | none | none | End of the mid part (`analyze.py:316`). |
| `Params::energy_high_start` | `params.rs:51` | 5000 Hz (was a literal in `energy_sums`) | bin 232 | none | none | Start of the high part (`analyze.py:317`). |
| `Params::odf_sigma` | `params.rs:55` | 1.0 frame (was `ODF_SIGMA`) | 9.98 ms (Gaussian sigma) | none | none | Smooths each raw onset curve (`analyze.py:337`). No tuning record. |
| `Params::scale_percentile` | `params.rs:57` | 98 (was `SCALE_PERCENTILE`) |  | none | none | A song's strong onsets read about 1 (`analyze.py:78`). No tuning record. |
| `Params::odf_ceiling` | `params.rs:59` | 1.5 (was `ODF_CEILING`) |  | none | none | No onset reads more than this (`analyze.py:337`). No tuning record. |
| `Params::local_seconds` | `params.rs:61` | 3.0 s (was `LOCAL_SECONDS`) | 300 frames = 2.99 s | none | none | A band's level is measured against this window for the beat's onset strength. TASK-4.7 (2026-10-24) found that this per-band normalisation flattens onset density; it is why `feel` uses the raw flux. |
| `Params::local_floor` | `params.rs:63` | 0.1 (was `LOCAL_FLOOR`) |  | none | none | Floor of the local level, as a fraction of the song's mean (`analyze.py:345`). No tuning record. |
| `Params::clarity_from` | `params.rs:65` | 0.1 (was `CLARITY_FROM`) |  | none | none | hand-tuned 2026-10, TASK-4.7. The comment says "calibrated on the built and rubato test songs, see evaluate.py": the 24 built songs of the prototype, no public data (`analyze.py:355`). |
| `Params::clarity_range` | `params.rs:66` | 0.25 (was `CLARITY_RANGE`) |  | none | none | hand-tuned 2026-10, TASK-4.7. As `clarity_from`. |
| `Params::min_pulse` | `params.rs:68` | 0.3 (was `MIN_PULSE`) |  | none | none | hand-tuned 2026-10, TASK-4.7. Below it the song has no beats (TASK-4.7, 2026-10-23; `analyze.py:361`). Beethoven 7 (clarity 0.22) was judged beatless by it. |
| `Params::pulse_percentile` | `params.rs:70` | 75 (was `PULSE_PERCENTILE`) |  | none | none | hand-tuned 2026-10, TASK-4.7 (`analyze.py:357`). |
| `Params::skipped_beat` | `params.rs:72` | 1.5 periods (was `SKIPPED_BEAT`) |  | none | none | hand-tuned 2026-10, TASK-4.7. Added 2026-10-24 so that kick and snare on every other beat do not halve the tempo (TASK-4.7; `analyze.py:370`). |
| `Params::half_beat_span` | `params.rs:74` | 16 beats (was `HALF_BEAT_SPAN`) |  | none | none | hand-tuned 2026-10, TASK-4.7 (`analyze.py:376`). |
| `Params::half_beat_min` | `params.rs:76` | 8 beats (was `HALF_BEAT_MIN`) |  | none | none | hand-tuned 2026-10, TASK-4.7 (`analyze.py:375`). |
| `Params::bpm_span` | `params.rs:78` | 16 beats (was `BPM_SPAN`) |  | none | none | Beats sit on 10 ms frames, so the tempo is read over 16 beats to be finer than one frame (`analyze.py:381`). |
| `Params::near_frames` | `params.rs:80` | 3 frames (was `NEAR`) | +-29.9 ms | none | none | Kick and snare strength are read this close to a beat (`analyze.py:235`). No tuning record. |
| `Params::meter_min_beats` | `params.rs:82` | 16 beats (was `METER_MIN_BEATS`) |  | none | none | (`analyze.py:394`.) No tuning record. |
| `Params::meters` | `params.rs:84` | (4, 1.0), (3, 0.8) (was `METERS`) |  | none | none | hand-tuned 2026-10, TASK-4.7. A bar of three is given a prior of 0.8 (`analyze.py:409`). |
| `Params::downbeat_weights` | `params.rs:86` | 1.0, 0.7, -0.7, 0.3 (was `DOWNBEAT_WEIGHTS`) |  | none | none | hand-tuned 2026-10, TASK-4.7. Harmony change, kick, snare (negative: the backbeat), loudness rise (`analyze.py:407`). |
| `Params::meter_margin` | `params.rs:88` | 0.6 (was `METER_MARGIN`) |  | none | none | hand-tuned 2026-10, TASK-4.7 (`analyze.py:417`). |
| `Params::strength_full` | `params.rs:90` | 3.0 (was `STRENGTH_FULL`) |  | none | none | A beat's strength reads 1 at this onset strength (`analyze.py:422`). No tuning record. |
| `Params::percussive_sigma` | `params.rs:92` | 0.1 s (was `PERCUSSIVE_SIGMA`) | 10.02 frames | none | none | Smooths the percussive and harmonic energy for the share curve (`analyze.py:494`). No tuning record. |
| `Params::bright_low_percentile` | `params.rs:94` | 5 (was `BRIGHT_LOW_PERCENTILE`) |  | none | none | (`analyze.py:491`.) No tuning record. |
| `Params::bright_high_percentile` | `params.rs:95` | 95 (was `BRIGHT_HIGH_PERCENTILE`) |  | none | none | (`analyze.py:491`.) No tuning record. |
| `Params::bright_sound` | `params.rs:97` | 0.1 (was `SOUND` in `back.rs`) |  | none | none | A moment has sound above this loudness (0 to 1) (`analyze.py:491`). No tuning record. `lead_sound` is the same number in `streams.rs`, kept separate. |
| `Params::loud_top_percentile` | `params.rs:100` | 99 (was `LOUD_TOP_PERCENTILE`) |  | none | none | (`analyze.py:389`.) No tuning record. |
| `Params::loud_floor_percentile` | `params.rs:101` | 5 (was `LOUD_FLOOR_PERCENTILE`) |  | none | none | (`analyze.py:390`.) No tuning record. |
| `Params::loud_range_db` | `params.rs:102` | 40 dB (was `LOUD_RANGE_DB`) |  | none | none | The loudness curve spans at most this many dB (`analyze.py:390`). No tuning record. |
| `Params::multiples` | `params.rs:106` | (0.5, 0.5), (1, 1), (2, 1), (3, 1), (4, 1) (was `MULTIPLES`) | lag multiples and weights | none | none | The tempo scoring of the real-time tracker (`rhythm.rs`) "with its multiples" (TASK-4.7). Not matched to a library; librosa's tempo averages a windowed autocorrelation instead. |
| `Params::min_bpm` | `params.rs:107` | 50 bpm (was `MIN_BPM`) | lag 120 frames = 1.197 s (50.1 bpm) | none | none | No tuning record. librosa `tempo` has a `max_tempo=320` (`feature/rhythm.py:291`) and no minimum. |
| `Params::max_bpm` | `params.rs:108` | 220 bpm (was `MAX_BPM`) | lag 27 frames = 269 ms (222.7 bpm) | none | none | No tuning record. |
| `Params::prior_bpm` | `params.rs:111` | 140 bpm (was `PRIOR_BPM`) | log2 distance, sigma 1 octave | none | none | Centre of the tempo prior. Moved from 120 to 140 on 2026-10-24 on the owner's decision to read fast rather than slow (TASK-4.7); 150 was tried and gave 222 for a 110 bpm song. The shape of the prior (log-normal in log2 bpm, sigma 1 octave) is librosa's, see the inline row below, but its centre is not (librosa `start_bpm=120`, `feature/rhythm.py:288`). |
| `Params::tempo_win` | `params.rs:113` | 8.0 s (was `TEMPO_WIN`) | 801 frames = 7.99 s | B | librosa 0.11.0 `feature/rhythm.py:290`, `tempo(ac_size=8.0)`, used at `:413` (checked in the GitHub source) | Only the length matches. librosa takes a Hann-windowed autocorrelation tempogram and averages it; here each window is scored and the path is found by Viterbi. |
| `Params::tempo_step` | `params.rs:114` | 1.0 s (was `TEMPO_STEP`) | 100 frames = 0.998 s | none | none | Windows are a second apart. No tuning record. |
| `Params::feel_win` | `params.rs:116` | 8.0 s (was `FEEL_WIN`) | 801 frames = 7.99 s; resolution 0.125 Hz | none | none | hand-tuned 2026-10, TASK-4.7 (the E metric of 2026-10-24: 8 s window, modulation spectrum 0.5 to 12 Hz). |
| `Params::feel_step` | `params.rs:117` | 2.0 s (was `FEEL_STEP`) | 200 frames | none | none | hand-tuned 2026-10, TASK-4.7. |
| `Params::feel_band` | `params.rs:119` | 0.5 to 12 Hz (was `FEEL_BAND`) |  | none | none | hand-tuned 2026-10, TASK-4.7. Picked among variants A to G on 21 real songs by how well the order agreed with the owner's (TASK-4.7); the songs are not public. |
| `Params::feel_fast` | `params.rs:122` | 5.8 Hz (was `FEEL_FAST`) |  | none | none | hand-tuned 2026-10, TASK-4.7. 5.6 and 115 bpm were tried and turned the 8-bit 100 and 110 bpm test songs into 200 and 220. |
| `Params::fast_below` | `params.rs:123` | 108 bpm (was `FAST_BELOW`) |  | none | none | hand-tuned 2026-10, TASK-4.7. See `feel_fast`. |
| `Params::double_tolerance` | `params.rs:125` | 0.1 (was `DOUBLE_TOLERANCE`) |  | none | none | No tuning record (`analyze.py:180`). |
| `Params::tempo_change` | `params.rs:128` | 30 per octave squared (was `TEMPO_CHANGE`) | per 1 s step between windows | none | none | hand-tuned 2026-10, TASK-4.7 (2026-10-24: tempo follows the song by Viterbi; a 134 to 100 bpm change is 0.42 octave). |
| `Params::anchor_width` | `params.rs:130` | 0.75 octave (was `ANCHOR_WIDTH`) |  | none | none | hand-tuned 2026-10, TASK-4.7. 0.5 could not follow the 134 to 100 bpm change; without the anchor King Gnu went from 186 to 93 and Queen from 163 to 81 (TASK-4.7). |
| `Params::evidence_floor` | `params.rs:132` | 1e-3 (was `EVIDENCE_FLOOR`) |  | none | none | The log of any weaker evidence is the same (`analyze.py:188`). No tuning record. |
| `Params::beat_tightness` | `params.rs:134` | 100 (was `BEAT_TIGHTNESS`) | per squared log ratio of interval to period | B | librosa 0.11.0 `beat.py:43` (`beat_track(tightness=100)`) and `beat.py:589` (`cumscore[loc] - tightness * (log(i - loc) - log(frames_per_beat))**2`), checked in the GitHub source | The penalty has the same form as `dp_beats` (Ellis 2007's, as librosa ports it). librosa also divides the onset envelope by its standard deviation, as `onset_strength` does here, but here kick and snare are added first (`period_steered`), so the scale is not the same. |
| `Params::loud_weight` | `params.rs:138` | 2.0 (was `LOUD_WEIGHT`) |  | none | none | The loudness's weight against chroma and timbre in the section feature (`analyze.py:426`). No tuning record. |
| `Params::compare_seconds` | `params.rs:141` | 10 s (was `COMPARE_SECONDS`) | 20 units (0.5 s each without a beat) either side | none | none | hand-tuned 2026-10, TASK-4.7. The novelty kernel is the Gaussian-tapered checkerboard of Foote's novelty measure (named in the code; the paper was not re-checked here), but its width is the prototype's own (TASK-4.7: 10 s either side). |
| `Params::min_kernel` | `params.rs:142` | 4 units (was `MIN_KERNEL`) |  | none | none | (`analyze.py:438`.) No tuning record. |
| `Params::section_seconds` | `params.rs:144` | 8 s (was `SECTION_SECONDS`) |  | none | none | hand-tuned 2026-10, TASK-4.7. Sections are at least 8 s long (TASK-4.7). |
| `Params::min_section_units` | `params.rs:145` | 2 units (was `MIN_SECTION_UNITS`) |  | none | none | (`analyze.py:438`.) No tuning record. |
| `Params::section_threshold` | `params.rs:147` | 0.2 (was `SECTION_THRESHOLD`) |  | none | none | hand-tuned 2026-10, TASK-4.7 (`analyze.py:443`). |
| `Params::seconds_per_section` | `params.rs:149` | 12 s (was `SECONDS_PER_SECTION`) |  | none | none | hand-tuned 2026-10, TASK-4.7. At most one boundary per 12 s of song (TASK-4.7). |
| `Params::snap_confidence` | `params.rs:151` | 0.3 (was `SNAP_CONFIDENCE`) |  | none | none | (`analyze.py:445`.) No tuning record. |
| `Params::half_second` | `params.rs:153` | 0.5 s (was `HALF_SECOND`) | 10 coarse frames = 0.4998 s | none | none | Section unit without a beat (`analyze.py:432`). No tuning record. |
| `Params::same_section` | `params.rs:155` | 0.75 (was `SAME_SECTION`) | cosine similarity | none | none | A section is the same as an earlier one from this similarity (`analyze.py:457`). No tuning record. |
| `Params::phrase_unit` | `params.rs:158` | 0.25 s (was `PHRASE_UNIT`) | 5 coarse frames = 0.2499 s | none | none | hand-tuned 2026-10, TASK-4.7. Phrase starts use a 2 s scale novelty (TASK-4.7). |
| `Params::phrase_kernel` | `params.rs:159` | 8 units (was `PHRASE_KERNEL`) | 2 s either side | none | none | hand-tuned 2026-10, TASK-4.7 (`analyze.py:482`). |
| `Params::phrase_radius` | `params.rs:160` | 6 units (was `PHRASE_RADIUS`) | 1.5 s | none | none | hand-tuned 2026-10, TASK-4.7 (`analyze.py:484`). |
| `Params::phrase_threshold` | `params.rs:161` | 0.3 (was `PHRASE_THRESHOLD`) |  | none | none | hand-tuned 2026-10, TASK-4.7 (`analyze.py:484`). |
| `Params::phrase_min_loudness` | `params.rs:162` | 0.05 (was `PHRASE_MIN_LOUDNESS`) |  | none | none | (`analyze.py:484`.) No tuning record. The same number as `silence`. |
| `Params::pick_gaps` | `params.rs:166` | 0.06, 0.06, 0.04, 0.1 s (was `GAPS`) | 6, 6, 4, 10 frames = 60, 60, 40, 100 ms either side | none | none | Peak picking window of the low, mid, high and harmonic streams (`analyze.py:338`). No tuning record. |
| `Params::pick_delta` | `params.rs:169` | 0.12 (was `DELTA`) |  | none | none | A peak is this far above the local mean (`analyze.py:83`). The structure is common peak picking; the values are the prototype's, with no tuning record. |
| `Params::pick_average` | `params.rs:170` | 0.25 s (was `AVERAGE`) | mean over 50 frames = 0.499 s | none | none | (`analyze.py:83`.) No tuning record. |
| `Params::pick_floor` | `params.rs:171` | 0.2 (was `FLOOR`) |  | none | none | Onsets weaker than 0.2 are left out (TASK-4.7: "弱于 0.2 的不要"). No tuning record beyond that. |
| `Params::min_lead` | `params.rs:173` | 1.5 s (was `MIN_LEAD`) |  | none | none | A lead span shorter than this is merged (`analyze.py:555`). No tuning record. |
| `Params::lead_step` | `params.rs:175` | 0.25 s (was `LEAD_STEP`) | 25 frames = 0.249 s | none | none | (`analyze.py:528`.) No tuning record. |
| `Params::busy_sigma` | `params.rs:177` | 0.7 s (was `BUSY_SIGMA`) |  | none | none | (`analyze.py:525`.) No tuning record. |
| `Params::busy_percentile` | `params.rs:179` | 95 (was `BUSY_PERCENTILE`) |  | none | none | (`analyze.py:526`.) No tuning record. |
| `Params::busy_ceiling` | `params.rs:180` | 1.5 (was `BUSY_CEILING`) |  | none | none | (`analyze.py:527`.) No tuning record. |
| `Params::share_sigma` | `params.rs:182` | 1.0 s (was `SHARE_SIGMA`) |  | none | none | (`analyze.py:516`.) No tuning record. |
| `Params::share_power` | `params.rs:183` | 0.3 (was `SHARE_POWER`) |  | none | none | Makes the share flatter so that a loud bass does not swallow the rest (`analyze.py:516`). No tuning record. |
| `Params::share_base` | `params.rs:185` | 0.3 (was `SHARE_BASE`) |  | none | none | (`analyze.py:527`.) No tuning record. |
| `Params::silence` | `params.rs:187` | 0.05 (was `SILENCE`) |  | none | none | Below this loudness nothing leads (`analyze.py:533`). The visualizer's `SILENT_LOUDNESS` copies it. |
| `Params::min_salience` | `params.rs:188` | 0.15 (was `MIN_SALIENCE`) |  | none | none | (`analyze.py:533`.) No tuning record. |
| `Params::takeover_ratio` | `params.rs:190` | 1.3 (was `TAKEOVER_RATIO`) |  | none | none | hand-tuned 2026-10, TASK-4.7 ("1.3 倍、连续 1 s 才换"). |
| `Params::takeover_steps` | `params.rs:191` | 4 steps (was `TAKEOVER_STEPS`) | 4 x 0.25 s = 1 s | none | none | hand-tuned 2026-10, TASK-4.7. |
| `Params::lead_sound` | `params.rs:193` | 0.1 (was `SOUND` in `streams.rs`) |  | none | none | What counts as sound when a stream's busiest moments are looked for (`analyze.py:526`). Same number as `bright_sound`, kept separate. |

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
| section smoothing | sections.rs:`smooth` | uniform filter of 2 units |  | none | none | Each unit averaged with the one before (`analyze.py:441`). No tuning record. |
| novelty taper | sections.rs:`novelty` | Gaussian, sigma 0.5 of the half-width |  | none | none | `exp(-0.5 (2 v)^2)` over v in [-1, 1] (`analyze.py:270`). The structure is Foote's; the width is the prototype's. |
| pick minimum average window | streams.rs:`pick` | 3 frames |  | none | none | `max(3, ...)` (`analyze.py:88`). |

## Class counts

A / B / C / D / E / none over all rows above (constants, fields and inline literals): **A 0 / B 5 / C 7 / D 0 / E 0 / none 108**.
