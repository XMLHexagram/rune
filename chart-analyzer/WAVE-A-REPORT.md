# Wave A report (TASK-4.39)

Wave A is the work after Phase 5 (`2a074e572`) that keeps the offline analysis results unchanged (charts, plans and 285-D vectors) and changes memory, speed, redundant parameters and the live path. Two live-path changes are fixes on purpose: the beat tracker reset at a track change (A2b-1) and the frame-rate independent song clock (A2b-3). This file lists what was merged, what was rejected, and the one 888-test confirmation. It was written after the final freeze. No `*/src/` file changed after the freeze commit `FROZEN_HEAD_2` below.

Raw run files are not in the repository. They are in the directories that `tools/wave-a/gates-a4.sh` reads from the environment (`WA_TEST_V1`, `WA_TEST_V2`).

## 1. Result in one table

| item | outcome |
|---|---|
| A1a streaming | merged: the scan holds neither the whole coarse rows nor the whole PCM statistics |
| A1b SIMD | merged: bit-for-bit equal sorting network, 15 % to 33 % less CPU time |
| A2a | merged: `SILENCE` and `CUE_LIFT` removed as redundant (`none` -2) |
| A2b-1 | merged: the beat tracker resets cleanly at a track change; later hardening gives each ring its own PCM marks |
| A2b-2 | not merged (stop rule, see 4.3) |
| A2b-3 | merged: the song clock pulls per second; a pause is an edge |
| A3a | merged: `skipped_beat` derived (`none` -1), `tempo_win` and `feel_win` share one default, the tempo path runs in continuous time |
| A3b | merged: `half_beat_min` is derived (`none` -1) |
| A3c-1 | merged: `double_tolerance` removed (`none` -1) |
| A3c-2a | merged, then **reverted** after the first 888-test run (section 5) |
| A3c-2b | rejected: the calibration chose the lower end of the grid on all five folds |
| A3d | rejected: octave candidate (b) changed no dev track |
| `none` ledger | `124` to `119` (-5). No row was relabelled to reach this. |
| 888-test (second run) | all checks pass; 0 of 888 charts and 0 of 888 plan series differ from `2a074e572`; 285-D vectors equal on 888 of 888 tracks |

## 2. Commits

- Base: `2a074e572` (Phase 5, final).
- `FROZEN_HEAD`, first freeze (the first 888-test run): `08dd4f4d9516f8f4eeefcad43b292795a0d413c1`.
- `FROZEN_HEAD_2`, second and final freeze (the second 888-test run): `d7a3dadac42bb320be3c0c9a042617e28bc32738`. It is `FROZEN_HEAD` plus one revert of A3c-2a.
- After `FROZEN_HEAD_2` the branch has only this report and `tools/wave-a/gates-a4.sh`. `git diff FROZEN_HEAD_2..HEAD -- '*/src/'` is empty (checked by the gates script).

## 3. What each part did

### A1a: streaming

The coarse rows and the PCM statistics are no longer kept for the whole song. A scan of 19 tracks, one process per track, shows a slope of -17.60 MB per minute of audio in the peak RSS. The longest track (Ravel, 15.3 min) went from 334.9 MB to 63.9 MB (-80.9 %). The 285-D vectors are equal bit for bit on the 864 dev tracks and on the 888 test tracks.

### A1b: sorting network

The median filter uses a pruned Batcher network of 17 lines. The network is proved on all `2^17` inputs of 0 and 1, and a gate checks that the inputs are non-negative and finite (the domain where the network and the old sort agree). On the `perf_gate` grid (8 cells, tracks m1 to m3 and the 19-track set, 5 alternating repeats), all 8 cells use 15 % to 33 % less CPU time (0.666 to 0.854 of the base). Wall time is 0.671 to 0.911 of the base; the smallest gain is `chart_decode_some`, 8.9 % faster. A counting allocator shows the heap peak grows by +11,132 B in one case and +256 B in the other. The RSS table has 38 rows. Two rows were over the per-row limit and the row-by-row rule said FAIL: `ballad_celine_titanic.flac` `chart_decode_none` (27,808 kB against 26,640 kB) and the Ravel track `bundle_decode_none` (60,208 kB against 57,456 kB). The ratio of the sums over all 38 rows is 1.0037, inside the 1.02 limit. The deterministic counting allocator shows the exact heap peak differs by +11,132 B and +256 B only, and ten A/A runs of the same binary spread by 3,216 kB and 5,472 kB in `maxrss`. On that evidence the Lead judged the two rows to be noise, without loosening the rule, and split the gate in two: `rss-clean-sum-within-1.02` and `heap-peak-within-64k`. Both pass.

