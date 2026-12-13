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

## 4c: hits from notes where the song has no drums (2026-12-13, after review round 1)

Gate §9.4 of the phase 4 design, `plan_eval` over the 864 dev tracks, all 11 built-in scenes, with
and without the semantic prior (`f_none`, `f_some`), `--effects always --seed 1 --seeds 2`. The
base is the 4b commit's run (identical to `a86fe6351` on everything that existed). Tracks are split by
the chart's minimum drum curve (D: 0.5 or more; N: under 0.5 with a beat; B: no beat).

The rule: a trusted beat is a hit where the drum weight at the frame is 0.5 or more; else the
chart's lead or harmonic onsets and phrase starts are. The gap of 0.25 s (`HIT_GAP`) holds across
the switch both ways: a note is held back after a beat hit, and a beat is held back after a note
hit made where the song had no drums (round 1 found the second direction missing: a local drum
entry 60 ms to 160 ms after a note hit two hits within the gap).

Result, in all 22 runs (11 scenes, `f_none` and `f_some`): D and B tracks are identical (every row
field and every series). On every track `tempo`, `beat_tempo`, `locked`, `level`, `intensity`,
`drive`, `cues`, the flash numbers, effects per minute, strong moments per minute and the loudness
correlations are identical. N tracks differ in `hits`/`hit` and the inputs bound to them only, and
cuts per minute do not move. The hit counts do not depend on the scene. The held-back beat changes
17 tracks of `f_none` (28 hits) and 15 of `f_some` (18 hits) against the first 4c run.

Cues read the beat's hits where the beat is trusted, not `hits`: the idle-cue path (the first hit
after 4 s without a cue, with no lock yet) would otherwise move cues at the start of a drumless song.

**Hits in one second (`hits_max_per_s`, sliding window of one second over frame times).** In
`f_some` no N track has more than 4. In `f_none` two N tracks have 5, and both have 5 at the base
(`a86fe6351`) too; in both the five hits fall where the drum weight is 1.0 (drums are locally
there, so these hits are made by the beat path, which this phase does not change, at 212 to 222
beats a minute. The gaps in both windows (0.2333 s to 0.2667 s in the Bach one, 0.1167 s and 0.1333 s in the
Beethoven one) are shorter than one beat of the grid (0.283 s and 0.270 s) and are not explained here:
the beat path is the one of the base, and both tracks were already 5 there). Where the song has no drums here,
note hits are at least 0.25 s apart in onset time and the sliding window never held more than 4 in
these runs. The two:

| track | cell | bpm | the five hits (s) |
|---|---|---|---|
| `Beethoven_Op031No2-03_002_20090916-SMD` | smd/piano-onsets | 222.21 | 23.2167, 23.3500, 23.7667, 24.0333, 24.1500 (gaps 0.1333 0.4167 0.2667 0.1167) |
| `Bach_BWV875-02_002_20090916-SMD` | smd/piano-onsets | 212.40 | 97.9833, 98.2500, 98.5000, 98.7333, 98.9667 (gaps 0.25 0.2667 0.25 0.2333 0.2333) |

