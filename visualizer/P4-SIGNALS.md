# Phase 4 signals: protocols of the constants (TASK-4.39)

Constants of `scene/signals.rs` whose value comes from a measurement over the pinned eval split. The
split is the 864 tracks of `dev` in `/Volumes/SSD2T2/rune-eval-data/split.json`; the 888 tracks of
`test` are not read in phase 4.

## `LRA_HALF` (class D)

`dynamics = lra / (lra + LRA_HALF)` maps the song's loudness range (LU, EBU Tech 3342, the `lra`
of the chart) to 0 to 1: monotone, continuous, strictly under 1. `LRA_HALF` is the range that reads
one half, and it is the **median `lra` of the dev split**. A median normalises a measured quantity
against the corpus; it is not a tuned parameter (nothing is fitted to a target), so no
cross-validation is needed, and the value has no knob that a hand test would move: a different
corpus has a different median.

Protocol:

```
plan_eval stats --field lra \
  --tracks <run>/eval/tracks.jsonl --charts <run>/eval/charts \
  --split dev --split-file /Volumes/SSD2T2/rune-eval-data/split.json --expect 864
```

- Run: 2026-12-13, at `a86fe6351` + 4b (the analyzer is unchanged, so the charts are those of the
  phase 3b dev runs `f_none` and `f_some`; `lra` does not depend on the semantic prior, and the two
  reports are identical).
- The command fails unless the tracks of the run's `dev` rows are exactly the tracks the split file
  assigns to `dev` (a split mismatch) and there are 864 of them.
- `lra` is the field of the analyzer's chart JSON, rounded to 0.01 LU. A track with no `lra` would
  count as 0; there is none (0 of 864).
- Result: n = 864, **median 5.57 LU**, mean 6.40, minimum 0.34, maximum 25.59. So `LRA_HALF = 5.57`.

```
field lra, split dev, n = 864, tracks with 0: 0

median 5.57
mean 6.3990
min 0.34
max 25.59

| quantile | lra |
|---:|---:|
| 0.0 | 0.34 |
| 0.1 | 1.69 |
| 0.2 | 2.49 |
| 0.3 | 3.51 |
| 0.4 | 4.6 |
| 0.5 | 5.57 |
| 0.6 | 6.62 |
| 0.7 | 7.76 |
| 0.8 | 9.18 |
| 0.9 | 12.34 |
| 1.0 | 25.59 |

| from | to | tracks |
|---:|---:|---:|
| 0 | 2 | 124 |
| 2 | 4 | 174 |
| 4 | 6 | 174 |
| 6 | 8 | 147 |
| 8 | 10 | 106 |
| 10 | 12 | 46 |
| 12 | 14 | 37 |
| 14 | 16 | 15 |
| 16 | 18 | 15 |
| 18 | 20 | 14 |
| 20 | 22 | 6 |
| 22 | 24 | 5 |
| 24 | 26 | 1 |
```

`DYNAMICS_UNKNOWN = 0.5` is the mapping's value at the median (`x / (x + m)` at `x = m`): class C, a
derivation, and what a song with no measured range (no chart, a chart of version 1, `lra` 0) reads.

The expectation that the corpus's drum-heavy music has a low range and its solo piano and orchestral
music a high one is reported per cell by `plan_eval` (the `dynamics` column), not gated.

## 4c: hits from notes where the song has no drums (2026-12-13)

Gate §9.4 of the phase 4 design, `plan_eval` over the 864 dev tracks, all 11 built-in scenes, with
and without the semantic prior (`f_none`, `f_some`), `--effects always --seed 1 --seeds 2`. The
base is the 4b commit's run (identical to `a86fe6351` on everything that existed). Tracks are split by
the chart's minimum drum curve (D: 0.5 or more; N: under 0.5 with a beat; B: no beat).

Result: in all 22 runs, D and B tracks are identical (every row field and every series), and on
every track `tempo`, `beat_tempo`, `locked`, `level`, `intensity`, `drive`, `cues`, the flash
numbers, effects per minute, strong moments per minute and the loudness correlations are
identical; N tracks differ in `hits`/`hit` and the inputs bound to them only, and cuts per minute
do not move. The hit counts below do not depend on the scene.

Two things the literal gate does not hold: on `f_none` four N tracks (`f_some`: one) have 5 hits in a
one second window of frames (2 of them already at the base), though two note hits are at least
0.25 s apart in onset time: a plan frame is 1/60 s, and four 0.25 s gaps can fall as 0.2333 s
apart when two onsets land on different frames. The cues read the beat's hits where the beat is
trusted (not `hits`), so that the idle-cue path is as before.

