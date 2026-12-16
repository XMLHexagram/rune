# Wave B report (TASK-4.39)

Wave B is the work after Wave A (`W_A = 1edd92fd865d77af83f265512d82abc0fc04c85d`) that thaws four policy-frozen front-end parameters, calibrates them on the dev split with a pre-registered protocol, and puts the winners in `Params::default()`. One parameter won: `raw_harmonic.lag`, 4 to 1. The other three stopped, and the report says why. The frozen commit is `W_B = f425d9af5`. No `*/src/` file changed after it; this file and the B3 tools are the only later changes.

Raw run files are not in the repository. They are in the directories that `tools/wave-b/b3-confirm.sh` reads from the environment (`WB_B3_DIR`, `WB_A4_DIR`).

## 1. Result in one table

| item | outcome |
|---|---|
| B0 | test decoupling, ledger L0 (a Wave B table), Holm `m = 4`, power rule, pre-registration; byte-identical on dev |
| B1 | 4 factors, 17 grid points, 864-dev (838 scored): one winner, `raw_harmonic.lag` 4 to 1 |
| B2 | one behaviour commit (`05b108e31`, one line); `compat_v1` and `v1_frozen` unchanged; 864-dev 285-D equal to the base |
| B3 (888-test, one run on `W_B`) | all seven checks pass; 285-D equal on 888 of 888 tracks; tempo, beats, meter, sections and bpm change on 0 of 888 tracks |
| Gain on `onset_f_harmonic` (SMD test, 25 tracks) | None +0.0231 [+0.0194, +0.0274]; Some +0.0152 [+0.0127, +0.0181] |
| Ledger | C 89 to 88, D 18 to 19, `none` stays 71 (the total `none` count stays 119). No row was relabelled. |
| Hand test | **open**: `raw_harmonic.lag` changes the notes of the chart. The owner must test it by hand. |

## 2. Commits

| commit | what |
|---|---|
| `8ccb09e78`, `9db53f37c` | B0: oracle tests tied to `v1_frozen`; I-iso test (thawed defaults do not reach `compat_v1`) |
| `cf8aad381`, `8fe070598` | B0: ledger L0, policy-frozen legend |
| `670e0e902`, `6b23ec20d`, `0ab24c540` | B0: I-cache, `select --power fit-oof`, `--reps`, `--export-oof`, `eval holm`, `gates-b.sh` |
| `f7d1cdc75` | B0: pre-registration |
| `05b108e31` | B2: `raw_harmonic.lag` 4 to 1 in `Params::default()` |
| `d9b2f5916`, `1b935e26a`, `f425d9af5` | B2: ledger, `PARAMS.md`, `P5-PARAMS.md`, hygiene (**`W_B`**) |
| `973fff3c1` | B3: `b3-confirm.sh`, `verify_test_b.py` |

## 3. B0: protocol before data

- The tests that hard-coded v1 numbers now read `Params::v1_frozen()`, so a thawed default cannot break them for the wrong reason.
- Ledger L0: a `WAVE_B` table moves a row from `C (policy-frozen: v1_frozen)` to `D (fit)` only with a named test and an anchor in `P5-PARAMS.md`.
- Holm step-down with `m = 4`, one-sided H0: gain at most 0.002, alpha 0.025, 10000 deterministic draws, and `lo95 > 0.002` at the same time. Power rule: a `Fit` outcome uses the 90 % half-width of the out-of-fold interval.
- The pre-registration (`P5-PARAMS.md`, Wave B) was committed before the first B1 run. `select.rs` switches default to off, so the P5 selection output is unchanged.

## 4. B1: calibration on 864-dev

Five-fold grouped out-of-fold selection. 17 grid points over four factors. Every point ran `eval` (None and Some), `plan_eval` and `note_eval chart`.

| factor | main metric | outcome | Holm (`m = 4`) |
|---|---|---|---|
| `raw_harmonic.lag` | `onset_f_harmonic` (25 SMD) | **lag 1 chosen by 5 of 5 folds**; gain +0.0224 [+0.0182, +0.0269]; 90 % half-width 0.0036 | p = 0.0001, threshold 0.00625: reject |
| `compression` | `beat_f` | final choice 250 is a refused end point; every point fails the `eval` gates and the `plan_eval` tempo gate (one ASAP track goes from 512 beats to 0) | p = 1, not rejected |
| `raw_mid.lag` | `down_f` | underpowered; folds choose 2, 4, 4, 4, 2 (0 of 5 for final choice 3) | p = 1, not rejected |
| `chroma_compression` | `down_f` | no response (under 5 %); folds choose 100, 400, 200, 100, 200 (2 of 5 for final choice 200) | p = 1, not rejected |