(Hit times from `plan_builtin` over the cached chart, window found by the same sliding rule as
`plan_eval`; the drum weight at each is 1.00. That the Beethoven window was already 5 at the base is
from the base run's `hits_max_per_s`; its times are not kept for the base.) Tracks with more than 4 in a one second window,
D / N: `f_none` base 16 / 3, now 16 / 2; `f_some` base 9 / 10, now 9 / 0. So the rule took the count
of N tracks over 4 from 3 to 2 and from 10 to 0, and the two left are the beat-path cases above, whose
windows hold hits at a drum weight of 1.

The six drumless tracks of the owner: the corpus has `corpus/rubato` with 4 tracks (`split.json`:
`rubato_piano_1`, `rubato_piano_3` dev; `rubato_piano_0`, `rubato_piano_2` test, which this phase does
not run). The two on dev have `drums = no` and are class B (no beat): their hits are unchanged (66.5
and 68.9 a minute). No list of the other two of the six is in the tree.

#### f_none: classes and N cells (Aquarium; `hits` do not depend on the scene)

| class | tracks | hits changed |
|---|---|---|
| D | 765 | 0 |
| N | 80 | 80 |
| B | 19 | 0 |

| N cell | n | hits/min base → new | hits max/s base → new | onset share base → new | beat share base → new |
|---|---|---|---|---|---|
| asap/piano-classical | 8 | 151.8 → 146.7 | 4 → 4 | n/a → n/a | 0.332 → 0.351 |
| ballroom/Rumba-Misc | 1 | 147.2 → 107.6 | 3 → 4 | n/a → n/a | 0.474 → 0.351 |
| ballroom/VienneseWaltz | 7 | 167.2 → 161.7 | 4 → 4 | n/a → n/a | 0.860 → 0.860 |
| ballroom/Waltz | 14 | 97.1 → 134.7 | 4 → 4 | n/a → n/a | 0.782 → 0.472 |
| corpus/real | 1 | 155.2 → 147.8 | 4 → 4 | n/a → n/a | n/a → n/a |
| gtzan/blues | 10 | 130.5 → 157.7 | 4 → 4 | n/a → n/a | 0.508 → 0.390 |
| gtzan/classical | 14 | 149.2 → 154.9 | 5 → 4 | n/a → n/a | 0.492 → 0.394 |
| gtzan/disco | 1 | 100.0 → 126.0 | 3 → 4 | n/a → n/a | 0.120 → 0.143 |
| gtzan/jazz | 11 | 126.5 → 136.7 | 4 → 4 | n/a → n/a | 0.728 → 0.454 |
| gtzan/pop | 1 | 128.0 → 132.0 | 3 → 4 | n/a → n/a | 0.500 → 0.379 |
| smd/piano-onsets | 12 | 158.2 → 145.9 | 5 → 5 | 0.842 → 0.953 | n/a → n/a |

#### f_some: classes and N cells (Aquarium; `hits` do not depend on the scene)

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
| ballroom/VienneseWaltz | 13 | 170.8 → 155.0 | 4 → 4 | n/a → n/a | 0.901 → 0.803 |
| ballroom/Waltz | 25 | 107.3 → 132.1 | 4 → 4 | n/a → n/a | 0.717 → 0.432 |
| corpus/real | 2 | 125.3 → 145.8 | 4 → 4 | n/a → n/a | n/a → n/a |
| gtzan/blues | 10 | 130.5 → 157.7 | 4 → 4 | n/a → n/a | 0.508 → 0.390 |
| gtzan/classical | 30 | 149.5 → 149.3 | 5 → 4 | n/a → n/a | 0.533 → 0.409 |
| gtzan/disco | 1 | 100.0 → 132.0 | 3 → 4 | n/a → n/a | 0.120 → 0.151 |
| gtzan/jazz | 14 | 122.1 → 135.9 | 4 → 4 | n/a → n/a | 0.730 → 0.402 |
| gtzan/pop | 1 | 128.0 → 132.0 | 3 → 4 | n/a → n/a | 0.500 → 0.379 |
| smd/piano-onsets | 22 | 150.5 → 131.2 | 5 → 4 | 0.806 → 0.961 | n/a → n/a |

## Bundle path cost (2026-12-13)

`zz_bench_bundle` (a throw-away example, not committed) times, per track of the 16 of
`bench-tracks.txt`, `analyze_file_with_prior` (the chart) and `analyze_file_bundle_with_prior` (the
bundle that production now uses) in turn, the best of 3 each, single thread, release; the chart
call is the one `a86fe6351` has (its code is unchanged). Command:
`zz_bench_bundle /Volumes/SSD2T2/tmp/viz-arch/bench-tracks.txt 3`; the full output is
`p4-r2-gates/bench-bundle.log`. TOTAL chart 35.644 bundle 35.754 ratio 1.0031. Gate: ratio at most 1.02: PASS. (The 4b commit measured 0.996
on a quieter machine; the totals differ because the host was busier, the ratio is within the same
run.)
