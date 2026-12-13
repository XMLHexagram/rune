# P3-PRIOR-EVAL: calibration of the semantic prior (viz-arch phase 3b, TASK-4.39)

This report is the data and protocol behind the class D rows of `chart-analyzer/PARAMS.md`
(`prior_min_conf`, `drum_clear_upper`, `prior_drum_atten_max`, `drum_w_min_ambig`) and behind the
constants of `database/src/actions/semantic_tone.rs` (`semantic_prior_from_probs`,
`PRIOR_CALIBRATION_VERSION = "p3b-solo-1"`).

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
2. **The `yes` label is noisy.** Ballroom tags every track of a cell as drums; several "Tango" albums
   (`StrictlyDancing_Tango`, `Step_By_Step`, `Ballroom_Classics`) sound like accordion or string
   recordings with no kit, and the model agrees (probability of no kit 0.9 or more). The "yes-loss"
   below is therefore partly label noise. The hard gate of section 5 is the one that uses the labels as
   given.
3. There is **no beatless positive** in dev: 851 of 864 tracks have a beat or onset truth.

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

The prior has seven heads. The analysis reads three of them (drum presence, acoustic solo, instrumental,
the last with weight 0) for the drum weight, the tempo hint and the beatless hint.

## folds (grouped; GTZAN pseudo-groups = genre + index//10)
| fold | tracks | labelled | no-drum | AUC | ECE | L |
| 0 | 171 | 104 | 20 | 0.991 | 0.070 | 0.124 |
| 1 | 208 | 158 | 11 | 1.000 | 0.025 | 0.113 |
| 2 | 164 | 133 | 22 | 0.986 | 0.047 | 0.352 |
| 3 | 151 | 137 | 25 | 0.997 | 0.055 | 0.324 |
| 4 | 170 | 101 | 20 | 0.990 | 0.065 | 0.295 |
overall L(OOF, final params) 0.258 yes-loss 0.009 no-w 0.249 ; no prior L=0.551
## fold coefficients
[-1.201  0.48   1.369  1.849 -1.11 ]
[-2.655  0.417  1.222  3.429 -1.116]
[-3.548  0.65   1.235  4.511 -1.06 ]
[-2.986  0.341  1.254  4.163 -1.111]
[-3.335  0.097  1.384  4.263 -1.185]
full -2.488096666087074 [ 0.39482128  1.35300651  3.30129561 -1.18773039]
## reliability (OOF P(no kit), labelled)
| [0.0,0.1) | 464 | 0.00 | 0.01 |
| [0.1,0.3) | 38 | 0.08 | 0.18 |
| [0.3,0.5) | 16 | 0.12 | 0.38 |
| [0.5,0.7) | 10 | 0.30 | 0.64 |
| [0.7,0.9) | 19 | 0.32 | 0.81 |
| [0.9,1.0) | 86 | 0.98 | 0.99 |
## per dataset
ballroom n 265 n_no 1 AUC 0.992 ECE 0.110
gtzan n 309 n_no 51 AUC 0.999 ECE 0.025
corpus n 15 n_no 2 AUC 1.0 ECE 0.055
asap n 19 n_no 19 AUC one class ECE 0.001
smd n 25 n_no 25 AUC one class ECE 0.004
band: n 113 AUC 0.974 ECE 0.163
drum-tag head: AUC(max drum tag -> drums) all 0.646 band 0.696; absent tag: yes 31 no 8
instrumentalness vs no-drum, all labelled: n=633 n_no=98 AUC 0.883
instrumentalness vs no-drum, gtzan labelled non-classical: n=261 n_no=3 AUC 0.391
## song-level weight by cell, band tracks only (final params, OOF heads)
('asap', 'no') 11 mean w 0.30
('ballroom', 'unknown') 52 mean w 0.71
('ballroom', 'yes') 55 mean w 0.92
('corpus', 'unknown') 3 mean w 0.55
('corpus', 'yes') 1 mean w 0.98
('gtzan/blues', 'unknown') 5 mean w 0.97
('gtzan/classical', 'no') 22 mean w 0.41
('gtzan/country', 'unknown') 13 mean w 0.97
('gtzan/jazz', 'unknown') 16 mean w 0.89
('gtzan/pop', 'yes') 1 mean w 1.00
('gtzan/reggae', 'yes') 1 mean w 0.97
('gtzan/rock', 'yes') 9 mean w 0.96
('smd', 'no') 13 mean w 0.31


