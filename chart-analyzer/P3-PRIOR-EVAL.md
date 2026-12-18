# P3-PRIOR-EVAL: calibration of the semantic prior (viz-arch phase 3b, TASK-4.39)

This report is the data and protocol behind the class D rows of `chart-analyzer/PARAMS.md`
(`prior_min_conf`, `drum_clear_upper`, `prior_drum_atten_max`, `drum_w_min_ambig`) and behind the
constants of `database/src/actions/semantic_tone.rs` (`semantic_prior_from_probs`,
`PRIOR_CALIBRATION_VERSION = "p3b-solo-2"` (section 10)).

## 1. What was done, and the rule that kept it honest

- The model is `semantic_tone_285d_fp16.bin` (SHA-256 `5bd74a8b…cdd0`), run by the same pipeline as the
  library scan: `analysis::analyze_audio(1024, 512)`, `compat_v1`, `assemble_semantic_tone_285`,
  `model.predict`, `logits_to_thresholded_probs`. `database/examples/dump_semantic_tone.rs` writes the
  raw result of each track and, through `semantic_prior_from_probs` (the function the database path
  calls), the `eval --priors` lines. The evaluation and the runtime cannot drift apart.
- Every choice was made on the **864-dev** split only. The 888-test split was not read, run or
  looked at before the code, the constants, the parameters and the switches were committed
  (section 9).
- **Overlap of the model's training corpus with these corpora: `unknown`.** The repository has no
  training manifest bound to the SHA-256 above. Nothing here says the model never saw Ballroom, GTZAN,
  ASAP, SMD or the prototype corpus; the numbers are the ones of a fixed model on these corpora, and
  say nothing about music outside them.

## 2. Labels, and what they can and cannot show

