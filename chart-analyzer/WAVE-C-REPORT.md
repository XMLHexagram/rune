# Wave C report (TASK-4.39)

Wave C starts at `b35c79c93` (C0; its analysis is Wave B's `6c22f7570`) and ends here. Its goal was to
take the `none` rows of the two ledgers (`chart-analyzer/PARAMS.md`, `visualizer/PARAMS.md`) down by
evidence, and to say honestly what has no evidence. Nothing in this report was tuned on the 888-test
split or on the aux-holdout.

Raw files of the two frozen runs are in the work directory of the project, in the folders
`wave-c3-test/` (first run) and `wave-c3-test-v2/` (run after the rollback). Paths in this report are
names of those folders; no absolute path is in the repository.

## 1. Result in one table

| | start (C0) | end (C3-3) | change |
|---|---|---|---|
| `none` rows, chart-analyzer (CA) | 71 | **58** | -13 |
| `none` rows, visualizer in scope (VZ) | 36 (35 + the C0 row `live feel band`) | **25** | -11 |
| `none` rows, visualizer out of scope (VZ-out, the live tracker) | 13 | **6** | -7 |
| all `none` rows | 120 (119 of the design + 1) | **89** | -31 |

Frozen final check (design section 5.5), one run each, nothing re-tuned:

| check | first run, `3d58a0d6a` | after the rollback of C2b's S4, `427331690` |
|---|---|---|
| `eval compare` L1 (Wave B None to Wave C None) | **FAIL**, 11 cell rules | **PASS**, 0 rules |
| L2 (Wave B Some to Wave C Some) | **FAIL**, 11 | **PASS** |
| L1A, L2A (the same against Wave A) | **FAIL**, 11 each | **PASS** |
| L3 (Wave C None to Some) and the four Rumba checks | PASS (one disclosed exception) | PASS (one disclosed exception) |
| 285-D `compat_v1`, 888 tracks | 888/888 bytes equal | 888/888 bytes equal |
| aux-holdout against `b35c79c93` | **FAIL**, 7 of 30 | **PASS**, 30 of 30 scores ok |
| `verify_test`: beat F, acc1, acc2, `down_f`, `meter_acc`, ECE, `onset_f_harmonic`, `live_note_f` | `meter_acc`, `meter_ece` FAIL | all PASS |
| `verify_test`: `chart_note_f` (SMD, 25 tracks) | FAIL (-0.1910) | **FAIL (-0.1912)**, disclosed in 6.4 |

Section 6 gives the tables. The one line that does not pass in the end is `chart_note_f`.

## 2. Commits

| step | commit | what |
|---|---|---|
| C0 | `b35c79c93` | aux corpus tooling, `WAVE_C` table, rules W-C1 to W-C5, `NONE_CEILING` |
| C1a | `960119f3c` | four analyzer rows and one visualizer row, bytes identical |
| C1b | `0ca2ec1ba`, `70a1ac3f4`, `96f02f84a` | live clock, tempo share, lock edge, level distribution (pre-registered) |
| C1c | `c0ae77750`, `43120a3da`, `7088a83d4`, `5cbd1de8c` | loudness framework (S1); the decoupling of `back::onset_strength` first |
| C1d | `692a43a1b` | normalisation from annotations |
| C1e | `9c55586bd`, `e82f2efed` | the live tracker takes the chart analyzer's frame |
| C2a | `5c0181381` | beat strength as a probability of sound (`strength_full`, `strength_slope`) |
| C2b | `bb167a8bf`, `fe3b10b3c`, `657c03cc4` | S4 conditional-logit meter: **rolled back at C3-2** |
| C2c | `4140cc9f6`, `bff46b2e1` | tempo and feel rows swept; none moves |
| C2d | `1c5827489`, `ddf3c5b99`, `41e254218` | flash limiter (C2d-0); melody-note and level fit (C2d-1) |
| C2e | `4521d48c4`, `bbebc9b19` | live integrated loudness, drum-onset fit (none accepted) |
| C2f | `fc28e3fa7`, `62c7bc4d5` | section and phrase fit on the Slakh constructed proxy |
| C2h | `ca4fdea62` | clock recorder, scripted fit of `CLOCK_PULL` (row stays `none`) |
| CP6 | `be9adddd6`, `1985d88bb` | gates and R1 fixes |
| C3-0 | `3d58a0d6a` | **FROZEN_HEAD**: W-C3 is final; `live feel band` closes as `none` |
| C3-1 | `fd9a41b84` | the confirmation script and its checks (tools only) |
| C3-2 | `427331690` | **FROZEN_HEAD_2**: rollback of C2b's S4 |
| C3-3 | this commit | this report; no change under any `src/` |

The commits keep the order of the design (S1 before S2, S3 and S4 before S5 and S6, and so on).

## 3. C3-0: the ledger closed before the first run

`WAVE_C_FINAL` is `true` in both `tests/ledger.rs`. W-C3 (a `Mirror` target is not `none` at C3) was
not relaxed. One row failed it: `live feel band` (`scene/audio.rs:150`), a row missed before Wave C and
registered at C0 as `C (mirror: Params::feel_band)`, on the expectation that C2c would move
`Params::feel_band` out of `none`. C2c refused the one candidate that would have made it a
derivation, `(0.5, 10.0)`, so `Params::feel_band` stays `none (underpowered)`, and the row is now
`none (no truth: feel; mirrors Params::feel_band, which stayed none in C2c)`
(`visualizer/P5-PARAMS.md#wc-c3`). `NONE_START_VZ` is 36, `NONE_CEILING_VZ` is 25 and `36 - 11 = 25`
holds. `FROZEN_NONE` is history and was not edited (the row is listed in a separate
`C0_ADDED_NONE_INLINE`); the test `the_live_feel_band_is_the_analyzers_feel_band` stays. No other
mirror points to a `none` row (both ledgers pass with the flag on).

## 4. The first frozen run and the rollback of C2b's S4

The run on `3d58a0d6a` stopped at the first failing compare (`wave-c3-test/`); the lead then asked for
the remaining read-only steps to be run on the same tree, to have all facts before one decision. They
were run without any change to code or parameter. The failures:

- 888-test, Wave B to Wave C, prior None (`verify_test.md`): `meter_ece` 0.2589 to 0.3132
  (+0.0543 [+0.0271, +0.0882]); `meter_acc` on 333 ballroom tracks -0.0007 [-0.0131, +0.0100];
  `eval compare` L1, L2, L1A and L2A, 11 cell rules each (`down_f` of Tango, Waltz, blues, country,
  disco, metal, reggae; the ECE of Waltz; beat F, `cmlt` and `info_gain` of country).
  The charts that changed: `tempo` 3, `beats` 826, `meter` 809, `sections` 86; `plan_structure`
  also failed (the grid beats of 3 tracks changed).
- aux-holdout against `b35c79c93`: `groove/meter_ok` -0.0110 [-0.0256, -0.0040] (the whole interval
  is negative), `groove/meter_brier` and `meter_logloss`, `guitarset/acc1`, `meter_ok` and
  `meter_logloss`, `slakh2100/meter_brier`: 7 lower bounds beyond -0.01. Every drum and note score was
  +0.0000 [+0.0000, +0.0000].

All of these sit in the three parts of C2b's S4: `downbeat_weights` as a conditional-logit fit, the
`ln` of the meter prior in the score, and the meter's confidence as the joint posterior P(top) with
`meter_margin` deleted. Per section 5.5 of the design the upgrade is rolled back as one unit, and no
parameter was tuned. The rollback (C3-2, `427331690`):

- `downbeat_weights` is `[1.0, 0.7, -0.7, 0.3]`, `meter_margin` is `0.6`, the score is
  `sum * prior`, the confidence is the clamped score margin (`back.rs`, `meter.rs`, `params.rs`).
  These are the values of the Wave C start in the code (the brief of the rollback named other numbers;
  the code is the reference).
- Both rows are `none (underpowered)` again: the frozen `P5_MIGRATION` requires the class cell to be
  as it was in the Phase 5c sweep (`P5-PARAMS.md#g10`, `#g11`); the rollback is told in the evidence
  and note columns and in `chart-analyzer/P5-PARAMS.md#wc-c3`. `meter_margin` is a row again (225 rows).
- `NONE_CEILING_CA` 56 to 58 (71 less the 13 rows that left `none`); the two `WaveC` entries are
  removed; the test `the_conditional_logit_meter_was_rolled_back_at_c3_and_its_fit_is_a_record` pins
  the old values and checks that the fit is not applied. The fit stays in
  `tests/data/wave_c2_fits.json` as a record.
- Not rolled back: `strength_full` and `strength_slope` (the 888-test moved no tempo, meter or `down_f`
  field through them: section 6.2), `beat_strength` and its NaN guard, `beat_features`, and every
  other Wave C change.
- The `params.rs` doc lines were folded so that the line numbers cited by the ledger rows that carry
  repository paths are the ones of the start.

## 5. The `none` ratchet and the rows

### 5.1 Ratchet

| step | CA | VZ | VZ-out | all |
|---|---|---|---|---|
| start (C0) | 71 | 36 (35 + `live feel band`) | 13 | 120 |
| C1a | 67 | 35 | 13 | 115 |
| C1b (with C1b-2) | 67 | 29 | 13 | 109 |
| C1c | 62 | 27 | 10 | 99 |
| C1d | 60 | 27 | 10 | 97 |
| C1e | 60 | 26 | 7 | 93 |
| C2a | 59 | 26 | 7 | 92 |
| C2b (-2: the S4 rows) | 57 | 26 | 7 | 90 |
| C2c | 57 | 26 | 7 | 90 |
| C2d-1 | 57 | 25 | 7 | 89 |
| C2e | 57 | 25 | 6 | 88 |
| C2f | 56 | 25 | 6 | 87 |
| C3-0 | 56 | 25 | 6 | 87 |
| **C3-2 (C2b rolled back, +2)** | **58** | **25** | **6** | **89** |

The design counted 71 / 35 / 13 = 119. The row `live feel band`, missed before Wave C, makes the
in-scope start 36; it moves nothing, because it is `none` at the end (section 3). The ledger holds
the equation `start - rows that left = ceiling` for each column.

The ceilings are `NONE_CEILING_CA` 58, `NONE_CEILING_VZ` 25, `NONE_CEILING_VZ_OUT` 6, each held by an
equation against the number of `none` rows of the text and the rows of the `WAVE_C` table.

### 5.2 Rows that left `none`, were deleted or were added

Analyzer (`chart-analyzer/tests/ledger.rs`, `WAVE_C`, 16 rows):

| row | what |
|---|---|
| `Params::min_kernel`, `min_section_units`, `tempo lag window`, `pick minimum average window` | C, derivation (C1a, bytes identical) |
| `Params::phrase_min_loudness`, `silence`, `lead_sound` | deleted: what is sound is the Tech 3342 gate (C1c) |
| `Params::share_power`, `HCDF silence guard` | C (sone exponent log10 2; guard) |
| `MOMENTARY_S` (A), `S_WEIGHTING_S` (C) | new rows (C1c) |
| `Params::seconds_per_section`, `half_second` | D (normalisation) (C1d) |
| `Params::strength_full` | D (fit), and `strength_slope` as a new D (fit) row (C2a) |
| `Params::phrase_unit` | D (constructed proxy), a plateau, value kept (C2f) |

Visualizer (27 rows; in scope and out of scope together): deleted `onset event strength`, `TEMPO_STEP`,
`TEMPO_EXACT`, `CLOCK_ARRIVED`, `LEVEL_BINS`, `SILENT_SPAN`, `AUDIBLE_FULL`, `FLUX_FLOOR`,
`SILENT_POWER`, `ENERGY_LONG_SECONDS`; moved `LOCK_BEATS`, `MAX_WALL_DT`, `FLUX_LAG`, `COMPRESSION`,
`LEVEL_RELEASE`; mirrors `ENERGY_SHORT_SECONDS`, `HOPS_PER_SECOND`, `FEEL_RATE`; new rows
`TEMPO_JND`, `LEVELS`, `LEVEL_RESCALE`, `BLOCK_OVERLAP`, `BINS`, `BIN_LU`, `FLASH_WINDOW`,
`FLASH_COUNT`, `INTEGRATED_GATE_LU`. `live feel band` is not in the table (section 3).

### 5.3 Rows still `none`, by reason

Chart-analyzer, 58 rows:

| reason in the label | rows | what would lift them |
|---|---|---|
| no response | 13 | nothing: the factor does not move the score on any data we have |
| underpowered | 12 (includes `downbeat_weights`, `meter_margin`) | more annotated data or a larger effect |
| no truth: sections | 10 | licensed structure annotations (R4) or R5's constructed proxy |
| no truth: lead stream | 10 | R4: a licensed definition of the lead stream; the constructed formula was refused (R5) |
| no truth: drum onsets | 7 | R4 (drum data under a licence); R3's synthetic drums did not lift them |
| no truth: silence | 3 | a listening test |
| swept, unstable | 3 | not liftable without a new protocol (one row failed the hard drum-beatless gate) |

Visualizer (31 rows: 25 in scope, 6 out of scope):

| reason in the label | rows | what would lift them |
|---|---|---|
| no truth: live onsets | 9 | R4 and the owner's hand test of the live drum display |
| no truth: clock control | 4 | a recording of the engine (R8 for the display easing) |
| no truth: lift/energy | 4 | an owner decision (R9: `IMPACT_*`) |
| swept, unstable (five rows of the L4 fit) | 5 | above the 3-field cap, kept by the lead's decision |
| diagnosed, not tuned: feel to tempo | 3 | R10 (`prior_bpm`) and the analyzer's `feel_band` |
| no truth: live feel | 2 | as above |
| no truth: lead stream, lock, and `live feel band` | 3 | R4; R8; `feel_band` |
| underpowered | 1 | more data |

## 6. The frozen checks

### 6.1 Protocol

`wave-c3-test/` (first run) and `wave-c3-test-v2/` (after the rollback) each hold the status of the
steps, the binaries' SHA-256 (`bin-sha256.txt`), the raw `eval`, `plan_eval`, `note_eval` and
`live_eval` outputs and the compares. The binaries are built with the one cargo feature that opens the test splits and never with the
all-features switch; the script takes the feature from the environment (`WC_FEATURE`), and no file of
the repository holds the build command with it. (The committed script was changed in this commit only to read the feature from the environment;
the runs used the same command with the feature written in the script.) The 888 tracks of
`split.json` are read once per prior and run; the aux-holdout is the 905-track holdout of
`aux-split.json`. The base of the aux-holdout is the Wave C start `b35c79c93` (its analysis is Wave
B's), built once with the feature. Tools: `chart-analyzer/tools/wave-c/c3-confirm.sh`,
`verify_test_c.py`, `aux_compare.py`, `plan_structure.py`; the run was restarted after station memory
kills, skipping the steps that had ended with `rc=0` (the status files show it).

Binary SHA-256 of the second run: `eval` `f1180bd6…`, `plan_eval` `9ef29dff…`, `note_eval`
`128ebc71…`, `live_eval` `b6717b11…`, `dump_semantic_tone` `a93a540a…`, `aux_eval` `39400c05…`; the
`aux_eval` of `b35c79c93` `146013a9…`.

### 6.2 888-test, second run (`427331690`)

Differences are new minus base, 95 % group bootstrap (seed 5150000, 2000 draws); a metric needs a
lower bound above -0.01, an ECE difference an upper bound below +0.01.

| metric | L1 base | L1 new | point | lo95 | hi95 | |
|---|---|---|---|---|---|---|
| beat F | 0.7382 | 0.7382 | +0.0000 | +0.0000 | +0.0000 | PASS |
| acc1 | 0.6434 | 0.6434 | +0.0000 | +0.0000 | +0.0000 | PASS |
| acc2 | 0.8894 | 0.8894 | +0.0000 | +0.0000 | +0.0000 | PASS |
| `down_f` | 0.4959 | 0.4959 | +0.0000 | +0.0000 | +0.0000 | PASS |
| `meter_acc` (333) | 0.8799 | 0.8799 | +0.0000 | +0.0000 | +0.0000 | PASS |
| beat ECE | 0.2124 | 0.2124 | +0.0000 | +0.0000 | +0.0000 | PASS |
| meter ECE | 0.2589 | 0.2589 | +0.0000 | +0.0000 | +0.0000 | PASS |
| `onset_f_harmonic` (SMD) | 0.8003 | 0.8003 | +0.0000 | +0.0000 | +0.0000 | PASS |
| `chart_note_f` (SMD) | 0.7638 | 0.5726 | -0.1912 | -0.2338 | -0.1514 | **FAIL** |
| `live_note_f` (SMD) | 0.2014 | 0.2066 | +0.0052 | +0.0032 | +0.0073 | PASS |

L2 (Some) is the same on every row except `chart_note_f` 0.7957 to 0.5840 (-0.2118
[-0.2548, -0.1739]). Against Wave A (L1A, L2A) `onset_f_harmonic` rises by +0.0231 [+0.0195,
+0.0275] (0.7773 to 0.8003) and +0.0152 [+0.0127, +0.0182] (0.8338 to 0.8490) from Wave B's
`raw_harmonic.lag` change, while `chart_note_f` is -0.1601 and -0.1966; all other rows are the
same. No track changed tempo class; of the 888 charts `tempo` 0, `meter` 0, `beats` 826 (the
strength of each beat is a probability now), `sections` 54 changed. Tempo flips: 0 and 0 on acc1 and
acc2.

`eval compare` (cell rules): L1, L2, L1A, L2A `RESULT: PASS`. L3 has one FAIL line, the drum-cell
retention of `Media-103911.wav`; the adjudication (`adjudicate_l3.py`) gives PASS (one disclosed
exception): low, mid, high and total retention 0.3305 / 0.5116 / 0.6739 / 0.4560, the same as P3b; no
other drum track is under 50 %. L3 on its own: `onset_f_harmonic` +0.0487 [+0.0327, +0.0685],
`chart_note_f` +0.0114 [+0.0072, +0.0169].

285-D `compat_v1`: 888/888 tracks equal bit for bit against Wave B (`features-diff.log`, `cmp` empty).
SMD folds: the same file as Wave B (`cmp`) and the same 25 tracks as P5.

`plan_eval`: 888 paired in each line; the structure check `plan_structure.py --live-moves` passes for
L1, L2, L1A and L2A (the grid beats are unchanged in 888 tracks; hits, strong hits and
`r(intensity)` stay within the `--live-moves` sanity bounds, with hits/min up to +2.92 in
Rumba-Misc and strong/min down to -0.38). The strict tempo gate of `plan_eval compare` lists 707
tracks (max relative tempo diff 0.50–0.66, matching C1cde on dev; the live signals the plan reads
moved by design: C1b's `TEMPO_JND`, the level distribution); it is a report in this run. L3: 0
tracks fail the tempo gate.

`live_eval` on 10 tracks and 8 settings (80 rows): all 80 differ from Wave B's run (the live
tracker, the signals and the notes changed by design: C1b, C1c, C1e, C2d, C2e); this compare is a
report, with no pass rule.

### 6.3 aux-holdout, second run (`aux/compare.md`)

All 30 pairs are `ok` with +0.0000 [+0.0000, +0.0000]: the analysis of the head and of `b35c79c93`
is identical on the aux-holdout, because the rolled-back S4 was the only analyzer change that moved a
score there.

| dataset | tracks | scores compared |
|---|---|---|
| groove | 272 | acc1, acc2, beat F, `meter_ok`, Brier, log loss, drum F (kick, snare, hat, union) |
| guitarset | 120 | acc1, acc2, beat F, `meter_ok`, Brier, log loss, note F (harmonic, union) |
| slakh2100 | 513 | all of the above (508 with a meter truth) |

### 6.4 The line that did not pass: `chart_note_f`

`chart_note_f` (the SMD chart note F at 50 ms) falls from 0.7638 to 0.5726 on the 25 test tracks. It
was the same in the first run (-0.1910), so it does not come from the rollback. The reading of the
lead: it is the effect of C2d-0, the pre-registered signal-layer flash limiter (at most 3 flashing
cues, impacts and notes in any 1 s of wall time, WCAG 2.2 SC 2.3.1), on solo piano, which plays 5 to
10 notes per second; `onset_f_harmonic` of the same tracks does not move, and `live_note_f` rises. I
did not run an experiment on the test split to check that reading (that would be to select on it); it
is stated here as the lead's attribution, not as a measured fact. This line does not pass the
non-inferiority rule and stays open for the owner: either the limiter is accepted as a safety choice
(the design says a pixel-level test is a separate task) or its scope is reduced for notes.

## 7. Approvals and decisions

Approved exceptions (CP1 to CP7): R1 (tempo rows judged by truth non-inferiority, stratified), R2
(at most 8 coefficients, convex MLE, literal constants), R3 (synthetic drums and notes only for
offline evaluation, with the real-recording control), R5 (constructed proxy for S7 only, tagged
`constructed proxy`; S8's formula refused), R7 (chart bytes may change, judged by truth), R12 (rules
W-C1 to W-C5 and the ratchet). The rule W-C3 was held strictly (section 3). The C2b dev compare had
3 cell rules failing at the margin (`Quickstep`, `jazz`, `metal`), accepted at CP4; the final check
found that S4 does not hold, so the acceptance is void.

CP7 waivers recorded for owner sign-off alongside `chart_note_f` (6.4):
- **W2 (post-rollback verification run)**: section 5.5 calls for one frozen test run; after the
  first frozen run (`3d58a0d6a`) caught S4 failing on 888-test and aux-holdout, S4 was rolled back
  to its exact pre-Wave-C values with zero test-driven tuning and a second verification run
  (`427331690`) confirmed the rollback cleared all 11 L1 cell failures and all 7 aux-holdout failures
  (no further rollback or tuning followed v2).
- **W3 (ratchet reconciliation with section 5.5 rollback and W-C3)**: section 7.3 states the
  ratchet ceiling only moves down, whereas section 5.5 mandates reverting failed upgrades (`CA`
  `56 -> 58` for S4 rollback) and W-C3 mandates closing `live feel band` as `none` (`VZ` start
  `35 -> 36`, ceiling `24 -> 25`); both equations remain exact and `FROZEN_NONE` is untouched.
- **Note on `c3-confirm.sh`**: the committed script stops on the first non-zero check other than
  L3, so the second run continued past `verify_test`'s expected `chart_note_f` line to collect
  `adjudicate-l3` and `aux-holdout` without altering any pass rule.

Decisions that wait for the owner:

| id | question | effect on the rows |
|---|---|---|
| R4 | licence for non-commercial or unclear data (MedleyDB, MDB-Drums, SALAMI-IA, Harmonix, RWC, DEAM) for internal offline calibration | lifts the section, lead stream and live-onset rows |
| R6 | equal costs of a wrong and a missed snap (`min_pulse`, `snap_confidence`) | 2 |
| R8 | the display easing `LOCK_SMOOTH`: allow E, mirror, or leave `none` (recommended) | 1 |
| R9 | `IMPACT_*` as derived events | 3 |
| R10 | `prior_bpm`: the data's centre or the owner's 140 | 1 |
| R11 | buy or excerpt IEC 61672-1:2013, Drake and Botte 1993, Repp 2005, London 2012 and the intensity threshold paper | 6; without them the rows are `C`, not `A` |
| R13 | to know: the licence of the L0 data (SMD is NC; Ballroom and GTZAN-Rhythm annotations carry no licence file) | none |
| new | `chart_note_f` -0.19 on SMD (section 6.4) | none |
| new | whether to retry C2b's S4 with a different design (the data in this report is the reason it failed: meter ECE and `groove/meter_ok`) | 2 (`downbeat_weights`, `meter_margin`) |

## 8. Hygiene

The final head is the commit that holds this report. `FROZEN_HEAD..HEAD` (`3d58a0d6a`) changes `src/`
in `chart-analyzer` only by the rollback (C3-2); `FROZEN_HEAD_2..HEAD` (`427331690`) changes no file
under any `src/`, `examples/` or `tests/`. The ledger tests run with `WAVE_C_FINAL = true`; format
and `clippy -D warnings` (without the all-features switch) are clean; no `Co-Authored-By` or AI attribution,
no absolute path and no `__pycache__` are in the repository.
