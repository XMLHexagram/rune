# E1 (odd and changing meter), Phase 2a: dev sweep

TASK-4.39 Phase 2a, experiment E1. The meter search of `src/meter.rs`, behind `Params::enable_odd_meter`
(default `false`; `Params::v1_frozen()` fixes it to `false`). Off, `back` and `back_bundle` are
byte-identical to Phase 0.

Meters: 2/4, 3/4, 4/4, 5/4, 7/4 (beat 1/1), 5/8, 7/8 (beat 1/2), 6/8, 9/8, 12/8 (beat 3/2). A meter that
`back::rhythm` does not choose is a candidate in a window only where the autocorrelation of the onset
strength and the autocorrelation of the accents (windows of 32 beats) both find its bar's length, and its
accent contrast is strong. 3/4 and 4/4 are always candidates. 6/8 has the same bar as 3/4 and wins only by
the grouping of the bar in threes (the onset levels at the middle of the bar). The tempo is read on the
beats' own pulse and on one 3/2 as fast, and the pulse whose best path over the whole song fits the
accents better is the song's; `scaled_3_over_2` is set only when the quarter note's tempo really moved by
3/2 (not by a compound meter).

## Data

The dev split (864 tracks: Ballroom 352, GTZAN 442, SMD 25, ASAP 19, corpus 26), `eval --subset dev
--check-bundle --set enable_odd_meter=true --set <one parameter>=<value>`, every other number at its
default. Raw rows: `/Volumes/SSD2T2/tmp/viz-arch/p2a-sweep-e/<setting>/tracks.jsonl` (switch penalty 1 and 2:
`p2a-sweep-d/`), the baseline in `/Volumes/SSD2T2/tmp/viz-arch/base/`.

The dev split has no odd-meter ground truth (3/4 and 4/4, and tempo truth). So the sweep measures the
false positives (a track moved although it is in 3/4 or 4/4, or read in another meter) and the tempo
repairs. The positives (5/4, 7/4, 5/8, 6/8, 7/8, 9/8, 12/8, 4/4 into 3/4, 3/4 into 4/4, 4/4 into 7/4, 4/4
into 7/8, 3/4 into 5/4, 4/4 into 9/8, 128 against 192 bpm) are the synthetic matrix of `tests/odd_meter.rs`
(14 E1 tests and the 17 metrics tests it includes for its F-measures), which the defaults keep green.

Columns: `odd` = tracks read in a meter other than 3/4 or 4/4 (all false on dev), `3/4<>4/4` = tracks with a
change between 3/4 and 4/4 inside (false or unverified), `scaled` = tracks moved by 3/2, `diff` = tracks
whose chart differs from the baseline. dBeat, dDown, dT1 are the sums over the cell of the changes of beat
F, downbeat F and tempo Acc1 against the baseline (a sum, so one track moving 0.5 counts 0.5); a cell
that is not named is 0.

| setting | odd | 3/4<>4/4 | scaled | diff | Ballroom dBeat / dDown / dT1 | GTZAN dBeat / dDown / dT1 | corpus dBeat / dDown / dT1 |
|---|---|---|---|---|---|---|---|
| **default** (support 0.85, margin 1.0, min contrast 2.0, switch 5.0, triplet ratio 0.3, triplet margin 0.3) | 0 | 1 | 3 | 4 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_support_ratio 0.6 | 2 | 1 | 5 | 6 | +1.15 / +0.63 / +2 | 0 / -0.63 / -2 | +0.57 / +0.72 / +1 |
| odd_support_ratio 0.95 | 0 | 1 | 3 | 4 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_margin 0.5 | 2 | 1 | 3 | 6 | +0.57 / +0.63 / +2 | -0.60 / 0 / 0 | +0.57 / +0.72 / +1 |
| odd_margin 1.5 | 0 | 1 | 3 | 4 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_min_contrast 1 | 0 | 1 | 3 | 4 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_min_contrast 3 | 0 | 1 | 3 | 4 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_switch_penalty 1 (sweep-d) | 1 | 7 | 4 | 11 | +1.13 / +0.58 / +2 | -0.13 / -0.37 / -1 | +0.57 / +0.72 / +1 |
| odd_switch_penalty 2 (sweep-d) | 0 | 3 | 3 | 6 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_switch_penalty 3 | 0 | 2 | 3 | 5 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_switch_penalty 4 | 0 | 1 | 3 | 4 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_switch_penalty 8 | 0 | 0 | 3 | 3 | +1.15 / +0.63 / +2 | 0 | +0.57 / +0.72 / +1 |
| odd_triplet_acf_ratio 0.15 | 1 | 1 | 6 | 7 | +1.15 / +0.63 / +2 | -1.11 / -0.70 / -3 | +0.57 / +0.72 / +1 |
| odd_triplet_acf_ratio 0.5 | 0 | 1 | 2 | 3 | +1.15 / +0.63 / +2 | 0 | 0 |
| odd_triplet_margin 0 | 0 | 1 | 12 | 13 | +0.23 / +0.27 / +1 | -1.49 / +0.06 / -3 | +0.57 / +0.72 / +1 |
| odd_triplet_margin 0.6 | 0 | 1 | 0 | 1 | 0 | 0 | 0 |