`raw_harmonic.lag` grid: lag 1 +0.0224, lag 2 +0.0210, lag 3 +0.0159, lag 5 (refused end point) -0.0430. Pre-registered hard check: `beat_f`, `acc1`, `down_f`, `meter_acc` and bpm of all 838 tracks unchanged for every lag, and the `tempo`, `beats`, `meter`, `sections` of the charts equal on 838 of 838 (None) and 864 of 864 (Some). The P3b dual gate passes. Only one factor passed, so there was no combination step.

## 5. B2: the value and its gates

- `05b108e31` changes one line of `Params::default()`. `compat_v1` and `Params::v1_frozen()` are unchanged (checked by `gates-b.sh`); the 285-D vector uses the `v1_frozen` literal 4.
- 864-dev 285-D vectors equal the `W_A` base byte for byte. `ledger`, `eval_params`, I-compat, I-iso, I-construction and the 285 parity tests pass.
- Speed (`perf_gate.sh`, 3 runs of 5): head against `W_A` 0.992 to 1.012; head against the older base `w0` 0.724 to 0.778. Both are inside the 1.02 limit.
- Memory: 19-track `rss-scan` all green (saving slope 0.02 MB per minute of audio, same answers on all 19). The 38-row RSS table is 0.9882 of the base in sum, but one row, `Beethoven_WoO080` (`chart_decode_none`), is +1,344 kB over the base, above the per-row limit of +max(1 MB, 2 %). The deterministic heap peak of the same track is +1,360 B (34,574,670 to 34,576,030 B; allocation count 18,064 to 18,060). The lead ruled that this single-row figure is noise: the heap peak is deterministic and moved by 1,360 B, so the code did not add memory. It is disclosed here and not hidden.

## 6. B3: the one 888-test run on `W_B`

Build: `eval`, `plan_eval`, `note_eval`, `live_eval` and `dump_semantic_tone` with `--features final-test-confirm` (never `--all-features`); the commit that holds the scripts differs from `W_B` in no `src/` file. The Wave A A4 run (`FROZEN_HEAD_2`, `src` equal to `W_A`) is the baseline for Lines 1 and 2, 285-D and note rows. It had no `live_eval` run, so that one baseline was made with a `live_eval` built from `W_A` in a temporary worktree (removed after the build).

sha256 of the `W_B` binaries:

| binary | sha256 |
|---|---|
| `eval` | `94aec76799c8fbc69b36fcafa7c400630f2c29231497a2506559f5e06a910fae` |
| `plan_eval` | `795584c0330f6fb8d3b1c29d0338dff82751d4e7f86dc8143c5075bd942af212` |
| `note_eval` | `587bcaf86fca02318216b18c1f566f63b8fb768fe120fd0ccf531104417b20cf` |
| `live_eval` | `6e14ee427dcbce457a73fd7423292bf409ab21d5fdc7dafb5a76b6d73bab5a2e` |
| `dump_semantic_tone` | `ddd08ba16d702131c7632b9b80c54f2db5c90c1c7283e144d71a691b254ac44f` |
| `live_eval` of `W_A` (base only) | `968c35eaa93854a2e82f5ba5a13510049a9552b65435ba87d9e2c651f2528aad` |

### 6.1 The seven checks

| # | check | result |
|---|---|---|
| 1 | Baseline | A4 None and Some runs by path; only the `live_eval` base was added (see above) |
| 2 | Lines 1 and 2 (`eval compare`, `verify_test_b.py`, 2000 draws) | `eval compare` L1 and L2: `RESULT: PASS`. Every metric lo95 above -0.01 and every ECE hi95 below +0.01 (table 6.2). |
| 2 | Zero change on 888 tracks | `beat_f`, `tempo_acc1`, `tempo_acc2`, `down_f`, `meter`, `meter_conf`, `bpm`, `n_beats`, `tempo_conf`, `ece_bins`: 0 of 888 rows differ. `tempo`, `beats`, `meter`, `sections` of the charts: 0 of 888 differ (None and Some). `bpm`: 0. |
| 3 | Line 3 (Wave B None to Wave B Some) | raw `eval compare`: `RESULT: FAIL (1 failures)`, the one Rumba track `Media-103911.wav`. `adjudicate_l3.py`: **PASS (one disclosed exception)**. Rumba retention low 0.3305 (P3b 0.3305), mid 0.5116, high 0.6739, total 0.4560 (P3b 0.4560). No other drum-tagged track is below 50 %. |
| 4 | `plan_eval compare` L1, L2, L3 | exit 0; 888 paired; 0 missing; 0 tracks fail the tempo gate |
| 5 | 285-D, `dump_semantic_tone --mode features --split test` | `FEATURES EQUAL: 888/888`; `cmp` against the A4 file: 0 differences |
| 6 | SMD `note_eval` | chart F: see 6.2. Live (6 settings, 150 rows): 0 rows differ from the A4 run (see 6.3). |
| 7 | `live_eval --events --fields`, 10 tracks x 8 settings | `80 rows, 0 differ`, `RESULT: PASS` (all 20 fields) |