The only truth of the evaluation about drums is the cell tag (`chart-analyzer/examples/support/data.rs`):
`yes` (Ballroom but the two waltz cells, GTZAN disco/hiphop/metal/pop/reggae/rock, corpus built),
`no` (ASAP, SMD, GTZAN classical, corpus rubato, the owner's listed tracks) and `unknown`. On dev that is
535 `yes`, 98 `no` and 231 `unknown`. Limits that matter:

1. **The `no` class is classical and piano music.** Any signal that says "classical or piano" separates it,
   and a drumless pop or ambient track is not in the set. A head that does well here is shown to find
   solo piano and classical music, not drumlessness in general.
2. **The `yes` label may be noisy.** Ballroom tags every track of a cell as drums; for several "Tango"
   tracks (`StrictlyDancing_Tango`, `Step_By_Step`, `Ballroom_Classics`) the model gives a no-kit
   probability of 0.9 or more. Either the label or the model is wrong for them; nobody listened to them for
   this report, so the "yes-loss" below may be partly label noise and may be partly the model's error. The
   hard gate of section 5 is the one that uses the labels as given.
3. There is **no labelled beatless positive** in dev: 13 of 864 tracks have neither a beat nor an onset
   reference, and none of them is marked beatless.

## 3. Grouped five-fold protocol

- Folds are 5, balanced by track count and by the number of `no` tracks, and a **group is never split**:
  the groups are those of `split.json` (ASAP piece, Ballroom album, corpus loop pack, SMD piece).
- **GTZAN has no reliable group.** `split.json` gives each GTZAN track its own group, and GTZAN is known
  to repeat artists. They were isolated as pseudo-groups of ten consecutive file numbers inside a genre
  (`blues.0003x` together), which keeps adjacent files of one album in one fold but proves nothing about
  artists. Every GTZAN number below is reported apart, and no decision rests on GTZAN alone.
- A calibration is fitted on the labelled tracks of four folds and applied to the fifth; the five
  held-out predictions are the **out-of-fold (OOF)** priors. The OOF priors went through the whole
  `eval`/`plan_eval` gate (section 5, run `f_oof`) as the honest dev estimate. The shipped constants are
  the fit on all labelled dev tracks (run `f_some`, in sample on dev by construction); they are the ones
  the 888-test run uses.
- Parameter choices (section 5) are a handful of values from small grids, picked on dev with the gate
  below; they are not out of fold, and the report says so where it matters.

## 4. Heads

`SemanticPrior` has seven heads. After phase 3b only `acoustic_solo` is made; the other six are `None`
(`semantic_prior_from_probs`). `prior_w_drum_presence` stays 1 and `prior_w_instrumental` 0, and no head
feeds them.

### 4.1 Out-of-fold results of the `acoustic_solo` head

Five grouped folds (section 3), fitted on the labelled tracks of four folds, scored on the fifth; the
loss `L` is the song-level weight loss of section 4.2 at the shipped parameters (attenuation 0.7, floor 0.3,
minimum confidence 0.8). 633 of 864 dev tracks are labelled (`yes` or `no`).

| fold | tracks | labelled | no-drum | AUC | ECE | L |
|---:|---:|---:|---:|---:|---:|---:|
| 0 | 171 | 104 | 20 | 0.991 | 0.070 | 0.124 |
| 1 | 208 | 158 | 11 | 1.000 | 0.025 | 0.113 |
| 2 | 164 | 133 | 22 | 0.986 | 0.047 | 0.352 |
| 3 | 151 | 137 | 25 | 0.997 | 0.055 | 0.324 |
| 4 | 170 | 101 | 20 | 0.990 | 0.065 | 0.295 |
| all (OOF) | 864 | 633 | 98 | 0.994 | 0.044 | 0.258 |

With no prior `L` is 0.551; at the shipped parameters the OOF prior has yes-loss 0.009 and no-drum
weight 0.249 (the two terms of `L`).

Coefficients of the logistic (raw scale: intercept, logit of the strongest solo tag, logit of
`genre:classical`, `acousticness`, logit of the strongest drum tag). The shipped row is the fit on all
labelled dev tracks:

| fit | intercept | solo | classical | acousticness | drum |
|---|---:|---:|---:|---:|---:|
| fold 0 | -1.201 | 0.480 | 1.369 | 1.849 | -1.110 |
| fold 1 | -2.655 | 0.417 | 1.222 | 3.429 | -1.116 |
| fold 2 | -3.548 | 0.650 | 1.235 | 4.511 | -1.060 |
| fold 3 | -2.986 | 0.341 | 1.254 | 4.163 | -1.111 |
| fold 4 | -3.335 | 0.097 | 1.384 | 4.263 | -1.185 |
| **all (shipped)** | **-2.488** | **0.395** | **1.353** | **3.301** | **-1.188** |

The classical and drum weights are stable over the folds; the intercept, solo and acousticness weights move
by a wide margin, which is why the head is only trusted at the top of its range.

Reliability (OOF probability of no kit against the labelled outcome):

| OOF P(no kit) | tracks | share with no kit | mean probability |
|---|---:|---:|---:|
| [0.0, 0.1) | 464 | 0.00 | 0.01 |
| [0.1, 0.3) | 38 | 0.08 | 0.18 |
| [0.3, 0.5) | 16 | 0.12 | 0.38 |
| [0.5, 0.7) | 10 | 0.30 | 0.64 |
| [0.7, 0.9) | 19 | 0.32 | 0.81 |
| [0.9, 1.0] | 86 | 0.98 | 0.99 |

By dataset (labelled tracks):

| dataset | tracks | no kit | AUC | ECE |
|---|---:|---:|---|---:|
| Ballroom | 265 | 1 | 0.992 | 0.110 |
| GTZAN | 309 | 51 | 0.999 | 0.025 |
| corpus | 15 | 2 | 1.000 | 0.055 |
| ASAP | 19 | 19 | one class | 0.001 |
| SMD | 25 | 25 | one class | 0.004 |
| in the ambiguous band | 113 | | 0.974 | 0.163 |

Mean song-level drum weight of the tracks in the ambiguous band, by cell and label (shipped parameters,
OOF heads): ASAP `no` 0.30 (11 tracks), GTZAN classical `no` 0.41 (22), SMD `no` 0.31 (13); drum-labelled:
Ballroom `yes` 0.92 (55), GTZAN rock `yes` 0.96 (9), corpus `yes` 0.98 (1); `unknown`: Ballroom 0.71 (52),
GTZAN jazz 0.89 (16), GTZAN country 0.97 (13), GTZAN blues 0.97 (5), corpus 0.55 (3).

### 4.2 acoustic_solo: kept, rebuilt

The placeholder made the head from the strongest of piano / acoustic guitar / classical guitar times
`1 - drum`, with a fixed confidence of 0.7. Rebuilt as the probability of no drum kit, a logistic of four
named signals (logit of the strongest solo-instrument tag, of `genre:classical`, of the strongest drum tag,
and the `acousticness` tone; missing tag = 0.02 floor, since a tag under 0.05 is not stored), class balanced,
L2 with C = 1, and a confidence of `max(p, 1 - p)`. Ablation, OOF, 633 labelled tracks, **every row at the
shipped parameters** (attenuation 0.7, floor 0.3, minimum confidence 0.8):

| signals | AUC all | AUC in the ambiguous band | ECE all | L | yes-loss | no-drum weight |
|---|---:|---:|---:|---:|---:|---:|
| solo tag only | 0.952 | 0.928 | 0.121 | 0.333 | 0.008 | 0.325 |
| + classical genre | 0.987 | 0.960 | 0.061 | 0.271 | 0.014 | 0.257 |
| + acousticness | 0.990 | 0.970 | 0.057 | 0.265 | 0.015 | 0.250 |
| **+ drum tag (shipped)** | 0.994 | 0.974 | 0.044 | **0.258** | 0.009 | 0.249 |
| shipped + instrumentalness | 0.994 | 0.973 | 0.044 | 0.259 | 0.009 | 0.249 |
| shipped + energy | 0.995 | 0.971 | 0.039 | 0.255 | 0.008 | 0.247 |
| shipped + danceability | 0.995 | 0.971 | 0.034 | 0.265 | 0.010 | 0.256 |
| no prior | | | | 0.551 | | |

`L` is the song-level weight loss: the mean over drum-labelled tracks of `1 - w` plus the mean over
no-drum tracks of `w`, `w` the fused `drum_weight` (reproduced offline exactly for 864 of 864 tracks). The
same shipped signals at the parameters that were in use earlier give other values and are not comparable: 0.196 at
(attenuation 0.85, floor 0.15, minimum confidence 0.8, a point that fails the gate, section 5), and 0.264 at
(0.7, 0.25, 0.5). The placeholder head has confidence 0.7, which the minimum confidence of 0.8 rejects, so at
the shipped parameters it does nothing (L 0.551).

Energy lowers `L` by 0.003 and was not taken: that is within the spread of the folds (0.11 to 0.35) and the
signal is not tied to drums. The drum tag was taken because it lowers the damage on drum-labelled tracks
(yes-loss 0.015 to 0.009 with `acousticness` already in) and is the head's original idea (solo and no kit).
The ECE of the ambiguous band stays high (0.16) because of the noisy Ballroom labels.

Reliability is poor in the middle (probability 0.5 to 0.9 is right in 30 % to 32 % of the labelled tracks)
and excellent at the top (0.9 and above: 98 %), which is why `prior_min_conf` is 0.8: the analysis believes
a head only when it is at least 80 % sure either way.

### 4.3 drum_presence: dropped (head is `None`)

The strongest drum tag has an AUC of 0.646 for drums on dev (0.696 in the band); `drum_machine`, `808`
and `percussion` are at chance (a classical orchestra gets "percussion"). A missing drum tag is no sign of
no drums: of the 39 labelled tracks with no drum tag at all, 31 have drums and 8 have none (the base rate).
So the old "no tag" confidence (`PRIOR_CONF_ABSENT`, 0.45, rejected on purpose) is removed with the head.
Adding the head (the strongest drum tag, confidence 0.8) to the fusion raised the loss `L`: at the shipped
parameters 0.258 with no weight, 0.297 at weight 0.25 and 0.335 at weight 1.

### 4.4 instrumental: dropped (`prior_w_instrumental = 0`, head `None`)

Instrumentalness has an AUC of 0.883 for "no drums" on all labelled tracks, which is only the
classical/piano confound. Within-genre, where a drum label could differ, there is nothing to test:
among the non-classical GTZAN tracks only 3 are `no` (AUC 0.39, wrong way). Adding it to the head changes
`L` by 0.001 (0.259 against 0.258). No net gain is shown: not enabled.

### 4.5 beatless_hint: dropped (`None`)

There is no labelled beatless track in dev (13 of 864 tracks have neither a beat nor an onset reference, none
is marked beatless), so there is no benefit to measure. The candidate signal (the strongest of
`genre:ambient`, `genre:drone`, `mood:soundscape`, `mood:meditative`, `mood:ambiental`, `genre:new_age`)
at 0.5 or more fires on 44 of the 864 tracks (5.1 %): Ballroom 24, GTZAN 11 and ASAP 2, all with a
beat annotation in the manifest, and corpus 5 and SMD 2, which the manifest does not annotate with beats
(their reference comes from the corpus loader and the SMD onsets, not checked here per track). At 0.3 it fires
on 144 (16.7 %). Each would have lost beat confidence for nothing. The beatless sweep of the visualizer tests
stays a synthetic check of the fade; `prior_beatless_atten` stays class E and inert.

### 4.6 tempo_hint_bpm: dropped (`None`)

Hint = the OOF median true tempo of the track's top model genre (genres with at least 8 training tracks).
Of 214 tracks with an octave-wrong tempo and a hint, the hint is nearer the true octave in 108 and the wrong
one in 106 (a coin); of 504 tracks that are right, the hint is nearer an octave neighbour in 79 (16 %).
No gain: not enabled. The `prior_tempo_*` rows stay class E and inert.

## 5. Parameters of the fusion and the double gate on dev

The song-level weight offline model reproduces the analysis's `drum_weight` exactly (864 of 864), so the
mapping was studied offline and then confirmed with `eval` + `plan_eval` (about a minute for a run).
The ambiguous band is `drum_b = 0.0458 <= m <= drum_clear_upper = 0.1176`; 113 labelled dev tracks fall in it
(67 `yes`, 46 `no`). The fusion can only lower the weight there.

The hard gate that decided the parameters is the one of `eval compare`: no drum-tagged track may keep less
than 50 % of its low+mid+high events per second (plan-v4). All runs below are `--split dev` against
`base/eval`, in `/Volumes/SSD2T2/tmp/viz-arch/p3b/runs/<run>`; a run's attenuation and floor are what its
script (`sweep1.sh`, `sweep2.sh`, `gate2.sh`) passed with `--set`. The minimum confidence is **not** in
`run_meta.json` and no script sets it: it was the default of the build of that day. Runs:

| run | priors | attenuation | floor | clear upper | gate | drum tracks under 50 % | ASAP phantom low Δ | GTZAN classical phantom low Δ | SMD phantom low Δ |
|---|---|---:|---:|---:|---|---:|---:|---:|---:|
| `placeholder` | 3a placeholder head | default | default | default | pass | 0 | -0.28 | -0.03 | -0.33 |
| `oof_solo_default` | OOF, three signals | default | default | default | pass | 0 | -2.02 | -0.99 | -1.29 |
| `s1` | OOF, three signals | 1.0 | 0.0 | default | FAIL | 9 | -4.11 | -2.67 | -2.58 |
| `s2` | OOF, three signals | 0.85 | 0.1 | 0.15 | FAIL | 6 | -4.11 | -2.63 | -2.59 |
| `s3` | OOF, three signals | 1.0 | 0.0 | 0.15 | FAIL | 14 | -4.16 | -3.16 | -2.74 |
| `s4` | OOF, three signals | 0.85 | 0.1 | default | FAIL | 4 | -4.06 | -2.31 | -2.44 |
| `g1` | all-dev fit, four signals | 0.6 | 0.4 | default | pass | 0 | -1.06 | -0.52 | -0.88 |
| **`g2` = `f_some`** | all-dev fit, four signals | **0.7** | **0.3** | default | **pass** | 0 | **-2.10** | **-1.08** | **-1.39** |
| `g3` | all-dev fit, four signals | 0.85 | 0.4 | default | pass | 0 | -1.06 | -0.61 | -0.89 |
| `g4` | all-dev fit, four signals | 0.85 | 0.5 | default | pass | 0 | -0.47 | -0.24 | -0.53 |
| `f_oof` | OOF, four signals | 0.7 | 0.3 | default | pass | 0 | -2.09 | -1.05 | -1.38 |

"default" is the default of that build: for `placeholder` and `oof_solo_default` the 3a values (0.7, 0.25,
0.1176, minimum confidence 0.5); `s1` to `s4` carry their own attenuation, floor and clear upper (the
unset ones are the 3a defaults, the minimum confidence is not recorded); `g1` to `g4` and `f_*` are taken to have run with the
shipped minimum confidence 0.8 (the same build family; not recorded either). The Tango
runs that failed an earlier first attempt (attenuation 0.85, floor 0.15, minimum confidence 0.8: two Tango
tracks, `Albums-Step_By_Step-05` and `Albums-StrictlyDancing_Tango-05`) were overwritten by `gate2.sh` into
`f_some` and are not kept as a run; the sweeps `s2` and `s4` show the same floor failing. `f_some` and `g2` make the
same chart (equal `chart_fnv` for 864 of 864 tracks).

The shipped point is the strongest no-drum gain of those that pass the gate; `g3` (0.85 / 0.4) also passes
and gains as little as `g1`, so with a floor of 0.4 the attenuation does not matter, and with 0.3 the
attenuation of 0.7 already keeps the weight of a track whose evidence is a coin toss above 0.3. Attenuation
and floor were chosen together; neither was swept alone. The minimum confidence of 0.8 was set from the
reliability table (section 4.1), not from a sweep of it.

`drum_clear_upper` stays 0.1176: about 88 % of the drum-tagged dev tracks measure above it, and 0.15 or 0.2
touched more drum tracks for a small gain (`s2` and `s3`, with floors that fail the gate, so the effect of 0.15
alone was not separated). The two Tango tracks that fail at low floors are tracks the model calls drumless (section 2); the report
does not claim whether they have drums.

A side effect of the confidence: the head's confidence is `max(p, 1 - p)`, so even a track the head thinks
has a kit (`p` of no kit = 0.2, confidence 0.8, just accepted) has its weight lowered in the ambiguous band
by `0.7 * 0.8 * 0.2 = 11 %`. That is what moved the dev Ballroom Tango cell from a mean weight of 1.000 to
0.912 (section 8): no phantom-event gain, only a small loss in a cell the labels say has drums.

## 6. Tier 2 quantisation (decides `TIER2_QUANTIZATION_VERIFIED`)

`Decimal::from_f32` rounds each of the 61 stored values. Independent run on 100 dev tracks spread over the
corpora (52 GTZAN, 40 Ballroom, 4 corpus, 2 ASAP, 2 SMD; `dump_semantic_tone --mode quant`, fresh
`analyze_audio` against the same 61 values through `Decimal`, one decode):

| measure | result |
|---|---|
| tracks checked, failed | 100, 0 |
| thresholded tag sets that differ | **0** of 100 |
| priors that differ (heads, values and confidences within 1e-4) | **0** of 100 |
| worst `rune_61` relative change | 3.5e-7 |
| worst tag probability change | 5.4e-7 |
| worst tone change | 2.1e-7 |
| priors not bit-identical (`quant_dev100.jsonl`, `prior_exactly_equal` false) | 99 of 100, all inside 1e-4 (largest tag probability change 5.4e-7) |

`database/tests/semantic_prior.rs::tier2_decimal_quantisation_keeps_thresholded_predictions` repeats it
through real SQLite (`media_analysis` written and read by `complete_rune_61`) on 40 dev tracks when the
weights are there (`SEMANTIC_TONE_MODEL_PATH`, or the Git LFS file) and the eval data are (`RUNE_EVAL_DATA`,
`SEMANTIC_TONE_QUANT_TRACKS`); it fails if the switch is on and the check does not hold, and skips without
them: a checkout without the Git LFS weights does not re-check it. The offline `quant` mode also compares
what the analysis would believe (`sanitize` with `prior_min_conf`), so a head crossing 0.8 between the two
is a difference however small. `TIER2_QUANTIZATION_VERIFIED = true` records this fact only. A probability
that sits within 1e-6 of 0.05 can still flip a tag: none of the 100 did.

**Tier 2 is off at runtime: `TIER2_RUNTIME_ENABLED = false`.** The app scan writes only `fallback_61d`
rows, so Tier 2 would apply to nearly every track, at +100 % CPU and 4 to 6 times the peak memory (section 7),
and its prediction is not stored. Turning it on needs a background write of the `full_285d` row (then it is
Tier 1) or a decode shared with the scan. Tier 2 also needs the model to be the calibrated one
(`CALIBRATED_MODEL_SHA256`, as Tier 1 does).

## 7. Cost (release build, one thread, `/usr/bin/time -l`, 60 dev tracks spread over the corpora, 3057 s of audio)

| step | result |
|---|---|
| offline second pass (decode, `compat_v1`, 285-D, predict) | mean 418 ms, median 221 ms, p95 2643 ms per track; process peak RSS 172 MB |
| `analyze_audio(1024, 512)` | mean 13 ms, p95 63 ms |
| chart analysis, no prior | user CPU 24.87 s (mean of 3 runs), peak RSS 42 to 46 MB |
| **Tier 1** (stored row, `analyze_with_prior`) | user CPU 24.82 s (mean of 3 alternating runs): **-0.2 %**, peak RSS 41 to 43 MB |
| **Tier 2** (stored `rune_61`, decode + `compat_v1` + 285-D + predict, `analyze_with_prior`) | user CPU 49.68 s: **+100 %**, peak RSS 171 MB (4x) |
| the three longest dev tracks (about 12 min each), no prior / Tier 1 / Tier 2 | RSS 60 / 60 / 347 MB |

Tier 1 meets the "backend cost at most +2 %" condition. Tier 2 does not: it costs as much CPU again as the
chart analysis itself, and 4 to 6 times the memory (171 MB on the sample, 347 MB on 12 min tracks), once per
track without a cached row, and it is off at runtime (section 6).

**Tier 1 end to end, through SQLite** (`dump_semantic_tone --mode bench --bench e2e-tier1 --reps 3`, log
`/Volumes/SSD2T2/tmp/viz-arch/p3b/perf_e2e_tier1.log`, same 60 tracks, release build). The 60 `full_285d`
rows are written into an in-memory SQLite library through `upsert_semantic_tone_prediction` (the model SHA of
the calibration), and per track the real `resolve_semantic_prior` (indexed query, row parse, prior) and
`analyze_file_with_prior` are timed against the pure analysis, one after the other, the order alternating, 3
repetitions; every resolution is checked to be Tier 1 with a prior. The example exits non-zero when the
overhead is above 2 %. The budget is held on the **best repetition of each track** (a load spike of the
machine falls on one repetition); the totals over all repetitions are reported too.

| measure (final run) | result |
|---|---|
| pure analysis, best repetitions (60 tracks) | 25.625 s |
| Tier 1 (resolution + analysis with the prior), best repetitions | 25.638 s |
| **overhead on the best repetitions (the gate)** | **+0.05 %** (budget 2 %, exit code 0) |
| overhead on the totals of all 180 runs | -0.25 % (79.14 s against 78.94 s) |
| resolution alone (SQL query + parse), 180 runs | 38 ms total, 0.21 ms per track |
| process peak RSS | 60 MB |

The bench was run four times in all, with different code at the time of the first three: an early version that
gated on the totals gave +0.11 % (resolution 22.8 ms) and, run again as the first step of the final gate
script, +2.50 % (74.80 s against 76.0 s, resolution 24.5 ms: 0.03 % of the time), which failed the gate on a
machine that was busy with something else; the resolution is the only thing Tier 1 adds, and it is 0.03 % to
0.05 % of the analysis. That failed run is why the gate now uses the best repetition. A single timing of a 150 s
loop on a shared laptop has a spread of about 2 %: the figure to trust is the resolution cost.

The earlier bench (`--bench tier1`, 24.82 s against 24.87 s) skipped the SQL query; the two agree. The `eval` column
`cpu_per_minute` is not a measure of this: runs differ by 20 % from machine load alone.

## 8. Dev gate of the final configuration (864 dev, `--split dev`)

`prior = None`: `eval compare` against `base/eval` (Phase 0, `ae587d38e`): **0 of 864 chart bytes differ**,
`RESULT: PASS`; `plan_eval compare` against `base/plan`: every plan metric identical (only the recorded `prior_mode` field differs). `prior = Some` (all-dev fit, run
`f_some`): `RESULT: PASS`, no drum-tagged track under half of its events, no tempo class changed, beat
agreement 1.000 on every drum cell. Gain: the phantom events of the no-drum cells fall (asap/piano-classical
phantom low -2.10, mid -1.64, high -0.70; SMD low -1.39, mid -0.94, high -0.40 with the harmonic onset F
+0.045; GTZAN classical -1.08, -0.60, -0.45; all with intervals that exclude 0).

Per cell (`*`: the bootstrap interval excludes 0; plan columns are per-cell means of the paired difference):

| cell | tracks | chart bytes differ | mean drum weight base→new | Δ beat F | Δ phantom low | Δ phantom mid | Δ phantom high | Δ onset F harmonic | plan Δ hits/min | plan Δ effects/min |
|---|---:|---:|---|---|---|---|---|---|---|---|
| asap/piano-classical | 19 | 19 of 19 | 0.579 → 0.174 | +0.000 | -2.096* | -1.640* | -0.696* | – | -1.503 | +0.000 |
| ballroom/ChaChaCha | 53 | 1 of 53 | 1.000 → 0.999 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Jive | 31 | 0 of 31 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Quickstep | 41 | 7 of 41 | 1.000 → 0.996 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Rumba-American | 5 | 1 of 5 | 1.000 → 0.997 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Rumba-International | 24 | 5 of 24 | 1.000 → 0.987 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Rumba-Misc | 20 | 9 of 20 | 0.950 → 0.934 | +0.000 | -0.063 | -0.031 | -0.031 | – | +0.000 | +0.000 |
| ballroom/Samba | 41 | 2 of 41 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Tango | 50 | 11 of 50 | 1.000 → 0.912 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/VienneseWaltz | 33 | 12 of 33 | 0.727 → 0.614 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Waltz | 54 | 29 of 54 | 0.611 → 0.406 | +0.000 | – | – | – | – | +0.756 * | +0.000 |
| corpus/built | 13 | 1 of 13 | 1.000 → 0.997 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| corpus/real | 11 | 3 of 11 | 0.909 → 0.785 | – | – | – | – | – | -0.057 | +0.000 |
| corpus/rubato | 2 | 2 of 2 | 0.000 → 0.000 | – | -0.134 | +0.000 | +0.000 | – | -0.594 (n<4) | +0.000 (n<4) |
| gtzan/blues | 46 | 8 of 46 | 0.761 → 0.758 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/classical | 48 | 30 of 48 | 0.625 → 0.347 | +0.000 | -1.081* | -0.600* | -0.445* | – | -0.667 | +0.000 |
| gtzan/country | 45 | 9 of 45 | 0.978 → 0.965 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/disco | 42 | 1 of 42 | 0.976 → 0.976 | +0.000 | +0.000 | -0.067 | -0.267 | – | +0.000 | +0.000 |
| gtzan/hiphop | 47 | 0 of 47 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/jazz | 42 | 15 of 42 | 0.714 → 0.660 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/metal | 44 | 0 of 44 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/pop | 41 | 2 of 41 | 0.951 → 0.951 | +0.000 | -0.250 | -0.083 | -0.083 | – | +0.146 | +0.000 |
| gtzan/reggae | 43 | 1 of 43 | 1.000 → 0.999 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/rock | 44 | 8 of 44 | 1.000 → 0.992 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| smd/piano-onsets | 25 | 25 of 25 | 0.520 → 0.160 | – | -1.386* | -0.935* | -0.400* | +0.045* | +1.650 | +0.000 |

Out-of-fold priors (run `f_oof`), the honest dev estimate:

| cell | tracks | chart bytes differ | mean drum weight base→new | Δ beat F | Δ phantom low | Δ phantom mid | Δ phantom high | Δ onset F harmonic | plan Δ hits/min | plan Δ effects/min |
|---|---:|---:|---|---|---|---|---|---|---|---|
| asap/piano-classical | 19 | 19 of 19 | 0.579 → 0.175 | +0.000 | -2.092* | -1.636* | -0.695* | – | -1.503 | +0.000 |
| ballroom/ChaChaCha | 53 | 1 of 53 | 1.000 → 0.998 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Jive | 31 | 0 of 31 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Quickstep | 41 | 7 of 41 | 1.000 → 0.996 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Rumba-American | 5 | 1 of 5 | 1.000 → 0.998 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Rumba-International | 24 | 4 of 24 | 1.000 → 0.992 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Rumba-Misc | 20 | 9 of 20 | 0.950 → 0.934 | +0.000 | -0.063 | -0.031 | -0.031 | – | +0.000 | +0.000 |
| ballroom/Samba | 41 | 2 of 41 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Tango | 50 | 9 of 50 | 1.000 → 0.924 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/VienneseWaltz | 33 | 12 of 33 | 0.727 → 0.617 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Waltz | 54 | 31 of 54 | 0.611 → 0.395 | +0.000 | – | – | – | – | +0.756 * | +0.000 |
| corpus/built | 13 | 1 of 13 | 1.000 → 0.998 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| corpus/real | 11 | 3 of 11 | 0.909 → 0.785 | – | – | – | – | – | -0.086 | +0.000 |
| corpus/rubato | 2 | 2 of 2 | 0.000 → 0.000 | – | -0.134 | +0.000 | +0.000 | – | -0.594 (n<4) | +0.000 (n<4) |
| gtzan/blues | 46 | 8 of 46 | 0.761 → 0.757 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/classical | 48 | 30 of 48 | 0.625 → 0.356 | +0.000 | -1.055* | -0.590* | -0.427* | – | -0.625 | +0.000 |
| gtzan/country | 45 | 7 of 45 | 0.978 → 0.969 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/disco | 42 | 1 of 42 | 0.976 → 0.976 | +0.000 | +0.000 | -0.033 | -0.200 | – | +0.000 | +0.000 |
| gtzan/hiphop | 47 | 0 of 47 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/jazz | 42 | 13 of 42 | 0.714 → 0.672 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/metal | 44 | 0 of 44 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/pop | 41 | 2 of 41 | 0.951 → 0.951 | +0.000 | -0.233 | -0.067 | -0.083 | – | +0.146 | +0.000 |
| gtzan/reggae | 43 | 1 of 43 | 1.000 → 0.999 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/rock | 44 | 8 of 44 | 1.000 → 0.992 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| smd/piano-onsets | 25 | 25 of 25 | 0.520 → 0.160 | – | -1.383* | -0.932* | -0.400* | +0.045* | +1.650 | +0.000 |

## 9. Single run on the 888-test split

Run once, at commit `48bdf814a` (clean tree), with the constants of section 4 to 6 and no change after
the result. The test has no Phase 0 base, so the `prior = None` run is its own baseline (the dev `None`
run was byte-identical to the base, section 8). Priors come from `dump_semantic_tone --split test`
(`test_priors.jsonl`, 888 tracks). Tempo and beat grid: unchanged in 888 of 888 tracks.

**Result: `eval compare` RESULT: FAIL (1 drum-tagged track).** The dev gate passed, the test gate did not:

| cell | track | events/s low/mid/high, none | with prior | drum weight |
|---|---|---|---|---|
| ballroom/Rumba-Misc | `Media-103911.wav` | 3.71 / 2.71 / 1.45 | 1.23 / 1.38 / 0.98 (33 % / 51 % / 68 %) | 0.391 |

The model says no kit with probability 0.93 (`genre:classical` 0.83, piano 0.64, acousticness 0.79); the track
measures inside the ambiguous band. The label is `yes` (the cell is tagged with drums). Either the label is
wrong or the model is: nobody listened to this track for this report, so the FAIL is not put down to label
noise. The gate takes the label as given, and the prior cost this one track more than half of its low events. The other tracks that lost
events (7 Waltz, 1 Viennese Waltz, 1 GTZAN country, 1 GTZAN jazz) are in cells with no drum label and do not
decide the gate; the Waltz cells are tagged `unknown`.

Not done, by the protocol: changing the floor, the attenuation or the minimum confidence to pass this track
(the numbers of section 5 say a floor of 0.5 would, at a cost of most of the gain), and re-running. The
choice is the owner's (see the decision note in the hand-off).

Per cell (`*`: the bootstrap interval excludes 0; plan columns are paired differences per cell):

| cell | tracks | chart bytes differ | mean drum weight base→new | Δ beat F | Δ phantom low | Δ phantom mid | Δ phantom high | Δ onset F harmonic | plan Δ hits/min | plan Δ effects/min |
|---|---:|---:|---|---|---|---|---|---|---|---|
| asap/piano-classical | 20 | 20 of 20 | 0.550 → 0.166 | +0.000 | -2.097* | -1.534* | -0.591* | – | -3.106 | +0.000 |
| ballroom/ChaChaCha | 54 | 1 of 54 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Jive | 29 | 0 of 29 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Quickstep | 40 | 3 of 40 | 1.000 → 0.998 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Rumba-American | 2 | 2 of 2 | 1.000 → 0.992 | +0.000 | – | – | – | – | +0.000 (n<4) | +0.000 (n<4) |
| ballroom/Rumba-International | 24 | 6 of 24 | 1.000 → 0.988 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Rumba-Misc | 20 | 11 of 20 | 0.950 → 0.901 | +0.000 | +0.000 | +0.000 | +0.000 | – | +0.661 | +0.000 |
| ballroom/Samba | 42 | 1 of 42 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Tango | 36 | 6 of 36 | 0.972 → 0.922 | +0.000 | -0.472 | -0.535 | -0.283 | – | +0.000 | +0.000 |
| ballroom/VienneseWaltz | 32 | 15 of 32 | 0.875 → 0.730 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| ballroom/Waltz | 54 | 32 of 54 | 0.537 → 0.385 | +0.000 | – | – | – | – | +0.035 | +0.000 |
| corpus/built | 11 | 0 of 11 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| corpus/real | 10 | 1 of 10 | 1.000 → 0.939 | – | – | – | – | – | +0.000 | +0.000 |
| corpus/rubato | 2 | 2 of 2 | 0.000 → 0.000 | – | -0.441 | -0.045 | -0.015 | – | -1.188 (n<4) | +0.000 (n<4) |
| gtzan/blues | 54 | 14 of 54 | 0.963 → 0.947 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/classical | 51 | 42 of 51 | 0.353 → 0.115 | +0.000 | -1.245* | -0.639* | -0.554* | – | +0.627 | +0.000 |
| gtzan/country | 53 | 9 of 53 | 0.962 → 0.943 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/disco | 51 | 0 of 51 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/hiphop | 45 | 0 of 45 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/jazz | 44 | 18 of 44 | 0.682 → 0.660 | +0.000 | – | – | – | – | +0.318 | +0.000 |
| gtzan/metal | 47 | 0 of 47 | 1.000 → 1.000 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/pop | 43 | 1 of 43 | 1.000 → 0.998 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/reggae | 43 | 2 of 43 | 1.000 → 0.998 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| gtzan/rock | 56 | 5 of 56 | 1.000 → 0.996 | +0.000 | – | – | – | – | +0.000 | +0.000 |
| smd/piano-onsets | 25 | 25 of 25 | 0.520 → 0.157 | – | -1.554* | -1.092* | -0.435* | +0.057* | -0.003 | +0.000 |


No-drum cells gain as on dev: ASAP phantom low -2.10, mid -1.53, high -0.59; SMD -1.55, -1.09, -0.44 with the
harmonic onset F +0.057; GTZAN classical -1.25, -0.64, -0.55 (all `*`). Drum cells: beat F is unchanged
everywhere; the one drum cell whose weight moves visibly is Ballroom Tango (mean weight 0.972 to 0.922, 6 of 36 tracks
changed, phantom -0.47 / -0.54 / -0.28, no interval excludes 0), for the reason given at the end of section 5.
Two drum cells have too few paired tracks to be gated: Rumba-American (n = 2) and corpus rubato (n = 2, a
no-drum cell).

## 10. Limitations

- Training-corpus overlap is `unknown`; the numbers are not a claim of generalisation to other music.
- Drum labels come from the cell, not from listening. `no` is classical or piano only; `yes` may be wrong in the
  Ballroom Tango and Rumba cells for tracks the model calls drumless. The 888-test failure is such a track:
  whether its label or the model is wrong is not known, and the labels cannot settle the cases near the gate.
- GTZAN has no reliable group; its folds are pseudo-groups.
- Parameters are chosen on dev with the hard gate; only the head coefficients are cross-validated.
- The no-drum evidence is classical/piano-shaped. Drumless pop, ambient and a-cappella music have no label in
  any split, so the benefit for them is not measured; the head may also lower the drum weight of an
  acoustic recording with a soft kit (the 888-test track).
- Tier 2 costs +100 % CPU and 4 to 6 times the memory (section 7), is not stored, and is off at runtime
  (`TIER2_RUNTIME_ENABLED = false`); only Tier 1 meets the +2 % bound.
- Tier 1 and Tier 2 read a row only if it is of the calibrated model (`CALIBRATED_MODEL_SHA256`); another
  model with the same vocabulary gets no prior.
- Only the `acoustic_solo` head is on. `prior_w_instrumental`, the tempo and beatless parameters stay class E
  and inert.

## 10. Refit on Semantic Tone V2 (`p3b-solo-2`)

The model is now `semantic_tone_285d_fp16.bin` with SHA-256 `fc1346ae…10b2` (`CALIBRATED_MODEL_SHA256`). The
protocol of sections 3 to 5 was run again without change, on the **864-dev split only** (the 888-test split was
not read or run): the same pipeline (`dump_semantic_tone --mode extract`), the same grouped five folds
(`split.json` groups, GTZAN pseudo-groups of ten files), the same four signals, class balanced, L2 `C = 1`, and the
same fusion parameters (attenuation 0.7, floor 0.3, minimum confidence 0.8, `drum_clear_upper` 0.1176).
The baseline for the gate is a fresh `prior = None` run of the same build (chart bytes of the dev cells
are those of the C1 code, not of the Phase 0 base).

### 10.1 Out-of-fold result

| fold | tracks | labelled | no-drum | AUC | ECE |
|---:|---:|---:|---:|---:|---:|
| 0 | 171 | 104 | 20 | 0.998 | 0.060 |
| 1 | 208 | 158 | 11 | 0.998 | 0.028 |
| 2 | 164 | 133 | 22 | 0.988 | 0.026 |
| 3 | 151 | 137 | 25 | 0.989 | 0.065 |
| 4 | 170 | 101 | 20 | 0.993 | 0.085 |
| all (OOF) | 864 | 633 | 98 | 0.993 | 0.046 |

Offline song-level loss at the shipped parameters: `L` = 0.282 (yes-loss 0.012, no-drum weight 0.270); with no
prior `L` = 0.551. (V1: 0.258, 0.009, 0.249.) By dataset: Ballroom AUC 0.977, GTZAN 1.000, corpus 1.000; ASAP and SMD
are one class. Reliability: OOF P(no kit) of 0.9 or more is right for 93 % of 88 tracks (V1: 98 % of 86).

| coefficient | V1 (`p3b-solo-1`) | V2 (`p3b-solo-2`, shipped) |
|---|---:|---:|
| intercept | -2.488097 | -2.720776 |
| strongest solo tag (logit) | 0.394821 | 0.043916 |
| `genre:classical` (logit) | 1.353007 | 1.000315 |
| `acousticness` | 3.301296 | -0.532418 |
| strongest drum tag (logit) | -1.187730 | -1.616196 |

The V2 model separates the classes mainly by the classical and drum tags; the solo-tag and `acousticness` weights
are near zero and move in sign between folds (`acousticness` -0.91 to +0.53), so they carry no stable evidence.

### 10.2 Dev gate (`eval compare` against the fresh `prior = None` run, 864 dev)

- OOF priors and shipped priors (made by `semantic_prior_from_probs` through `dump_semantic_tone --mode priors`): both
  `RESULT: PASS`; no drum-tagged track under half of its events; no tempo class changed; beat agreement 1.000 on
  every drum cell; no drum cell has a significant change in phantom, onset or beat measures.
- No-drum gain, shipped (OOF in brackets), phantom events per second, intervals exclude 0: ASAP low -2.05 (-2.02),
  mid -1.59 (-1.56), high -0.68 (-0.68); SMD low -1.37 (-1.36), mid -0.91 (-0.90), high -0.39 (-0.39), harmonic onset F
  +0.040 (+0.039); GTZAN classical low -0.97 (-0.98), mid -0.59 (-0.60), high -0.41 (-0.41). (V1, section 8: ASAP -2.10,
  SMD -1.39, GTZAN classical -1.08.)
- Mean drum weight, shipped: ASAP 0.579 to 0.178, SMD 0.520 to 0.161, GTZAN classical 0.625 to 0.395; Ballroom Tango
  1.000 to 0.907, Waltz 0.611 to 0.407.
- The Unknown-cell list of tracks under half of their events (Waltz, Viennese Waltz, corpus/real) is reported only,
  as in V1; it has no drum label.

Overlap of the V2 training corpus with these corpora is still `unknown`.
