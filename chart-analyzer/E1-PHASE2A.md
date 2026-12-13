# E1 (odd and changing meter), Phase 2a: dev sweep

TASK-4.39 Phase 2a, experiment E1. The meter search of `src/meter.rs`, behind `Params::enable_odd_meter`
(default `false`; `Params::v1_frozen()` fixes it to `false`). Off, `back` and `back_bundle` are
byte-identical to Phase 0.

Data: the dev split (864 tracks: Ballroom 352, GTZAN 442, SMD 25, ASAP 19, corpus 26), `eval --subset dev
--check-bundle --set enable_odd_meter=true --set <one parameter>=<value>`, every other number at its
default. Raw rows: `/Volumes/SSD2T2/tmp/viz-arch/p2a-sweep/<setting>/tracks.jsonl`, the default run in
`/Volumes/SSD2T2/tmp/viz-arch/p2a-dev-v3/`, the baseline in `/Volumes/SSD2T2/tmp/viz-arch/base/`.

The dev split has no odd-meter ground truth: it holds 3/4 and 4/4 (and tempo truth). So the sweep measures
the false positives (a track the search moves although it is in 3/4 or 4/4) and the tempo repairs; the
positives (5/4, 7/4, 5/8, 7/8, 9/8, 12/8, 4/4 into 7/8, 128 against 192 bpm) are the synthetic matrix of
`tests/odd_meter.rs`, which every default here keeps at 28 of 28.

Columns: `odd` = tracks read in a meter other than 3/4 or 4/4 (all of them false on dev), `scaled` = tracks
moved by 3/2, `diff` = tracks whose chart differs from the baseline. dBeat, dDown, dT1 are the sums over
the cell of the changes of beat F, downbeat F and tempo Acc1 against the baseline (a sum, so one track
moving 0.5 counts 0.5).

| setting | odd | scaled | diff | Ballroom dBeat / dDown / dT1 | GTZAN dBeat / dDown / dT1 | corpus dBeat / dDown / dT1 |
|---|---|---|---|---|---|---|
| **default** (margin 1.0, min contrast 2.0, support 0.85, switch 1.0, triplet ratio 0.3, triplet margin 0.3) | 0 | 3 | 3 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_margin 0.2 | 7 | 3 | 9 | -1.97 / -0.82 / +2 | -0.20 / +0.02 / 0 | +0.57 / +0.72 / +1 |
| odd_margin 0.5 | 0 | 3 | 3 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_min_contrast 0 | 0 | 6 | 6 | +1.15 / +0.63 / +2 | -0.77 / 0 / -2 | -0.13 / +0.14 / 0 |
| odd_min_contrast 1 | 0 | 6 | 6 | +1.15 / +0.63 / +2 | -0.77 / 0 / -2 | -0.13 / +0.14 / 0 |
| odd_min_contrast 3 | 0 | 3 | 3 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_support_ratio 0.6 | 0 | 4 | 4 | +0.56 / -0.24 / +1 | 0 | +0.57 / +0.72 / +1 |
| odd_switch_penalty 0.5 | 0 | 3 | 3 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_switch_penalty 2.0 | 0 | 3 | 3 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_triplet_acf_ratio 0.15 | 0 | 7 | 7 | +1.15 / +0.63 / +2 | -1.78 / -1.80 / -4 | +0.57 / +0.72 / +1 |
| odd_triplet_acf_ratio 0.5 | 0 | 2 | 2 | +1.15 / +0.63 / +2 | 0 | 0 |
| odd_triplet_margin 0 | 0 | 20 | 20 | -0.36 / -0.61 / 0 | -2.76 / -0.53 / -7 | -0.13 / +0.14 / 0 |
| odd_triplet_margin 0.6 | 0 | 2 | 2 | +1.15 / +0.63 / +2 | 0 | 0 |

What each parameter is set by:

- `odd_margin` 1.0: 0.2 lets 7 tracks (Waltz 3/4 read as 12/8, and similar) through, with Ballroom beat F down; 0.5 and 1.0 are both clean. 1.0 is the middle of the clean range's safe side (the synthetic positives score 4 to 5 against rivals near 1).
- `odd_min_contrast` 2.0: 0 and 1 let a weak 3/2 hypothesis move 3 GTZAN tracks to the wrong tempo (Acc1 down by 2); 2 and 3 are the same result.
- `odd_support_ratio` 0.85: 0.6 lets a Ballroom track be moved wrongly (downbeat F -0.24).
- `odd_switch_penalty` 1.0: flat between 0.5 and 2.0 on dev; kept at the value the synthetic song with a change of meter needs (a change must not cost more than the contrast it gains).
- `odd_triplet_acf_ratio` 0.3: 0.15 moves GTZAN tracks wrongly (Acc1 -4); 0.5 loses the corpus repair (Edges_and_Angles_140: 96 to 140 bpm).
- `odd_triplet_margin` 0.3: 0 moves 20 tracks, mostly GTZAN, with Acc1 -7; 0.6 loses the corpus repair.

The three tracks the default moves, all by 3/2 and all repaired (baseline against E1):

| track | bpm | beat F | downbeat F | tempo Acc1 |
|---|---|---|---|---|
| Ballroom Media-104209 | 120.0 to 179.9 | 0.39 to 0.97 | 0.65 to 0.97 | 0 to 1 |
| Ballroom Media-105710 | 117.9 to 176.9 | 0.41 to 0.98 | 0.67 to 0.98 | 0 to 1 |
| corpus built_Edges_and_Angles_140 | 96.1 to 140.1 | 0.31 to 0.89 | 0.12 to 0.84 | 0 to 1 |

`eval compare` fails the gate "beat agreement with the baseline >= 0.98" on the third track, as it must:
its beats moved because the tempo was wrong.

Not in the dev data and so not claimed: 2/4 against 4/4 and 6/8 against 3/4 cannot be told apart by the
accents (the bar is the same length or the beats are), and a 4/4 song read at half its tempo (96 for 192)
is an octave question outside this experiment.

Cost: 16 dev tracks (53.4 min of audio), `back_with` with the switch off against on, single thread, best of 5
(`/Volumes/SSD2T2/tmp/viz-arch/bench-p2a.txt`): 90.6 ms/track off, 93.6 ms/track on, an extra 3.0 ms/track
(the gate is 5).