#### f_none: class counts and N cells (Aquarium; `hits` do not depend on the scene)

| class | tracks | hits changed |
|---|---|---|
| D | 765 | 0 |
| N | 80 | 80 |
| B | 19 | 0 |

| N cell | n | hits/min base → new | hits max/s base → new | onset share base → new | beat share base → new |
|---|---|---|---|---|---|
| asap/piano-classical | 8 | 151.8 → 147.0 | 4 → 5 | n/a → n/a | 0.332 → 0.351 |
| ballroom/Rumba-Misc | 1 | 147.2 → 107.6 | 3 → 4 | n/a → n/a | 0.474 → 0.351 |
| ballroom/VienneseWaltz | 7 | 167.2 → 162.0 | 4 → 4 | n/a → n/a | 0.860 → 0.861 |
| ballroom/Waltz | 14 | 97.1 → 134.7 | 4 → 4 | n/a → n/a | 0.782 → 0.472 |
| corpus/real | 1 | 155.2 → 147.8 | 4 → 4 | n/a → n/a | n/a → n/a |
| gtzan/blues | 10 | 130.5 → 158.3 | 4 → 4 | n/a → n/a | 0.508 → 0.391 |
| gtzan/classical | 14 | 149.2 → 154.9 | 5 → 4 | n/a → n/a | 0.492 → 0.394 |
| gtzan/disco | 1 | 100.0 → 126.0 | 3 → 4 | n/a → n/a | 0.120 → 0.143 |
| gtzan/jazz | 11 | 126.5 → 137.2 | 4 → 4 | n/a → n/a | 0.728 → 0.455 |
| gtzan/pop | 1 | 128.0 → 132.0 | 3 → 4 | n/a → n/a | 0.500 → 0.379 |
| smd/piano-onsets | 12 | 158.2 → 146.1 | 5 → 5 | 0.842 → 0.952 | n/a → n/a |

Owner-ruled drumless corpus tracks (drums = no):

| track | class | bpm | hits/min base → new | hits max/s | beat share |
|---|---|---|---|---|---|
| rubato_piano_1 | B | 0.0 | 66.5347 → 66.5347 | 3 → 3 | None → None |
| rubato_piano_3 | B | 0.0 | 68.9109 → 68.9109 | 4 → 4 | None → None |

#### f_some: class counts and N cells (Aquarium; `hits` do not depend on the scene)

| class | tracks | hits changed |
|---|---|---|
| D | 688 | 0 |
| N | 142 | 142 |
| B | 34 | 0 |

| N cell | n | hits/min base → new | hits max/s base → new | onset share base → new | beat share base → new |
|---|---|---|---|---|---|
| asap/piano-classical | 16 | 152.9 → 148.6 | 5 → 4 | n/a → n/a | 0.376 → 0.346 |
| ballroom/Rumba-Misc | 1 | 147.2 → 101.9 | 3 → 4 | n/a → n/a | 0.474 → 0.389 |
| ballroom/Tango | 7 | 124.2 → 126.9 | 4 → 4 | n/a → n/a | 0.918 → 0.572 |
| ballroom/VienneseWaltz | 13 | 170.8 → 155.2 | 4 → 4 | n/a → n/a | 0.901 → 0.803 |
| ballroom/Waltz | 25 | 107.3 → 132.1 | 4 → 4 | n/a → n/a | 0.717 → 0.432 |
| corpus/real | 2 | 125.3 → 145.8 | 4 → 4 | n/a → n/a | n/a → n/a |
| gtzan/blues | 10 | 130.5 → 158.3 | 4 → 4 | n/a → n/a | 0.508 → 0.391 |
| gtzan/classical | 30 | 149.5 → 149.4 | 5 → 4 | n/a → n/a | 0.533 → 0.409 |
| gtzan/disco | 1 | 100.0 → 132.0 | 3 → 4 | n/a → n/a | 0.120 → 0.151 |
| gtzan/jazz | 14 | 122.1 → 136.5 | 4 → 4 | n/a → n/a | 0.730 → 0.403 |
| gtzan/pop | 1 | 128.0 → 132.0 | 3 → 4 | n/a → n/a | 0.500 → 0.379 |
| smd/piano-onsets | 22 | 150.5 → 131.3 | 5 → 5 | 0.806 → 0.960 | n/a → n/a |