### A2: runtime clock

- A2a removes `SILENCE` and `CUE_LIFT` as redundant constants (`none` -2).
- A2b-1 (`476f7f450`): the beat tracker resets cleanly when the track changes, which fixes the tail of track A leaking into the head of track B. Later commits (`38661d452`, `8b5b7c50a`) harden it: each ring has its own `PcmMarks`, so a ring rebuilt for another format cannot leave a cursor out of place.
- A2b-3: `CLOCK_PULL` is per second, not per frame, so the clock follows the same curve at every frame rate. A pause is an edge: `was_playing` has four paths and all four are tested. `rhythm_bench` A/A and ABBA: 8 of 8 cells pass; the P99 frame time of the 44100 Hz, 60 fps steady cell is 0.0315 ms (the four 60 fps cells range from 0.0305 ms to 0.3373 ms; the `backlog` cell is the 0.3373 ms one).

### A3: tempo and meter

- `skipped_beat` is the edge between one beat and two (1.5), derived instead of tuned (`none` -1). Dev bytes are equal.
- `half_beat_min` is `half_beat_span / 2` (`none` -1).
- `double_tolerance` is gone: an octave is a lag the search has, within half a frame of `min_bpm` and `max_bpm` (`none` -1). The schema row has one parent field; it names `min_bpm`.
- The tempo path runs in continuous time: the transition cost is `tempo_change d^2 / dt`. At the default step the bytes are equal. The step sensitivity is in `P5-PARAMS.md` (A3a).
- `meter_margin`: the 5-fold grouped calibration chose `0.10`, the lower end of the grid, on every fold. The protocol refuses a value at the end of the grid, so `0.6` stays and the row stays `none`.
- Octave candidate (b) (`feel_fast` with a drum-weight condition): no dev track changed. Not merged.

## 4. Stops and rejections, as they happened

### 4.1 A3c-2b (calibration)

Rejected as in section 3. The loss fell on every step to the left, so the best value lies outside the pre-registered grid.

### 4.2 A3d

Rejected as in section 3.

### 4.3 A2b-2 (`ENERGY_SHORT_SECONDS`)

The experiment touched the `level` histogram. The stop rule fired, and nothing was merged. The row stays `none`.

## 5. The 888-test runs

The rule was one confirmation. It ran twice, and both runs are kept. The reason is below. No parameter, test or line of production code was changed after the first result, except the pre-registered revert of one merged item.

Both runs used the `final-test-confirm` build of `eval`, `plan_eval`, `note_eval` and `dump_semantic_tone` (never `--all-features`). The default build refuses `--split test` in every runner; `gates-a4.sh` checks this. The `database` crate had no `final-test-confirm` feature before, so `dump_semantic_tone` could not read the test split. The feature (default off) was added in the first freeze commit; the base run of `2a074e572` used the same one-line change in a scratch tree.

### 5.1 First run, `08dd4f4d9`: failed

| check | result |
|---|---|
| 285-D vectors | 888 of 888 equal bit for bit |
| Line 3 Rumba (adjudicated) | PASS (one exception) |
| charts against `2a074e572` | **44 of 888 differ** |
| `eval compare` Lines 1 and 2 | **FAIL**: `gtzan/country` lower bound -0.019 on `beat_f`, -0.057 on `cmlt`, -0.014 on `info_gain`, -0.019 on `down_f` (margin 0.01) |
| `plan_eval compare` Lines 1 and 2 | **FAIL**: 1 track fails the tempo gate (`gtzan/country`, grid changed, largest relative difference 0.5069) |
| cause | `gtzan/country/country.00064.wav` went from 66.17 to 132.35 bpm: `beat_f` 1.0 to 0.667, `tempo_acc1` 1 to 0, `down_f` 1 to 0.667. The step A3c-2a had changed which meter score the decisions read. Dev did not show it. |

