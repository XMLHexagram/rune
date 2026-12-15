# P5-REPORT: Phase 5 final report (5f)

TASK-4.39 Phase 5, final freeze. This file is written by `chart-analyzer/tools/p5f/gen_report.py`. The script reads the two `P5_MIGRATION` tables, the two `PARAMS.md` files, the two `P5-PARAMS.md` files and the raw files of the 888-test run, checks each number against the other sources, and stops where they disagree. To check this file: run the script again and compare. Nothing in sections 1 to 5 is typed by hand except the sentences around the numbers.

| item | value |
|---|---|
| Driver head of the 888-test run (this file is written after it) | `8767f6e5a721914d5a3141b880d4e4de6d6b8d73` (`5f-0b`); `eval` was built from `c726241469179e873bcedd1b5cb329205a8567ce` (`5f-0`) |
| Phase 5 production code against `2e4826c7f` (the 5d head) | no change: `git diff 2e4826c7f..HEAD -- chart-analyzer/src visualizer/src database/src native/hub/src` is empty |
| `P5_MIGRATION` rows | 224 (122 `chart-analyzer`, 102 `visualizer`), `pending` 0 |
| 888-test line 1, P5 None against P3b None | `RESULT: PASS` |
| 888-test line 2, P5 Some against P3b Some | `RESULT: PASS` |
| 888-test line 3, P5 Some against P5 None | raw `RESULT: FAIL (1 failures)`; adjudicated: PASS (one disclosed exception) |
| `plan_eval compare` lines 1, 2, 3 | exit 0, no failing track on any line |
| Non-inferiority and ECE checks | all pass (section 5.4) |

## 1. Final classes

Each of the 224 rows that were class `none` at `75f32794a` has one final destination in `P5_MIGRATION`. The counts below are computed from the two tables.

|  | delete | relocate | A | B | C | D (plateau) | E | honest none | total |
|---|---|---|---|---|---|---|---|---|---|
| chart-analyzer | 1 | 2 | 1 | 1 | 36 | 3 | 4 | 74 | 122 |
| visualizer | 27 | 0 | 0 | 0 | 15 | 0 | 10 | 50 | 102 |
| both crates | 28 | 2 | 1 | 1 | 51 | 3 | 14 | 124 | 224 |

`pending` is 0 in both tables, and every row has evidence (a test, an anchor, a commit or a document line, checked by `tests/ledger.rs` and `tests/p5_ledger`).

The 124 rows that stay `none` each give a reason:

| reason | chart-analyzer | visualizer | total |
|---|---|---|---|
| no response | 17 | 0 | 17 |
| no truth: sections | 16 | 0 | 16 |
| no truth: lead stream | 12 | 1 | 13 |
| no truth: live onsets | 0 | 13 | 13 |
| underpowered | 12 | 1 | 13 |
| no truth: drum onsets | 8 | 1 | 9 |
| no truth: silence | 5 | 4 | 9 |
| swept, unstable | 3 | 6 | 9 |
| no truth: clock control | 0 | 8 | 8 |
| no truth: lift/energy | 0 | 8 | 8 |
| diagnosed, not tuned: feel to tempo (O9) | 0 | 3 | 3 |
| no truth: live feel | 0 | 3 | 3 |
| no truth: lock | 0 | 2 | 2 |
| no truth: beat strength | 1 | 0 | 1 |
| all | 74 | 50 | 124 |

Rows with reason `swept, unstable` that carry a longer note in the table are counted under their first words; the note is in the table of section 2.

The final count lines of the two `PARAMS.md` files count every row of those files (the old rows of class A to E too), not only the 224 rows of Phase 5:

| file | count line | rows |
|---|---|---|
| `chart-analyzer/PARAMS.md` | **A 22 / B 15 / C 88 / D 18 / E 10 / none 74** | 227 |
| `visualizer/PARAMS.md` | **A 0 / B 0 / C 47 / D 1 / E 89 / none 37**; out of scope (`rhythm.rs`): **A 0 / B 0 / C 0 / D 0 / E 0 / none 13** | 187 |

They agree with the table: the `none` of `chart-analyzer/PARAMS.md` (74) is the `keep-none` count of that crate, and the `none` of `visualizer/PARAMS.md` (37) plus its out-of-scope `rhythm.rs` rows (13) is 50, the `keep-none` count of that crate.

## 2. The 224 rows

Columns: the stable ID (an inline row also gives the function its literal is in), its crate, its final class, the value of the frozen list, and the evidence pointer. For `delete` the row and its symbol are gone; for `relocate` the symbol is at the path given; for `none` the reason is in brackets. The evidence is `test:` (a `#[test] fn`), `anchor:` (a heading in `P5-PARAMS.md` or `P5-SOURCES.md`), `commit:` or `doc:`.