### 6.2 Non-inferiority and gain (new minus base; 95 % group bootstrap, seed 5150000)

| metric | L1 None point [lo95, hi95] | L2 Some point [lo95, hi95] | L3 Some vs None point [lo95, hi95] |
|---|---|---|---|
| `beat_f` | +0.0000 [+0.0000, +0.0000] | +0.0000 [+0.0000, +0.0000] | +0.0000 [+0.0000, +0.0000] |
| `acc1`, `acc2`, `down_f`, `meter_acc` | all +0.0000 [+0.0000, +0.0000] | same | same |
| beat ECE, meter ECE | +0.0000 (hi95 +0.0000) | same | same |
| **`onset_f_harmonic`** (25 SMD) | 0.7773 to 0.8003: **+0.0231 [+0.0194, +0.0274]** | 0.8338 to 0.8490: **+0.0152 [+0.0127, +0.0181]** | +0.0487 [+0.0325, +0.0683] |
| chart note F (50 ms, 25 SMD) | 0.7327 to 0.7638: **+0.0311 [+0.0238, +0.0390]** | 0.7806 to 0.7957: **+0.0152 [+0.0115, +0.0189]** | +0.0320 [+0.0229, +0.0433] |
| live note F (6 settings) | 0.2014 to 0.2014: +0.0000 | same | not scored |

Everything passes. The gain on `onset_f_harmonic` is real on the test split: both intervals are above 0. The chart note F, which was a non-inferiority guard (delta 0.01), rises on both lines.

### 6.3 One tool fault, found and fixed before the report (disclosed)

The first `verify_test_b.py` result (`verify_test.first-run.md`, kept next to the final one) printed `Zero-change check: FAIL` on Lines 1 and 2: 120 of 150 live note rows differed from A4. The cause is a comparator fault, not a result: a `note_eval` row carries the `fold` label of the folds file. The P5 `smd_test_folds.json` (used in A4) has one fold; the file made in B3 has five (the design asks for five), so 20 of 25 tracks changed label. With the `fold` key left out the live rows differ in 0 of 150 (checked by hand on the raw files first, then by the script). Only `verify_test_b.py` changed (the `note_raw` function). No `*/src/` file changed, no run was repeated, and the verify and adjudication steps were run again on the same files (`verify-test-rerun-after-fold-label-fix` in the status file). `live_note_f` was +0.0000 in the first output too.

### 6.4 SMD folds

`smd_test_folds.json` is made by `b3-confirm.sh` in `$WB_B3_DIR` and is not in the repository: the 25 SMD test tracks of `split.json`, 25 groups, folds of 5, groups in sorted order, round robin. sha256 `ae10f2698689ed31c7f178f37f0a281ad7b477dcb73153c24feaa2419769d952`. It names the same 25 tracks as the P5 file (sha256 `015db3ed305a2bc269705bfb1983aeff5502d924c6a8432a1817163b33ce3f0e`, one fold); the check is in the status file (`folds-same-tracks-as-p5 rc=0`).

## 7. Ledger

`C (policy-frozen)` 89 to 88, `D (fit)` 18 to 19: `raw_harmonic.lag`, test `wave_b_default_raw_harmonic_is_the_fit_and_v1_frozen_is_unchanged`, anchor `P5-PARAMS.md#wave-b-raw_harmonic`. `none` stays 71 (119 in total). `compression`, `raw_mid.lag` and `chroma_compression` keep their label `C (policy-frozen)`: swept, blocked or not significant. No row was relabelled to reach a count.

## 8. Open items

- **Hand test.** `raw_harmonic.lag` changes the notes of the chart (rate of the harmonic stream, `lead_switches_per_min` on 325 of 888 tracks, note density). Beats, tempo, meter and sections do not change. The owner must try a development build by hand; a screenshot is no proof here.
- The test split has now been read five times in this PR line (P3b, Phase 5, the two Wave A runs, and this run). Any new look needs the owner's approval first.
- A joint path (one scan feeding both the chart and the 285-D vector) would have to fork after the harmonic mask, because compat keeps lag 4 (`wave-b-design.md` section 3.3).