The 888-test stop rule of the Wave A design applied: a regression on the test split is not tuned away, the merged item is undone. With the owner's explicit approval, A3c-2a was reverted as a whole (the decisions read the meter confidence again, as in P5). The test pin of the `Params` field count (120, from A3b and A3c-1) stays. `P5-PARAMS.md` records the reason. No parameter was tuned on test data. This is also why the dev gates of A3 did not catch it: 51 of 864 dev charts changed, all within the gates, and the regression is one track in a cell of 53.

Wave C step S4 replaces the meter confidence with a 5-parameter conditional logit and removes `meter_margin`.

### 5.2 Second run, `FROZEN_HEAD_2`: all checks pass

The 285-D base vectors were not computed again: they are the file of the first run, made by the same `2a074e572` base binary on the same 888 tracks.

Baseline: the Phase 5 test results of `2a074e572` (None and Some), and the P3b results for Lines 1 and 2, as in Phase 5.

| check | result |
|---|---|
| charts against `2a074e572`, None and Some | 0 of 888 differ; `eval compare --strict`: PASS |
| `plan_eval` against `2a074e572`, None and Some | `--strict`: PASS, 888 tracks, every row and every series file equal to the byte |
| Line 1 (None against P3b), `eval compare` | PASS |
| Line 2 (Some against P3b), `eval compare` | PASS |
| non-inferiority and ECE (`verify_test.py`, nine metrics, three lines) | 0 failures. Lines 1 and 2: difference exactly 0 on all nine. |
| Line 3 (Some against None), `eval compare` raw | `RESULT: FAIL (1 failures)`: the one Rumba track, as in P3b and in Phase 5 |
| Line 3 adjudicated | PASS (one disclosed exception) |
| Rumba `Media-103911.wav` | mid 0.5116 (at least 0.50), high 0.6739 (at least 0.50), low 0.3305 (P3b: 0.3305), total 0.4560 (P3b: 0.4560). No other track is below 50 %. The exception count is 1. |
| 216 of 888 charts differ between None and Some | same number as P3b and Phase 5 |
| `plan_eval compare`, Lines 1, 2, 3 and against `2a074e572` | exit 0; 888 paired; 0 failed; 0 tracks fail the tempo gate; 0 fail the `beat_tempo` gate |
| 285-D, `dump_semantic_tone --mode features --split test` | 888 of 888 equal to the base, bit for bit (`compat_v1`: no drift) |
| SMD test `note_eval` (25 tracks) | chart F 0.7327 (None) and 0.7806 (Some); live F 0.2014; all equal to Phase 5 |

The non-inferiority table has no information beyond the equality here: the new charts are the Phase 5 charts.

Both runs are on disk side by side. The first is not overwritten.

## 6. Ledger

`none` rows: `124` before Wave A, `119` after. The five: `SILENCE`, `CUE_LIFT` (A2a), `skipped_beat`, `half_beat_min`, `double_tolerance` (A3). `meter_margin` stays `none`. No other row changed class. The ledger test pins the three A3 moves in its `WAVE_A` table.

## 7. For Wave B

- The code on this branch gives the same charts, plans and 285-D vectors as `2a074e572` on all 888 test tracks. Wave B can take the Phase 5 numbers as its baseline.
- The test split has now been read four times in this PR line (P3b, Phase 5, and the first and the final run of Wave A). Any new look must be approved by the owner first.
- `meter_margin` and the meter confidence are still the P5 forms. Do not rebuild A3c-2a on top of them; S4 replaces them.
- The `gates-a3.sh` script refers to `meter_margin_scale`, a test that was deleted with the revert. Use `gates-a4.sh` as the model for later gates.
