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