| # | id | crate | final class | value | evidence |
|---|---|---|---|---|---|
| 1 | `N` | chart-analyzer | A | `1024` | `anchor:P5-SOURCES.md#n` |
| 2 | `HOP` | chart-analyzer | C (contract: compat_v1) | `220` | `test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` |
| 3 | `CN` | chart-analyzer | C (contract: compat_v1) | `4096` | `test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` |
| 4 | `CHOP` | chart-analyzer | C (contract: compat_v1) | `1102` | `test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` |
| 5 | `EPS` | chart-analyzer | C (contract: compat_v1) | `1e-9` | `test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` |
| 6 | `EPS32` | chart-analyzer | C (contract: compat_v1) | `1e-9` | `test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` |
| 7 | `BLOCK` | chart-analyzer | C (structural: block_and_push_change_nothing_bit_for_bit) | `256` | `test:block_and_push_change_nothing_bit_for_bit` |
| 8 | `PUSH` | chart-analyzer | C (structural: block_and_push_change_nothing_bit_for_bit) | `8192` | `test:block_and_push_change_nothing_bit_for_bit` |
| 9 | `TIMBRE_BANDS` | chart-analyzer | C (contract: compat_v1) | `24` | `test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` |
| 10 | `BPM_STEP` | chart-analyzer | relocate (examples/support/pulse.rs) | `1.0` | `doc:examples/support/pulse.rs:26` |
| 11 | `HARMONICS` | chart-analyzer | relocate (examples/support/pulse.rs) | `3` | `doc:examples/support/pulse.rs:29` |
| 12 | `TIMBRE_COEFFS` | chart-analyzer | C (contract: compat_v1) | `12` | `test:the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` |
| 13 | `MAX_CONSECUTIVE_DECODE_ERRORS` | chart-analyzer | C (guard: max_consecutive_decode_errors_guard_bounds) | `16` | `anchor:P5-PARAMS.md#guards` |
| 14 | `SINC_LEN` | chart-analyzer | C (contract: compat_v1) | `256` | `test:the_resampler_filter_is_the_one_of_the_frozen_features` |
| 15 | `OVERSAMPLING` | chart-analyzer | C (contract: compat_v1) | `256` | `test:the_resampler_filter_is_the_one_of_the_frozen_features` |
| 16 | `CHUNK` | chart-analyzer | C (contract: compat_v1) | `4096` | `test:chunk_is_not_structural_it_moves_the_bits_of_a_rate_that_is_not_a_whole_ratio` |
| 17 | `MIN_SAMPLE_RATE` | chart-analyzer | C (guard: min_sample_rate_guard_bounds) | `1000` | `anchor:P5-PARAMS.md#guards` |
| 18 | `MAX_SAMPLE_MAGNITUDE` | chart-analyzer | C (guard: max_sample_magnitude_guard_bounds) | `1.0e12` | `anchor:P5-PARAMS.md#guards` |
| 19 | `HELD` | chart-analyzer | C (contract: compat_v1) | `2 * CHUNK` | `test:held_alone_changes_no_sample_bit_for_bit` |
| 20 | `MIN_SECONDS` | chart-analyzer | delete | `6.0` | `test:no_row_is_class_none_that_was_not_class_none_with_that_value_at_75f32794a` |
| 21 | `Params::median_size` | chart-analyzer | C (policy-frozen: v1_frozen) | `17` | `test:policy_frozen_fields_equal_v1_frozen` |
| 22 | `Params::median_bins` | chart-analyzer | C (policy-frozen: v1_frozen) | `17` | `test:policy_frozen_fields_equal_v1_frozen` |
| 23 | `Params::compression` | chart-analyzer | C (policy-frozen: v1_frozen) | `1000.0` | `test:policy_frozen_fields_equal_v1_frozen` |
| 24 | `Params::chroma_range` | chart-analyzer | C (policy-frozen: v1_frozen) | `(80.0, 5000.0)` | `test:policy_frozen_fields_equal_v1_frozen` |
| 25 | `Params::chroma_compression` | chart-analyzer | C (policy-frozen: v1_frozen) | `100.0` | `test:policy_frozen_fields_equal_v1_frozen` |
| 26 | `Params::timbre_range` | chart-analyzer | C (policy-frozen: v1_frozen) | `(60.0, 10000.0)` | `test:policy_frozen_fields_equal_v1_frozen` |
| 27 | `Params::timbre_floor` | chart-analyzer | C (policy-frozen: v1_frozen) | `1e-8` | `test:policy_frozen_fields_equal_v1_frozen` |
| 28 | `Params::loud_floor` | chart-analyzer | C (policy-frozen: v1_frozen) | `1e-10` | `test:policy_frozen_fields_equal_v1_frozen` |
| 29 | `Params::raw_low` | chart-analyzer | C (policy-frozen: v1_frozen) | `FluxBand { lo: 30.0, hi: 160.0, lag: 2 }` | `test:policy_frozen_fields_equal_v1_frozen` |
| 30 | `Params::raw_mid` | chart-analyzer | C (policy-frozen: v1_frozen) | `FluxBand { lo: 160.0, hi: 4000.0, lag: 2 }` | `test:policy_frozen_fields_equal_v1_frozen` |
| 31 | `Params::raw_high` | chart-analyzer | C (policy-frozen: v1_frozen) | `FluxBand { lo: 5000.0, hi: 11000.0, lag: 2 }` | `test:policy_frozen_fields_equal_v1_frozen` |
| 32 | `Params::raw_harmonic` | chart-analyzer | C (policy-frozen: v1_frozen) | `FluxBand { lo: 250.0, hi: 5000.0, lag: 4 }` | `test:policy_frozen_fields_equal_v1_frozen` |
| 33 | `Params::band_low` | chart-analyzer | C (policy-frozen: v1_frozen) | `FluxBand { lo: 30.0, hi: 160.0, lag: 2 }` | `test:policy_frozen_fields_equal_v1_frozen` |
| 34 | `Params::band_mid` | chart-analyzer | C (policy-frozen: v1_frozen) | `FluxBand { lo: 160.0, hi: 4000.0, lag: 2 }` | `test:policy_frozen_fields_equal_v1_frozen` |
| 35 | `Params::band_high` | chart-analyzer | C (policy-frozen: v1_frozen) | `FluxBand { lo: 5000.0, hi: 11000.0, lag: 2 }` | `test:policy_frozen_fields_equal_v1_frozen` |
| 36 | `Params::flux_max_size` | chart-analyzer | C (policy-frozen: v1_frozen) | `3` | `test:policy_frozen_fields_equal_v1_frozen` |
| 37 | `Params::energy_low_end` | chart-analyzer | C (policy-frozen: v1_frozen) | `160.0` | `test:policy_frozen_fields_equal_v1_frozen` |
| 38 | `Params::energy_mid_end` | chart-analyzer | C (policy-frozen: v1_frozen) | `4000.0` | `test:policy_frozen_fields_equal_v1_frozen` |
| 39 | `Params::energy_high_start` | chart-analyzer | C (policy-frozen: v1_frozen) | `5000.0` | `test:policy_frozen_fields_equal_v1_frozen` |
| 40 | `Params::odf_sigma` | chart-analyzer | none (no truth: drum onsets) | `1.0` | `anchor:P5-PARAMS.md#residual` |
| 41 | `Params::scale_percentile` | chart-analyzer | none (no truth: drum onsets) | `98.0` | `anchor:P5-PARAMS.md#residual` |
| 42 | `Params::odf_ceiling` | chart-analyzer | none (no truth: drum onsets) | `1.5` | `anchor:P5-PARAMS.md#residual` |
| 43 | `Params::local_seconds` | chart-analyzer | none (underpowered) | `3.0` | `anchor:P5-PARAMS.md#g1` |
| 44 | `Params::local_floor` | chart-analyzer | none (no response) | `0.1` | `anchor:P5-PARAMS.md#g1` |
| 45 | `Params::clarity_from` | chart-analyzer | none (underpowered) | `0.1` | `anchor:P5-PARAMS.md#g8` |
| 46 | `Params::clarity_range` | chart-analyzer | none (underpowered) | `0.25` | `anchor:P5-PARAMS.md#g8` |
| 47 | `Params::min_pulse` | chart-analyzer | none (swept, unstable: OOF Youden threshold 0.95 in 5/5 folds rejected by the hard drum-beatless gate, 56 drum-tagged tracks drop to beatless) | `0.3` | `anchor:P5-PARAMS.md#g9` |
| 48 | `Params::pulse_percentile` | chart-analyzer | none (underpowered) | `75.0` | `anchor:P5-PARAMS.md#g9` |
| 49 | `Params::skipped_beat` | chart-analyzer | none (no response) | `1.5` | `anchor:P5-PARAMS.md#g7` |
| 50 | `Params::half_beat_span` | chart-analyzer | none (swept, unstable) | `16` | `anchor:P5-PARAMS.md#g7` |
| 51 | `Params::half_beat_min` | chart-analyzer | none (no response) | `8` | `anchor:P5-PARAMS.md#g7` |
| 52 | `Params::bpm_span` | chart-analyzer | none (no response) | `16` | `anchor:P5-PARAMS.md#g5` |
| 53 | `Params::near_frames` | chart-analyzer | D (plateau) | `3` | `anchor:P5-PARAMS.md#g7` |
| 54 | `Params::meter_min_beats` | chart-analyzer | none (no response) | `16` | `anchor:P5-PARAMS.md#g10` |
| 55 | `Params::meters` | chart-analyzer | none (underpowered) | `[(4, 1.0), (3, 0.8)]` | `anchor:P5-PARAMS.md#g10` |
| 56 | `Params::downbeat_weights` | chart-analyzer | none (underpowered) | `[1.0, 0.7, -0.7, 0.3]` | `anchor:P5-PARAMS.md#g10` |
| 57 | `Params::meter_margin` | chart-analyzer | none (underpowered) | `0.6` | `anchor:P5-PARAMS.md#g11` |
| 58 | `Params::strength_full` | chart-analyzer | none (no truth: beat strength) | `3.0` | `anchor:P5-PARAMS.md#residual` |
| 59 | `Params::percussive_sigma` | chart-analyzer | E (pending hand test) | `0.1` | `anchor:P5-PARAMS.md#e-trace` |
| 60 | `Params::bright_low_percentile` | chart-analyzer | E (pending hand test) | `5.0` | `anchor:P5-PARAMS.md#e-trace` |
| 61 | `Params::bright_high_percentile` | chart-analyzer | E (pending hand test) | `95.0` | `anchor:P5-PARAMS.md#e-trace` |
| 62 | `Params::bright_sound` | chart-analyzer | E (pending hand test) | `0.1` | `anchor:P5-PARAMS.md#e-trace` |
| 63 | `Params::loud_top_percentile` | chart-analyzer | none (no truth: silence) | `99.0` | `anchor:P5-PARAMS.md#residual` |
| 64 | `Params::loud_floor_percentile` | chart-analyzer | none (no truth: silence) | `5.0` | `anchor:P5-PARAMS.md#residual` |
| 65 | `Params::loud_range_db` | chart-analyzer | none (no truth: silence) | `40.0` | `anchor:P5-PARAMS.md#residual` |
| 66 | `Params::multiples` | chart-analyzer | none (underpowered) | `[(0.5, 0.5), (1.0, 1.0), (2.0, 1.0), (3.0, 1.0), (4.0, 1.0)]` | `anchor:P5-PARAMS.md#g5` |
| 67 | `Params::min_bpm` | chart-analyzer | none (no response) | `50.0` | `anchor:P5-PARAMS.md#g2` |
| 68 | `Params::max_bpm` | chart-analyzer | none (no response) | `220.0` | `anchor:P5-PARAMS.md#g2` |
| 69 | `Params::prior_bpm` | chart-analyzer | none (underpowered) | `140.0` | `anchor:P5-PARAMS.md#g3` |
| 70 | `Params::tempo_win` | chart-analyzer | none (underpowered) | `8.0` | `anchor:P5-PARAMS.md#g4` |
| 71 | `Params::tempo_step` | chart-analyzer | none (no response) | `1.0` | `anchor:P5-PARAMS.md#g4` |
| 72 | `Params::feel_win` | chart-analyzer | none (no response) | `8.0` | `anchor:P5-PARAMS.md#g6` |
| 73 | `Params::feel_step` | chart-analyzer | none (no response) | `2.0` | `anchor:P5-PARAMS.md#g6` |
| 74 | `Params::feel_band` | chart-analyzer | none (underpowered) | `(0.5, 12.0)` | `anchor:P5-PARAMS.md#g6` |
| 75 | `Params::feel_fast` | chart-analyzer | none (underpowered) | `5.8` | `anchor:P5-PARAMS.md#g3` |
| 76 | `Params::fast_below` | chart-analyzer | none (no response) | `108.0` | `anchor:P5-PARAMS.md#g3` |
| 77 | `Params::double_tolerance` | chart-analyzer | none (no response) | `0.1` | `anchor:P5-PARAMS.md#g5` |
| 78 | `Params::tempo_change` | chart-analyzer | none (no response) | `30.0` | `anchor:P5-PARAMS.md#g5` |
| 79 | `Params::anchor_width` | chart-analyzer | none (no response) | `0.75` | `anchor:P5-PARAMS.md#g5` |
| 80 | `Params::evidence_floor` | chart-analyzer | none (no response) | `0.001` | `anchor:P5-PARAMS.md#g5` |
| 81 | `Params::beat_tightness` | chart-analyzer | none (swept, unstable) | `100.0` | `anchor:P5-PARAMS.md#g7` |
| 82 | `Params::loud_weight` | chart-analyzer | none (no truth: sections) | `2.0` | `anchor:P5-PARAMS.md#residual` |
| 83 | `Params::compare_seconds` | chart-analyzer | none (no truth: sections) | `10.0` | `anchor:P5-PARAMS.md#residual` |
| 84 | `Params::min_kernel` | chart-analyzer | none (no truth: sections) | `4` | `anchor:P5-PARAMS.md#residual` |
| 85 | `Params::section_seconds` | chart-analyzer | none (no truth: sections) | `8.0` | `anchor:P5-PARAMS.md#residual` |
| 86 | `Params::min_section_units` | chart-analyzer | none (no truth: sections) | `2` | `anchor:P5-PARAMS.md#residual` |
| 87 | `Params::section_threshold` | chart-analyzer | none (no truth: sections) | `0.2` | `anchor:P5-PARAMS.md#residual` |
| 88 | `Params::seconds_per_section` | chart-analyzer | none (no truth: sections) | `12.0` | `anchor:P5-PARAMS.md#residual` |
| 89 | `Params::snap_confidence` | chart-analyzer | none (no truth: sections) | `0.3` | `anchor:P5-PARAMS.md#residual` |
| 90 | `Params::half_second` | chart-analyzer | none (no truth: sections) | `0.5` | `anchor:P5-PARAMS.md#residual` |
| 91 | `Params::same_section` | chart-analyzer | none (no truth: sections) | `0.75` | `anchor:P5-PARAMS.md#residual` |
| 92 | `Params::phrase_unit` | chart-analyzer | none (no truth: sections) | `0.25` | `anchor:P5-PARAMS.md#residual` |
| 93 | `Params::phrase_kernel` | chart-analyzer | none (no truth: sections) | `8` | `anchor:P5-PARAMS.md#residual` |
| 94 | `Params::phrase_radius` | chart-analyzer | none (no truth: sections) | `6` | `anchor:P5-PARAMS.md#residual` |
| 95 | `Params::phrase_threshold` | chart-analyzer | none (no truth: sections) | `0.3` | `anchor:P5-PARAMS.md#residual` |
| 96 | `Params::phrase_min_loudness` | chart-analyzer | none (no truth: sections) | `0.05` | `anchor:P5-PARAMS.md#residual` |
| 97 | `Params::pick_gaps` | chart-analyzer | none (no truth: drum onsets) | `[0.06, 0.06, 0.04, 0.1]` | `anchor:P5-PARAMS.md#residual` |
| 98 | `Params::pick_delta` | chart-analyzer | none (no truth: drum onsets) | `0.12` | `anchor:P5-PARAMS.md#residual` |
| 99 | `Params::pick_average` | chart-analyzer | none (no truth: drum onsets) | `0.25` | `anchor:P5-PARAMS.md#residual` |
| 100 | `Params::pick_floor` | chart-analyzer | none (no truth: drum onsets) | `0.2` | `anchor:P5-PARAMS.md#residual` |
| 101 | `Params::min_lead` | chart-analyzer | none (no truth: lead stream) | `1.5` | `anchor:P5-PARAMS.md#residual` |
| 102 | `Params::lead_step` | chart-analyzer | none (no truth: lead stream) | `0.25` | `anchor:P5-PARAMS.md#residual` |
| 103 | `Params::busy_sigma` | chart-analyzer | none (no truth: lead stream) | `0.7` | `anchor:P5-PARAMS.md#residual` |
| 104 | `Params::busy_percentile` | chart-analyzer | none (no truth: lead stream) | `95.0` | `anchor:P5-PARAMS.md#residual` |
| 105 | `Params::busy_ceiling` | chart-analyzer | none (no truth: lead stream) | `1.5` | `anchor:P5-PARAMS.md#residual` |
| 106 | `Params::share_sigma` | chart-analyzer | none (no truth: lead stream) | `1.0` | `anchor:P5-PARAMS.md#residual` |
| 107 | `Params::share_power` | chart-analyzer | none (no truth: lead stream) | `0.3` | `anchor:P5-PARAMS.md#residual` |
| 108 | `Params::share_base` | chart-analyzer | none (no truth: lead stream) | `0.3` | `anchor:P5-PARAMS.md#residual` |
| 109 | `Params::silence` | chart-analyzer | none (no truth: silence) | `0.05` | `anchor:P5-PARAMS.md#residual` |
| 110 | `Params::min_salience` | chart-analyzer | none (no truth: lead stream) | `0.15` | `anchor:P5-PARAMS.md#residual` |
| 111 | `Params::takeover_ratio` | chart-analyzer | none (no truth: lead stream) | `1.3` | `anchor:P5-PARAMS.md#residual` |
| 112 | `Params::takeover_steps` | chart-analyzer | none (no truth: lead stream) | `4` | `anchor:P5-PARAMS.md#residual` |
| 113 | `Params::lead_sound` | chart-analyzer | none (no truth: lead stream) | `0.1` | `anchor:P5-PARAMS.md#residual` |
| 114 | `tempo lag window` (tempo.rs:`acf_lags`) | chart-analyzer | none (no response) | `4 beats of the slowest tempo` | `anchor:P5-PARAMS.md#g4` |
| 115 | `multiple search half-width` (tempo.rs:`tempo_scores`) | chart-analyzer | none (no response) | `int(0.5 (m - 1)) frames for the multiple m` | `anchor:P5-PARAMS.md#g5` |
| 116 | `clarity peak half-width` (tempo.rs:`tempo_diag_with_prior`) | chart-analyzer | D (plateau) | `+-2 frames = 20 ms` | `anchor:P5-PARAMS.md#g8` |
| 117 | `beat tail` (tempo.rs:`dp_beats`) | chart-analyzer | D (plateau) | `the last 2 periods` | `anchor:P5-PARAMS.md#g7` |
| 118 | `spectral flux lag` (front.rs:`push_spectral_flux`) | chart-analyzer | C (contract: compat_v1) | `2 frames back` | `test:push_spectral_flux_compares_a_frame_with_the_one_two_before` |
| 119 | `section smoothing` (sections.rs:`smooth`) | chart-analyzer | none (no truth: sections) | `uniform filter of 2 units` | `anchor:P5-PARAMS.md#residual` |
| 120 | `novelty taper` (sections.rs:`novelty`) | chart-analyzer | B | `Gaussian, sigma 0.5 of the half-width` | `anchor:P5-SOURCES.md#novelty-taper` |
| 121 | `pick minimum average window` (streams.rs:`pick`) | chart-analyzer | none (no truth: drum onsets) | `3 frames` | `anchor:P5-PARAMS.md#residual` |
| 122 | `HCDF silence guard` (operators.rs:`tonal_centroid`) | chart-analyzer | none (no truth: silence) | `ζ = 0` where the L1 norm of the chroma is below `EPS32` | `anchor:P5-PARAMS.md#residual` |
| 123 | `SEEK_THRESHOLD` | visualizer | none (no truth: clock control) | `0.3` | `anchor:P5-PARAMS.md#residual` |
| 124 | `CLOCK_PULL` | visualizer | none (no truth: clock control) | `0.1` | `anchor:P5-PARAMS.md#residual` |
| 125 | `SILENT_LOUDNESS` | visualizer | none (no truth: silence) | `0.05` | `anchor:P5-PARAMS.md#residual` |
| 126 | `SILENT_SPAN` | visualizer | none (no truth: silence) | `1.0` | `anchor:P5-PARAMS.md#residual` |
| 127 | `LEVEL_RANK` | visualizer | E (pending hand test) | `0.5` | `anchor:P5-PARAMS.md#e-trace` |
| 128 | `MOTION_OCTAVE_MAX` | visualizer | C (guard: motion_octave_guard_bounds) | `3` | `anchor:P5-PARAMS.md#guards` |
| 129 | `CHART_HIT_MIN` | visualizer | none (no truth: lead stream) | `0.3` | `anchor:P5-PARAMS.md#residual` |
| 130 | `LIVE_HIT_MIN` | visualizer | none (no truth: live onsets) | `0.5` | `anchor:P5-PARAMS.md#residual` |
| 131 | `HIT_MAX_FRAME` | visualizer | none (no truth: clock control) | `2.0` | `anchor:P5-PARAMS.md#residual` |
| 132 | `TEMPO_STEP` | visualizer | none (no truth: clock control) | `2.0` | `anchor:P5-PARAMS.md#residual` |
| 133 | `TEMPO_EXACT` | visualizer | none (no truth: clock control) | `0.5` | `anchor:P5-PARAMS.md#residual` |
| 134 | `TEMPO_FEEL_SLOW` | visualizer | none (diagnosed, not tuned: feel to tempo (O9)) | `70.0` | `anchor:P5-PARAMS.md#residual` |
| 135 | `TEMPO_FEEL_FAST` | visualizer | none (diagnosed, not tuned: feel to tempo (O9)) | `110.0` | `anchor:P5-PARAMS.md#residual` |
| 136 | `CLOCK_ARRIVED` | visualizer | none (no truth: clock control) | `0.002` | `anchor:P5-PARAMS.md#residual` |
| 137 | `METER_MIN` | visualizer | C (mirror: chart_analyzer::MIN_LAG_BEATS) | `2.0` | `test:the_meter_range_and_the_cue_lock_mirror_their_sources` |
| 138 | `METER_MAX` | visualizer | C (mirror: chart_analyzer::MAX_LAG_BEATS) | `7.0` | `test:the_meter_range_and_the_cue_lock_mirror_their_sources` |
| 139 | `LOCK_BEATS` | visualizer | none (no truth: lock) | `2.5` | `anchor:P5-PARAMS.md#residual` |
| 140 | `LOCK_SMOOTH` | visualizer | none (no truth: lock) | `0.3` | `anchor:P5-PARAMS.md#residual` |
| 141 | `LEVEL_BINS` | visualizer | none (no truth: lift/energy) | `16` | `anchor:P5-PARAMS.md#residual` |
| 142 | `LEVEL_MEMORY` | visualizer | E (pending hand test) | `180.0` | `anchor:P5-PARAMS.md#e-trace` |
| 143 | `INTENSITY_ENERGY_FLOOR` | visualizer | E (pending hand test) | `0.6` | `anchor:P5-PARAMS.md#e-trace` |
| 144 | `INTENSITY_ENERGY_SPAN` | visualizer | E (pending hand test) | `1.0` | `anchor:P5-PARAMS.md#e-trace` |
| 145 | `CUE_LIFT` | visualizer | none (no truth: lift/energy) | `0.1` | `anchor:P5-PARAMS.md#residual` |
| 146 | `CUE_LOCKED` | visualizer | C (mirror: crate::switching::FOLLOWED) | `0.5` | `test:the_meter_range_and_the_cue_lock_mirror_their_sources` |
| 147 | `NOTE_RISE` | visualizer | none (swept, unstable: (v) five L4 fields above the 3-field cap, kept by the Lead's decision; note: optimum 0.18 at the x0.5 screening edge, not bracketed, solo piano truth only) | `0.35` | `anchor:P5-PARAMS.md#l4` |
| 148 | `NOTE_SLOW` | visualizer | none (swept, unstable: (v) five L4 fields above the 3-field cap, kept by the Lead's decision; note: optimum 0.3 at the x0.5 screening edge, not bracketed, solo piano truth only) | `0.6` | `anchor:P5-PARAMS.md#l4` |
| 149 | `NOTE_GAP` | visualizer | none (underpowered) | `0.1` | `anchor:P5-PARAMS.md#v3` |
| 150 | `NOTE_MIN_STRENGTH` | visualizer | E (pending hand test) | `0.4` | `anchor:P5-PARAMS.md#e-trace` |
| 151 | `CHART_NOTE_MIN` | visualizer | none (swept, unstable: (i) to (iii) pass in 5/5 folds (+0.0190), (iv) and (v) not run, kept by the Lead's decision; note: optimum 0.15 at the x0.5 screening edge, not bracketed, solo piano truth only) | `0.3` | `anchor:P5-PARAMS.md#v3` |
| 152 | `BAND_ATTACK` | visualizer | E (pending hand test) | `0.03` | `anchor:P5-PARAMS.md#e-trace` |
| 153 | `BAND_RELEASE` | visualizer | E (pending hand test) | `0.2` | `anchor:P5-PARAMS.md#e-trace` |
| 154 | `IMPACT_LEVEL` | visualizer | none (no truth: lift/energy) | `0.95` | `anchor:P5-PARAMS.md#residual` |
| 155 | `IMPACT_DRIVE` | visualizer | none (no truth: lift/energy) | `0.55` | `anchor:P5-PARAMS.md#residual` |
| 156 | `IMPACT_GAP` | visualizer | none (no truth: lift/energy) | `6.0` | `anchor:P5-PARAMS.md#residual` |
| 157 | `PULSE_CONFIDENCE` | visualizer | delete | `0.3` | `anchor:P5-PARAMS.md#o6` |
| 158 | `MAX_WALL_DT` | visualizer | none (no truth: clock control) | `1.0` | `anchor:P5-PARAMS.md#residual` |
| 159 | `MAX_JUMP` | visualizer | none (no truth: clock control) | `8.0` | `anchor:P5-PARAMS.md#residual` |
| 160 | `FOLLOWED` | visualizer | C (derivation: the symmetric crossing of the low-passed 0/1 lock) | `0.5` | `test:followed_is_the_symmetric_crossing_of_the_low_passed_lock` |
| 161 | `AUDIBLE_FULL` | visualizer | none (no truth: silence) | `0.25` | `anchor:P5-PARAMS.md#residual` |
| 162 | `SPECTRUM_WIDTH` | visualizer | C (contract: scene API) | `256` | `doc:docs/scenes.md:305` |
| 163 | `SPECTRUM_ROWS` | visualizer | C (contract: scene API) | `128` | `doc:docs/scenes.md:305` |
| 164 | `WAVEFORM_WIDTH` | visualizer | C (contract: scene API) | `1024` | `doc:docs/scenes.md:306` |
| 165 | `FFT_SIZE` | visualizer | none (no truth: live onsets) | `2048` | `anchor:P5-PARAMS.md#residual` |
| 166 | `scene/audio.rs::BANDS` | visualizer | none (no truth: live onsets) | `[(20.0, 250.0), (250.0, 4_000.0), (4_000.0, 16_000.0)]` | `anchor:P5-PARAMS.md#residual` |
| 167 | `LEVEL_ATTACK` | visualizer | none (swept, unstable: (v) five L4 fields above the 3-field cap, kept by the Lead's decision; note: optimum 0.015 at the x0.5 screening edge, not bracketed, solo piano truth only) | `0.03` | `anchor:P5-PARAMS.md#l4` |
| 168 | `LEVEL_RELEASE` | visualizer | none (swept, unstable: (v) five L4 fields above the 3-field cap, kept by the Lead's decision; note: optimum 0.075 at the x0.5 screening edge, not bracketed, solo piano truth only) | `0.15` | `anchor:P5-PARAMS.md#l4` |
| 169 | `LEVEL_AVERAGE` | visualizer | none (swept, unstable: (v) five L4 fields above the 3-field cap, kept by the Lead's decision; note: optimum 2.5 at the x0.5 screening edge, not bracketed, solo piano truth only) | `5.0` | `anchor:P5-PARAMS.md#l4` |
| 170 | `FEEL_WINDOW` | visualizer | none (no truth: live feel) | `8.0` | `anchor:P5-PARAMS.md#residual` |
| 171 | `FEEL_EVERY` | visualizer | none (no truth: live feel) | `0.5` | `anchor:P5-PARAMS.md#residual` |
| 172 | `FEEL_RATE` | visualizer | none (no truth: live feel) | `100.0` | `anchor:P5-PARAMS.md#residual` |
| 173 | `FEEL_FFT` | visualizer | C (derivation: next_pow2 of FEEL_WINDOW x FEEL_RATE) | `1024` | `test:feel_fft_is_the_smallest_power_of_two_that_holds_the_window` |
| 174 | `MAX_OPTIONS` | visualizer | C (guard: max_options_guard_bounds) | `64` | `anchor:P5-PARAMS.md#guards` |
| 175 | `moments.strong.strength` | visualizer | C (routing: the cue set {1.0, 0.5, 0.3, 0.2} to {1.0}; interval (0.5, 1.0]) | `0.8` | `test:the_cue_thresholds_route_the_discrete_cue_set` |
| 176 | `moments.medium@cues.strength` | visualizer | C (routing: the cue set {1.0, 0.5, 0.3, 0.2} to {1.0, 0.5}; interval (0.3, 0.5]) | `0.5` | `test:the_cue_thresholds_route_the_discrete_cue_set` |
| 177 | `moments.medium@impacts.strength` | visualizer | C (derivation: the lower bound of a non-negative strength) | `0.0` | `test:the_cue_thresholds_route_the_discrete_cue_set` |
| 178 | `director.cadence.below` | visualizer | E (pending hand test) | `0.35` | `anchor:P5-PARAMS.md#e-trace` |
| 179 | `director.cadence.above` | visualizer | E (pending hand test) | `0.71` | `anchor:P5-PARAMS.md#e-trace` |
| 180 | `director.burst.lift` | visualizer | none (no truth: lift/energy) | `0.1` | `anchor:P5-PARAMS.md#residual` |
| 181 | `look.change.strength` | visualizer | C (routing: the cue set {1.0, 0.5, 0.3, 0.2} to {1.0, 0.5}; interval (0.3, 0.5]) | `0.5` | `test:the_cue_thresholds_route_the_discrete_cue_set` |
| 182 | `look.change.strength_unlabelled` | visualizer | C (routing: the cue set {1.0, 0.5, 0.3, 0.2} to all; interval [0.0, 0.2]) | `0.0` | `test:the_cue_thresholds_route_the_discrete_cue_set` |
| 183 | `HOPS_PER_SECOND` | visualizer | none (no truth: live onsets) | `100.0` | `anchor:P5-PARAMS.md#residual` |
| 184 | `WINDOW_SECONDS` | visualizer | none (no truth: live onsets) | `0.02` | `anchor:P5-PARAMS.md#residual` |
| 185 | `FLUX_LAG` | visualizer | none (no truth: live onsets) | `2` | `anchor:P5-PARAMS.md#residual` |
| 186 | `rhythm.rs::BANDS` | visualizer | none (no truth: live onsets) | `[(30.0, 160.0), (160.0, 4_000.0), (5_000.0, 16_000.0)]` | `anchor:P5-PARAMS.md#residual` |
| 187 | `COMPRESSION` | visualizer | none (no truth: live onsets) | `1_000.0` | `anchor:P5-PARAMS.md#residual` |
| 188 | `FLUX_FLOOR` | visualizer | none (no truth: live onsets) | `0.02` | `anchor:P5-PARAMS.md#residual` |
| 189 | `FLUX_AVERAGE_SECONDS` | visualizer | none (no truth: live onsets) | `3.0` | `anchor:P5-PARAMS.md#residual` |
| 190 | `HISTORY_SECONDS` | visualizer | delete | `10.0` | `anchor:P5-PARAMS.md#o6` |
| 191 | `TEMPO_WINDOW_SECONDS` | visualizer | delete | `8.0` | `anchor:P5-PARAMS.md#o6` |
| 192 | `TEMPO_MIN_SECONDS` | visualizer | delete | `2.5` | `anchor:P5-PARAMS.md#o6` |
| 193 | `TEMPO_EVERY` | visualizer | delete | `25` | `anchor:P5-PARAMS.md#o6` |
| 194 | `MIN_BPM` | visualizer | delete | `50.0` | `anchor:P5-PARAMS.md#o6` |
| 195 | `MAX_BPM` | visualizer | delete | `220.0` | `anchor:P5-PARAMS.md#o6` |
| 196 | `PRIOR_BPM` | visualizer | delete | `150.0` | `anchor:P5-PARAMS.md#o6` |
| 197 | `PRIOR_OCTAVES` | visualizer | delete | `1.0` | `anchor:P5-PARAMS.md#o6` |
| 198 | `MULTIPLES` | visualizer | delete | `[(0.5, 0.5), (1.0, 1.0), (2.0, 1.0), (3.0, 1.0), (4.0, 1.0)]` | `anchor:P5-PARAMS.md#o6` |
| 199 | `SAME_TEMPO` | visualizer | delete | `0.04` | `anchor:P5-PARAMS.md#o6` |
| 200 | `KEEP_SHARE` | visualizer | delete | `0.8` | `anchor:P5-PARAMS.md#o6` |
| 201 | `RIVAL_ESTIMATES` | visualizer | delete | `4` | `anchor:P5-PARAMS.md#o6` |
| 202 | `TEMPO_FOLLOW` | visualizer | delete | `0.3` | `anchor:P5-PARAMS.md#o6` |
| 203 | `COMB_BEATS` | visualizer | delete | `8` | `anchor:P5-PARAMS.md#o6` |
| 204 | `COMB_DECAY` | visualizer | delete | `0.85` | `anchor:P5-PARAMS.md#o6` |
| 205 | `LOCK_GAIN` | visualizer | delete | `0.6` | `anchor:P5-PARAMS.md#o6` |
| 206 | `RATE_GAIN` | visualizer | delete | `0.05` | `anchor:P5-PARAMS.md#o6` |
| 207 | `MAX_RATE_CHANGE` | visualizer | delete | `0.3` | `anchor:P5-PARAMS.md#o6` |
| 208 | `MAX_RATE_DRIFT` | visualizer | delete | `0.05` | `anchor:P5-PARAMS.md#o6` |
| 209 | `DRIFT_LEAK_SECONDS` | visualizer | delete | `8.0` | `anchor:P5-PARAMS.md#o6` |
| 210 | `PHASE_REACH` | visualizer | delete | `0.2` | `anchor:P5-PARAMS.md#o6` |
| 211 | `RIVAL_PHASE` | visualizer | delete | `1.3` | `anchor:P5-PARAMS.md#o6` |
| 212 | `RIVAL_PHASE_SECONDS` | visualizer | delete | `1.5` | `anchor:P5-PARAMS.md#o6` |
| 213 | `CONFIDENCE_SECONDS` | visualizer | delete | `0.7` | `anchor:P5-PARAMS.md#o6` |
| 214 | `UNSURE` | visualizer | delete | `0.15` | `anchor:P5-PARAMS.md#o6` |
| 215 | `UNLOCK_SECONDS` | visualizer | delete | `2.0` | `anchor:P5-PARAMS.md#o6` |
| 216 | `ONSET_DECAY_SECONDS` | visualizer | none (no truth: live onsets) | `0.06` | `anchor:P5-PARAMS.md#residual` |
| 217 | `PEAK_DECAY_SECONDS` | visualizer | none (no truth: live onsets) | `5.0` | `anchor:P5-PARAMS.md#residual` |
| 218 | `MIN_PEAK` | visualizer | none (no truth: live onsets) | `3.0` | `anchor:P5-PARAMS.md#residual` |
| 219 | `ENERGY_SHORT_SECONDS` | visualizer | none (no truth: lift/energy) | `1.0` | `anchor:P5-PARAMS.md#residual` |
| 220 | `ENERGY_LONG_SECONDS` | visualizer | none (no truth: lift/energy) | `20.0` | `anchor:P5-PARAMS.md#residual` |
| 221 | `SILENT_POWER` | visualizer | none (no truth: silence) | `1e-7` | `anchor:P5-PARAMS.md#residual` |
| 222 | `onset event strength` (chart.rs:`events_in`) | visualizer | none (no truth: drum onsets) | `clamp(0.05, 1.0)` | `anchor:P5-PARAMS.md#residual` |
| 223 | `section accent strength` (chart.rs:`events_in`) | visualizer | E (pending hand test) | `clamp(0.5, 1.0)` | `anchor:P5-PARAMS.md#e-trace` |
| 224 | `feel to tempo, 3 Hz and 7 Hz` (scene/signals.rs:`tempo_from_feel`) | visualizer | none (diagnosed, not tuned: feel to tempo (O9)) | `(feel - 3) / 4, clamped to 0..1` | `anchor:P5-PARAMS.md#residual` |

## 3. Performance, all trees

Every number is from the records of the sub-phases (`chart-analyzer/P5-PARAMS.md#perf`, `visualizer/P5-PARAMS.md#live-cpu`); none was measured again for this report, because `git diff 2e4826c7f..HEAD` over the three `src/` trees is empty. CPU is thread CPU time.

| base tree | new tree | what | result | record |
|---|---|---|---|---|
| `ae587d38e` (Phase 0) | 5a head | offline chart, 2 cells (`perf_gate`, 3 matrices, best of 5) | CPU 0.701 to 0.739 | `P5-PARAMS.md#perf` |
| `f57974b46` (Phase 4) | 5a head | offline chart and bundle, 8 cells | wall 0.730 to 0.793, CPU 0.732 to 0.793 (limit 1.02) | `P5-PARAMS.md#perf` |
| `f57974b46` | 5a head | peak RSS, 38 rows, median of 5 processes | sum 1,039,408 kB against 1,042,848 kB = 0.9967x; worst row +560 kB | `P5-PARAMS.md#peak-memory` |
| `377e8dfa1` (5a R2 head) | `ad8df1136` (5b head) | production code diff, item by item | static equivalence: constants into locals, re-exports, visibility; Lead waiver for 5b only | `P5-PARAMS.md`, "The production code of 5b against `377e8dfa1`" |
| `377e8dfa1` | `5f85f39e8` (5c head) | `perf_gate` matrix 1 (quiet), 8 cells | wall and CPU 1.000 to 1.012; against `f57974b46` CPU 0.724 to 0.774 | `P5-PARAMS.md`, "Phase 5c: the full `perf_gate`" |
| `377e8dfa1` | 5c head | peak RSS, 38 rows | 1.0050x (limit 1.02) | same |
| `377e8dfa1`, `ad8df1136`, `60929faf4` | 5c head | machine code of `chart_analyzer` functions, `otool -tvV` (`tools/p5c/otool-equal.py`) | 676 of 676 functions equal in all four binaries, none differing | same |
| `f57974b46` | `2e4826c7f` (5d head) | `rhythm_bench` A/A, 5 ABBA rounds, 8 settings | 8 of 8 settings pass (mean at most 1.02, p99 at most 1.05, max at most 1.10) | `visualizer/P5-PARAMS.md#live-cpu` |
| `f57974b46` | 5d head | `rhythm_bench` A/B, 5 paired ABBA rounds, 8 settings | 8 of 8 pass; mean 0.523 to 0.642 of the base, p99 0.146 to 0.445; 60 fps steady p99 0.2333 ms to 0.0341 ms (6.8 times faster) | same |

Notes on the host. The 5c matrices 2 and 3 were taken while the load average was 41 to 81; the Lead ruled on matrix 1, the static equivalence above and the RSS sum, and waived the full 3-matrix rerun for 5c only (`P5-PARAMS.md#perf`). The 5d `rhythm_bench` runs were also made on a host that was not quiet, so the A/A calibration of the same host is the gate that makes the A/B run count (`visualizer/P5-PARAMS.md#live-cpu`). Nothing in these records is rounded in favor of the new tree.

## 4. Sensitivity of the 19 frozen front fields

`chart-analyzer/P5-PARAMS.md#front-sensitivity` sets each of the 19 frozen front fields of `Params` (`median_size` to `band_high`) to 2 to 4 other values, one at a time, on the 838 non-corpus dev tracks, and records the change of six numbers. No value in the code changed, and the 888-test split was not read for it. The table has 54 rows. Its verdicts:

| verdict | fields |
|---|---|
| plateau | `timbre_range`, `timbre_floor`, `loud_floor`, `energy_low_end`, `energy_mid_end`, `energy_high_start`, `raw_high` |
| worse only | `median_bins`, `band_high` |
| headroom | `chroma_compression` |
| trade-off | `median_size`, `compression`, `chroma_range`, `flux_max_size`, `raw_low`, `raw_mid`, `raw_harmonic`, `band_low`, `band_mid` |

Four fields show room above the default in that table. They are listed here for a later model to evaluate, as a pointer and not as a ranking: no row has an interval, each row is one value on dev, and a field may feed the Semantic Tone model (`Params::v1_frozen()` pins them).

| field | default | value | Δ beat_f | Δ acc1 | Δ down_f | Δ meter_acc | Δ drum_auc | Δ smd_note_f | moves |
|---|---|---|---|---|---|---|---|---|---|
| `compression` | `1000` | `500` | +0.0054 | +0.0098 | +0.0153 | +0.0000 | +0.0003 | -0.0041 | +beat_f +acc1 +down_f |
| `raw_mid` | `160:4000:2` | `160:4000:3` | -0.0002 | +0.0000 | +0.0093 | +0.0057 | +0.0000 | +0.0064 | +down_f +meter_acc |
| `raw_harmonic` | `250:5000:4` | `250:5000:3` | +0.0000 | +0.0000 | -0.0000 | +0.0000 | +0.0000 | +0.0175 | +smd_note_f |
| `chroma_compression` | `100` | `200` | +0.0000 | +0.0000 | +0.0053 | +0.0000 | +0.0000 | -0.0000 | +down_f |

Other fields also have a single value with an upward move and no downward one (`band_low`, `band_mid`, `median_size`, `raw_low`); they are in the table. `raw_harmonic` moves the note F in both directions (+0.0175 and -0.0591), and `compression` moves some numbers down at its other value (2000). The full table is in `P5-PARAMS.md`.

## 5. The final 888-test confirmation (§7.2)

### 5.1 What ran

- One run on the 888 test tracks of the pinned `split.json` (sha256 `14651092…`) and the frozen `manifest.json` (sha256 `03b1cb1a…`), with the explicit non-default cargo feature `final-test-confirm` (`5f-0`). Without it every runner still refuses `--split test` (tests for both builds are in `guard.rs`). With it the guard also checks the 888 count, that no test track shares a file name with another or with a dev track, and writes `"split": "test"` into `run_meta.json`.
- `eval` was built from `c726241469179e873bcedd1b5cb329205a8567ce` and run once with prior None and once with prior Some (`test_priors.jsonl` of P3b, sha256 `f904477e…`, the model unchanged), with `--dump-charts` and `--dump-bundles`: 888 rows each.
- After the first run, `plan_eval` stopped at its own check `only dev rows are read` (it had its own copy of the dev rule besides the guard). That is fixed in `5f-0b` (`8767f6e5a721914d5a3141b880d4e4de6d6b8d73`), which changes `visualizer/examples/plan_eval.rs` only. Only `plan_eval` was built again from `5f-0b`; `eval`, `note_eval` (also the first-try `note_eval chart` runs) and `live_eval` come from `5f-0` (`c72624146`), and the source of those binaries is the same in `5f-0b`. The first `plan_eval` try stopped before it wrote a row, so no plan result was seen before the fix. The `note_eval chart` runs of that first try (which the fix does not touch) were kept, not run again.
- Baselines. Lines 1 and 2: P3b's test runs at `48bdf814a` (the `tracks.jsonl` and charts of `$P3B_DIR/test/{none,some}/eval`). P3b wrote no split and manifest identity in `run_meta.json`, and today's `compare` refuses a run without it. The frozen P3b files were not changed: `$P5F_DIR/base-p3b/` has symbolic links to them and a `run_meta.json` that adds the identity with a note that says why (the 888 rows are exactly the 888 test tracks of the pinned split, each once).
- `plan_eval`, `note_eval` and `live_eval` baselines are runs at `f57974b46` made in this same batch. The drivers of `5f-0b` (`plan_eval`, `note_eval`, `live_eval`) were copied onto `f57974b46` (a temporary worktree, removed after the run). `LiveReplay` (`scene/live.rs`, identical to the file of the 5d head) and the `SongPlan::notes` field (5 lines of `plan.rs`) are new since `f57974b46`; they were copied in with their `mod` and `pub use` lines (2 lines in `scene/mod.rs`, 1 in `lib.rs`). The change adds 8 lines and removes 0 in tracked files of `visualizer/src` (the patch is `$P5F_DIR/base-backport-src.patch`; `live.rs` was copied as is, its sha256 equal to the one at the head: True). The five driver files were copied unchanged (equal to `5f-0b`: True).
- The charts of `f57974b46` itself were made too, to remove the assumption that its charts are P3b's: `f57974b46`'s own `eval` (its old `--subset test` command) on the 888 test tracks, None and Some. `chart_fnv` is equal to the P5 value on 888 of 888 (None) and 888 of 888 (Some) rows, so the plan and note baselines read the same chart bytes as the P5 runs do.

### 5.2 `eval compare` (the three lines, raw and adjudicated)

The raw output of each line is kept as it came out (files below). One sentence each:

| line | base | new | raw result | adjudicated |
|---|---|---|---|---|
| 1 | P3b None | P5 None | RESULT: PASS | PASS |
| 2 | P3b Some | P5 Some | RESULT: PASS | PASS |
| 3 | P5 None | P5 Some | RESULT: FAIL (1 failures) | PASS (one disclosed exception) |

**Lines 1 and 2.** P5 and P3b are equal row for row: on all 888 tracks of both runs, every field of `tracks.jsonl` that both runs record and that is not a timing (`chart_fnv` and every metric) is equal; P5 records one more field, `bundle_fnv` (P3b did not dump the bundles) (888 of 888 and 888 of 888 `chart_fnv`), and the config hash is the same (`b247892509ecce4b`). So Phase 5 changed no chart on the test split. The non-inferiority of these two lines is therefore met with a difference of exactly 0, and it carries no information on top of the equality; it is reported because the rule asks for it.

**Line 3.** `eval compare` of P5 None and P5 Some fails once, as P3b's did: `FAIL (drum cells): 1 drum-tagged tracks kept less than 50 % of their low+mid+high events, or of one stream's events: $EVAL_DATA/ballroom/BallroomData/Rumba-Misc/Media-103911.wav`. The adjudication allows only the exception that §7.2 names: the failing track is `ballroom/Rumba-Misc/Media-103911.wav` and nothing else, and its low stream keeps at least the retention P3b had. Checks (from `adjudication-L3.json`):

- Rumba low stream keeps at least its P3b retention: yes
- exactly one FAIL line: yes
- no other drum-tagged track under 50 % (total or per stream): yes
- rumba_high_ge_50: yes
- rumba_low_not_below_p3b: yes
- rumba_mid_ge_50: yes
- rumba_total_not_below_p3b: yes
- that line names the single Rumba track and no other: yes
- the FAIL lines are the ones P3b had: yes

The L3 raw output also lists 10 tracks in the Unknown cells whose `drums` tag is `unknown` (8 Waltz/VW tracks, `country.00030`, `jazz.00002`); by the rule they are listed and do not count in the gate. The Rumba total of 0.456 is the same single-track (1 of 888) exception of `Media-103911.wav` that the owner accepted at the Phase 3b sign-off on 2026-12-13; its mid and high streams are at 50 % or more, and the adjudication checks mid, high, low and total of that track one by one (list above), so the whole track is not waived.

The low-stream retention of that track is 0.3305 at P5 and 0.3305 at P3b; its mid and high streams keep 0.512 and 0.674, and its total is 0.456. 216 of 888 charts differ between None and Some, the same number as at P3b (216). The prior changes events and not beats: `beat_f`, tempo, downbeat, meter and the beat confidence bins are equal on all 888 tracks.

### 5.3 `plan_eval compare`, `note_eval`, `live_eval`

`plan_eval` ran with `--effects always --seeds 5` on all 888 tracks, once per run. The base side is `f57974b46`, using the P3b charts, which §5.1 verified byte-equal to the own charts of `f57974b46` (888 of 888).

| line | base | new | exit code | tracks paired | missing/failed | fail the tempo gate | grid same: tempo identical | beat_tempo identical (all) |
|---|---|---|---|---|---|---|---|---|
| 1 | `f57974b46` None | P5 None | 0 | 888 | 0 | 0 | 888 of 888 | 888 of 888 |
| 2 | `f57974b46` Some | P5 Some | 0 | 888 | 0 | 0 | 888 of 888 | 888 of 888 |
| 3 | P5 None | P5 Some | 0 | 888 | 0 | 0 | 888 of 888 | 888 of 888 |

Lines 1 and 2 have no interval that leaves 0 in any cell. Line 3 (the prior against none) has one in these cells: `ballroom/Waltz`, `gtzan/classical`, `smd/piano-onsets`. No track fails the tempo gate or the `beat_tempo` gate on any line.

`note_eval` (SMD test, 25 tracks; truth is the `Start` column of the onset csv; F at 50 ms):

| measure | P5 head | `f57974b46` | all rows equal |
|---|---|---|---|
| chart note F, None | 0.7327 | 0.7327 | yes |
| chart note F, Some | 0.7806 | 0.7806 | yes |
| live note F, 44100hz_20fps_steady | 0.1769 | 0.1769 | yes |
| live note F, 44100hz_30fps_steady | 0.1985 | 0.1985 | yes |
| live note F, 44100hz_60fps_steady | 0.2128 | 0.2128 | yes |
| live note F, 48000hz_20fps_steady | 0.1859 | 0.1859 | yes |
| live note F, 48000hz_30fps_steady | 0.2092 | 0.2092 | yes |
| live note F, 48000hz_60fps_steady | 0.2251 | 0.2251 | yes |

`live_eval run --events` on 10 test tracks at 8 settings (80 rows each side). The tracks (the first test track of each cell named in `live_tracks.txt`): `Albums-Chrisanne3-01.wav`, `Albums-AnaBelen_Veneo-02.wav`, `Albums-Chrisanne3-04.wav`, `Albums-Fire-01.wav`, `classical.00000.wav`, `metal.00000.wav`, `jazz.00002.wav`, `pop.00000.wav`, `Bach_Fugue_bwv_860_TuanS01M.wav`, `Bach_BWV871-01_002_20090916-SMD.wav`. `live_eval compare` reports `80 rows, 0 differ` and `RESULT: PASS`. The production-read fields `raw` (`kick`, `snare`, `hat`, `energy`), `masked`, `music`, `frames`, `hits` and `notes` differ on 0 of 80 rows; `events` on 0, `shape` on 0.

### 5.4 Non-inferiority and frozen-prediction ECE

`verify_test.py` (seed 5150000, 2000 group-bootstrap draws, groups from `split.json`, resampled inside each gating cell, the two small cells pooled as `compare` pools them, corpus rows left out; the same cell balance as `select`). The interval is the 2.5 and 97.5 percent points of the paired difference (new − base). A metric passes when the lower bound is above −0.01. An ECE passes when the upper bound is below +0.01. The ECE is computed from the frozen predictions in the rows (`ece_bins`, and the meter bins made from `meter_conf` and `meter` as `eval --aux` makes them): no confidence was refit.

**L1 P5 None vs P3b None.** Tracks with any difference in the compared row fields: 0 of 888.

| metric | base | new | difference | bound | result |
|---|---|---|---|---|---|
| beat_f | 0.7382 | 0.7382 | +0.0000 | lower +0.0000 | PASS |
| acc1 | 0.6434 | 0.6434 | +0.0000 | lower +0.0000 | PASS |
| acc2 | 0.8894 | 0.8894 | +0.0000 | lower +0.0000 | PASS |
| down_f | 0.4959 | 0.4959 | +0.0000 | lower +0.0000 | PASS |
| meter_acc | 0.8799 | 0.8799 | +0.0000 | lower +0.0000 | PASS |
| chart note F (SMD test) | 0.7327 | 0.7327 | +0.0000 | lower +0.0000 | PASS |
| live note F (SMD test) | 0.2014 | 0.2014 | +0.0000 | lower +0.0000 | PASS |
| beat-confidence ECE | 0.2124 | 0.2124 | +0.0000 | upper +0.0000 | PASS |
| meter-confidence ECE | 0.2589 | 0.2589 | +0.0000 | upper +0.0000 | PASS |

**L2 P5 Some vs P3b Some.** Tracks with any difference in the compared row fields: 0 of 888.

| metric | base | new | difference | bound | result |
|---|---|---|---|---|---|
| beat_f | 0.7382 | 0.7382 | +0.0000 | lower +0.0000 | PASS |
| acc1 | 0.6434 | 0.6434 | +0.0000 | lower +0.0000 | PASS |
| acc2 | 0.8894 | 0.8894 | +0.0000 | lower +0.0000 | PASS |
| down_f | 0.4959 | 0.4959 | +0.0000 | lower +0.0000 | PASS |
| meter_acc | 0.8799 | 0.8799 | +0.0000 | lower +0.0000 | PASS |
| chart note F (SMD test) | 0.7806 | 0.7806 | +0.0000 | lower +0.0000 | PASS |
| live note F (SMD test) | 0.2014 | 0.2014 | +0.0000 | lower +0.0000 | PASS |
| beat-confidence ECE | 0.2124 | 0.2124 | +0.0000 | upper +0.0000 | PASS |
| meter-confidence ECE | 0.2589 | 0.2589 | +0.0000 | upper +0.0000 | PASS |

**L3 P5 Some vs P5 None.** Tracks with any difference in the compared row fields: 216 of 888.

| metric | base | new | difference | bound | result |
|---|---|---|---|---|---|
| beat_f | 0.7382 | 0.7382 | +0.0000 | lower +0.0000 | PASS |
| acc1 | 0.6434 | 0.6434 | +0.0000 | lower +0.0000 | PASS |
| acc2 | 0.8894 | 0.8894 | +0.0000 | lower +0.0000 | PASS |
| down_f | 0.4959 | 0.4959 | +0.0000 | lower +0.0000 | PASS |
| meter_acc | 0.8799 | 0.8799 | +0.0000 | lower +0.0000 | PASS |
| chart note F (SMD test) | 0.7327 | 0.7806 | +0.0479 | lower +0.0339 | PASS |
| beat-confidence ECE | 0.2124 | 0.2124 | +0.0000 | upper +0.0000 | PASS |
| meter-confidence ECE | 0.2589 | 0.2589 | +0.0000 | upper +0.0000 | PASS |

Live note F has no line 3: it does not read charts or the prior. On lines 1 and 2 it is compared to the `f57974b46` driver.

Event retention (drum-tagged tracks, line 3): the only track below 50 %, in total or in one stream, is the Rumba track of §5.2 (low stream above) and no other drum-tagged track is.

### 5.5 Disclosures

- The test split was looked at before: P3b ran it at `48bdf814a` (the one disclosed Rumba exception is from that run). This run is the second look, and the last one of this PR.
- No Phase 5 value was chosen with test data. In 5a to 5d every runner took `--split dev` only and refused `--split test` (`support/guard.rs`), so every sweep, selection and threshold of those phases read the dev tracks.
- The two driver commits `5f-0` and `5f-0b` are code of `examples/` and `Cargo.toml` only. The run did not need any change of `src/`.
- The P3b baseline files were not changed. The identity they lack is added in a copy (§5.1).
- The result is "no change" on the analysis side: P5 charts are byte equal to P3b and `f57974b46` charts on the 888 tracks. Phase 5 did what it set out to do on this split (it removed code, classed and documented constants, and sped the analysis and the live path up) without moving a chart, a plan or a live note. It does not show an improvement of any quality metric, and this report does not claim one.
- Artifacts (sha256):

| file | sha256 |
|---|---|
| `$P5F_DIR/none/eval/tracks.jsonl` | 2070903addecaa6738f1f9207ccd9259cbec17b60138caabd7e8c149d04a0870 |
| `$P5F_DIR/some/eval/tracks.jsonl` | 4b0822dbf49559704a5cb077299de5ba1017431de8dfeef66223b825bfe959da |
| `$P5F_DIR/eval-compare-L1.md` | 4eb86aab3d45c30cef7bab16bd58a8c286e992f2f2d872189af07f3dd678b5e7 |
| `$P5F_DIR/eval-compare-L2.md` | 1b67ad07c416978bc045e5eaba2edf2e0ef9e31b1d8efbfcac5c31ab3faeac11 |
| `$P5F_DIR/eval-compare-L3.md` | 3f9daa9d0d1f86b4a27827b7a6f00e3a277c0552199d45ebc7ecc23adfdb65b3 |
| `$P5F_DIR/verify_test.json` | 1f53f6c8764dce2f1c733cf2491cd51e6e463aaefc53a18c7f79742ecb7c3f1b |
| `$P5F_DIR/adjudication-L3.json` | e23cbd3050f504a5f9217a064fd57c34d08f4e44d5d6bd1db58be09586329fa1 |

## 6. Next: the zero-`none` route

The 124 rows that stay `none` (section 1) are the work of later pull requests. They do not belong to this PR, and each needs its own data and its own review. Three lines of work follow from the reasons in the table:

1. **Anchor to standards.** The rows with `no truth: ...` reasons (82 rows: sections, lead stream, live onsets, drum onsets, silence, clock control, lift and energy, live feel, lock, beat strength) have no annotation of their quantity. A source needs to define it (a standard, a published protocol or an annotated set), and then the value can be set against it and its class becomes A, B or D.
2. **Decouple the coupled parameters.** After the nested sweeps of 5c and 5d, 17 rows are `no response` (the candidate values change almost no out-of-fold track), 13 are `underpowered` (a gain shows but its 90 % half-width is above 0.005) and 9 are `swept, unstable` (not stable in the folds, or blocked by a gate). Fields that act together need a joint design with more tracks that have the truth, and the front fields that feed the Semantic Tone model need to be told apart from the ones that do not (section 4 lists where a later model may find room).
3. **More genres and public data.** The data of this PR is Ballroom, GTZAN (pseudo-groups), ASAP, SMD and a small corpus; the SMD live note truth is solo piano. A public set per missing quantity (drums, sections, non-piano onsets, other meters) would let the `no truth` and `underpowered` rows get a protocol, with the folds and hashes of the current `split.json` kept as they are and the new data held apart as a second manifest.

Any of these is a separate pull request, and none is needed to merge this one.