### acoustic_solo: kept, rebuilt

The placeholder made the head from the strongest of piano / acoustic guitar / classical guitar times
`1 - drum`, with a fixed confidence of 0.7. Rebuilt as the probability of no drum kit, a logistic of four
named signals (logit of the strongest solo-instrument tag, of `genre:classical`, of the strongest drum tag,
and the `acousticness` tone; missing tag = 0.02 floor, since a tag under 0.05 is not stored), class balanced,
L2 with C = 1, and a confidence of `max(p, 1 - p)`. OOF, 633 labelled tracks:

| signals | AUC all | AUC in the ambiguous band | ECE all | weight-loss L |
|---|---:|---:|---:|---:|
| solo tag only | 0.952 | 0.928 | 0.121 | 0.287 |
| + classical genre | 0.987 | 0.961 | 0.061 | 0.211 |
| + acousticness | 0.990 | 0.970 | 0.057 | 0.204 |
| **+ drum tag (shipped)** | 0.994 | 0.974 | 0.044 | 0.196 |
| + instrumentalness | 0.990 | 0.969 | 0.050 | 0.203 |
| + energy | 0.993 | 0.972 | 0.043 | 0.194 |
| + danceability | 0.994 | 0.969 | 0.037 | 0.210 |

`L` is `mean over drum tracks (1 - w) + mean over no-drum tracks w` of the song-level fused weight
(`w`), at the shipped parameters; no prior gives 0.551, the placeholder 0.417. Energy and danceability
were not taken: the gain is within noise and they would learn the corpus. The drum tag was taken because it
lowers the damage on drum tracks (yes-loss 0.019 to 0.011) and is the head's original idea (solo and no
kit). The ECE of the ambiguous band stays high (0.16) because of the noisy Ballroom labels.

Reliability is poor in the middle (table above: probability 0.5 to 0.9 is right in 30 % of the labelled
tracks) and excellent at the top (0.9 and above: 98 %), which is why `prior_min_conf` is 0.8: the analysis
believes a head only when it is at least 80 % sure either way.

### drum_presence: dropped (head is `None`)

The strongest drum tag has an AUC of 0.646 for drums on dev (0.696 in the band); `drum_machine`, `808`
and `percussion` are at chance (a classical orchestra gets "percussion"). A missing drum tag is no sign of
no drums: of the 39 labelled tracks with no drum tag at all, 31 have drums and 8 have none (the base rate).
So the old "no tag" confidence (`PRIOR_CONF_ABSENT`, 0.45, rejected on purpose) is removed with the head.
Adding the head to the fusion at any weight (0.25 to 1) raised the loss L at every parameter point
(0.275 → 0.327 → 0.395 at weights 0 → 0.25 → 1, attenuation 0.7).

### instrumental: dropped (`prior_w_instrumental = 0`, head `None`)

Instrumentalness has an AUC of 0.883 for "no drums" on all labelled tracks, which is only the
classical/piano confound. Within-genre, where a drum label could differ, there is nothing to test:
among the non-classical GTZAN tracks only 3 are `no` (AUC 0.39, wrong way). Adding it to the head changes
L by 0.001. No net gain is shown: not enabled.

### beatless_hint: dropped (`None`)

There is no beatless track in dev, so there is no benefit to measure. The candidate signal (the strongest of
`genre:ambient`, `genre:drone`, `mood:soundscape`, `mood:meditative`, `mood:ambiental`, `genre:new_age`)
at 0.5 or more fires on 44 of the 864 beat-annotated tracks (5.1 %: Ballroom 24, GTZAN 11, corpus 5, ASAP 2,
SMD 2; 6 GTZAN classical); at 0.3, on 144 (16.7 %). Each would have lost beat confidence for nothing. The
beatless sweep of the visualizer tests stays a synthetic check of the fade; `prior_beatless_atten` stays
class E and inert.