(Rows for the switch penalty 1 and 2 come from a run of the same code made before the penalty's default
moved; the others are at the code of the commit.)

What each parameter is set by:

- `odd_support_ratio` 0.85: at 0.6 two GTZAN songs (country.00026, reggae.00026) are read as 6/8 and tempo Acc1 falls by 2; 0.85 and 0.95 are clean.
- `odd_margin` 1.0: at 0.5 a Ballroom Waltz (Albums-Commitments-11) and a GTZAN blues (blues.00076) are read as 6/8; 1.0 and 1.5 are clean.
- `odd_min_contrast` 2.0: flat on dev between 1 and 3 (the two periodicities already refuse the weak windows). It stays as the floor of "strong"; it is not a dev-tuned number.
- `odd_switch_penalty` 5.0: the price of one change, summed against the contrast per window over the song, so a long song can outweigh it. 8 leaves no change between 3/4 and 4/4 on dev, but 6 and up lose the synthetic 4/4 into 7/4 (the song is 14 bars of 7/4); 5 is the highest that keeps it. One track still reads 3/4 into 4/4: SMD Beethoven Op. 31 No. 2 movement 3 (402 s, notated 3/8, so the 4/4 is wrong); SMD has no beat annotations, so no dev number moves.
- `odd_triplet_acf_ratio` 0.3: 0.15 moves 3 more tracks, GTZAN worse (Acc1 -3); 0.5 loses the corpus repair.
- `odd_triplet_margin` 0.3: 0 moves 12 tracks, GTZAN Acc1 -3; 0.6 loses all three repairs.

The three tracks the default moves, all by 3/2 and all repaired (baseline against E1):

| track | bpm | beat F | downbeat F | tempo Acc1 |
|---|---|---|---|---|
| Ballroom Media-104209 | 120.0 to 179.9 | 0.39 to 0.97 | 0.65 to 0.97 | 0 to 1 |
| Ballroom Media-105710 | 117.9 to 176.9 | 0.41 to 0.98 | 0.67 to 0.98 | 0 to 1 |
| corpus built_Edges_and_Angles_140 | 96.1 to 140.1 | 0.31 to 0.89 | 0.12 to 0.84 | 0 to 1 |

`eval compare` of the default run against the baseline fails two rules, both on
`built_Edges_and_Angles_140`: "tempo class changed on 1 drum track" (it changed from wrong to right) and
"beat agreement with the baseline below 0.98" (0.34, because its beats moved when its tempo was repaired).
No cell loses.

Not claimed: 2/4 against 4/4 cannot be told apart by the accents (the same lattice and the same
backbeat), and the dev data has no real 5/4, 7/4, 5/8, 7/8, 9/8, 12/8 or 6/8 to check the positives; only the
synthetic matrix does. A 4/4 song read at half its tempo (96 for 192) is an octave question outside this
experiment.

## Cost

16 dev tracks (53.4 min of audio), `back_with` with the switch off against on, single thread, best of 5
(`/Volumes/SSD2T2/tmp/viz-arch/bench-p2a.txt`): see that file for the mean and the largest single track;
the gate is 5 ms/track.