### tempo_hint_bpm: dropped (`None`)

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
than 50 % of its low+mid+high events per second (plan-v4). Runs (priors fitted on all dev; attenuation,
floor, minimum confidence):

| attenuation | floor | min conf | clear upper | gate | ASAP phantom low Δ | GTZAN classical phantom low Δ |
|---|---:|---:|---:|---|---:|---:|
| 0.7 (3a) | 0.25 | 0.5 | 0.1176 | pass (placeholder head) | -0.28 | -0.03 |
| 1.0 | 0.0 | 0.5 (a) | 0.1176 | FAIL, 9 tracks | -4.11 | -2.67 |
| 0.85 | 0.1 | 0.5 (a) | 0.15 | FAIL, 6 | -4.11 | -2.63 |
| 0.85 | 0.15 | 0.8 | 0.1176 | FAIL, 2 (Tango) | -4.11 | -2.41 |
| 0.85 | 0.5 | 0.8 | 0.1176 | pass | -0.47 | -0.24 |
| 0.6 | 0.4 | 0.8 | 0.1176 | pass | -1.06 | -0.52 |
| **0.7** | **0.3** | **0.8** | 0.1176 | **pass** | **-2.10** | **-1.08** |

(a) rows fitted before the minimum confidence was raised: OOF priors of the three-signal head, 0.5.

`drum_clear_upper` stays 0.1176: about 88 % of the drum-tagged dev tracks measure above it, and 0.15 or 0.2
touched more drum tracks for a small gain. The shipped point is the strongest of the grid that passes the
gate; the two Tango tracks that fail at floors 0.1 and 0.15 (`StrictlyDancing_Tango-05`,
`Step_By_Step-05`) are the noisy-label tracks of section 2, and the report does not claim they have drums.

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

`database/tests/semantic_prior.rs::tier2_decimal_quantisation_keeps_thresholded_predictions` repeats it
through real SQLite (`media_analysis` written and read by `complete_rune_61`) on 40 dev tracks when the
weights are there (`SEMANTIC_TONE_MODEL_PATH`, or the Git LFS file) and the eval data are (`RUNE_EVAL_DATA`,
`SEMANTIC_TONE_QUANT_TRACKS`); it fails if the switch is on and the check does not hold, and skips without
them. `TIER2_QUANTIZATION_VERIFIED = true`. A probability that sits within 1e-6 of 0.05 can still flip a
tag: none of the 100 did.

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
chart analysis itself, and several times the memory, once per track without a cached row. The Tier 1 row
lookup was not timed as a SQL query (the cost measured is the JSON parse of the stored row plus the analysis;
the query is one indexed lookup by `file_id`). The `eval` column `cpu_per_minute` is not a measure of this:
runs differ by 20 % from machine load alone.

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
measures inside the ambiguous band. It is the same case as the noisy Ballroom labels of section 2: the
label is `yes` (the cell is tagged with drums), and the recording may well have none, but the gate takes
the label as given. The prior cost this one track more than half of its low events. The other tracks that lost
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
everywhere; the only drum cell with a loss that is not noise is Ballroom Tango (phantom -0.47 / -0.54 / -0.28,
no interval excludes 0).

## 10. Limitations

- Training-corpus overlap is `unknown`; the numbers are not a claim of generalisation to other music.
- Drum labels come from the cell, not from listening. `no` is classical or piano only; `yes` is noisy in the
  Ballroom Tango and Waltz cells. The 888-test failure is such a track, and also shows the labels cannot
  settle the cases near the gate.
- GTZAN has no reliable group; its folds are pseudo-groups.
- Parameters are chosen on dev with the hard gate; only the head coefficients are cross-validated.
- The no-drum evidence is classical/piano-shaped. Drumless pop, ambient and a-cappella music have no label in
  any split, so the benefit for them is not measured; the head may also lower the drum weight of an
  acoustic recording with a soft kit (the 888-test track).
- Tier 2 costs +100 % CPU and 4x memory (section 7); only Tier 1 meets the +2 % bound.
- Only the `acoustic_solo` head is on. `prior_w_instrumental`, the tempo and beatless parameters stay class E
  and inert.
