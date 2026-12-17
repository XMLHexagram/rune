# P5-SOURCES: the sources the Phase 5 rows of class A and B of `visualizer` quote

phase5-design.md (TASK-4.39 Phase 5, v2). The row `PRIOR_OCTAVES` of `rhythm.rs` is a class B row: its
quote is the same one that `chart-analyzer/P5-SOURCES.md#prior_octaves` holds, repeated here so that
the ledger of this crate finds its own anchor. Nothing here changes a value.

### `PRIOR_OCTAVES`

Class B (the width of the tempo prior). librosa 0.11.0 (git tag `0.11.0`, `https://raw.githubusercontent.com/librosa/librosa/0.11.0/`, fetched 2026-12-14). The prior is not in `librosa/beat.py`; that file only forwards it (`beat.py:236-242` calls `_tempo(..., start_bpm=start_bpm, prior=prior)`; `beat.py:41-43` has `start_bpm: float = 120.0` and `tightness: float = 100`). The prior itself is in `librosa/feature/rhythm.py` (sha256 of the file at the tag `e7cb25f93af7c7ae6034a544227d4878b594c63e271567e5d1057b61aba081c8`):

- `feature/rhythm.py:288-289`: `start_bpm: float = 120,` and `std_bpm: float = 1.0,`
- `feature/rhythm.py:435-437`:

> # Weight the autocorrelation by a log-normal distribution
> if prior is None:
>     logprior = -0.5 * ((np.log2(bpms) - np.log2(start_bpm)) / std_bpm) ** 2

Ours, `src/rhythm.rs:81-82,521-522`: `PRIOR_BPM = 150.0`, `PRIOR_OCTAVES = 1.0`, and `octaves = (bpm / PRIOR_BPM).log2() / PRIOR_OCTAVES; score * (-0.5 * octaves * octaves).exp()`. Since `log2(bpm / c) = log2(bpm) - log2(c)`, this is librosa's expression with `start_bpm = PRIOR_BPM` and `std_bpm = PRIOR_OCTAVES`: the same quantity. Only the **width** matches: `std_bpm = 1.0` octave is librosa's default, and `PRIOR_OCTAVES = 1.0`. The centre differs (150 against 120 bpm), so `PRIOR_BPM` is not claimed. The row is masked in production (`trusted_rhythm`: `chart.rs`, `lib.rs:1534`), but the source of its value is exact.

### `BIN_LU`

Class B (Wave C C1c, `P5-PARAMS.md#wc-c1c`). libebur128, `ebur128/ebur128.c` from `https://raw.githubusercontent.com/jiixyj/libebur128/master/ebur128/ebur128.c`, fetched 2026-12-16, sha256 `8e74fe9504e97a5682025b48d32e077e1e597ebb0103cebe6da600f4f5420ad0`, lines 243-262:

```c
static double histogram_energies[1000];
static double histogram_energy_boundaries[1001];
...
  histogram_energy_boundaries[0] = pow(10.0, (-70.0 + 0.691) / 10.0);
  for (i = 1; i < 1001; ++i) {
    histogram_energy_boundaries[i] =
        pow(10.0, ((double) i / 10.0 - 70.0 + 0.691) / 10.0);
  }
```

Ours, `src/rhythm.rs:84-85`: `BINS = 1000` and `BIN_LU = 0.1`; `LiveLoudness::block` puts a block of loudness `L` LUFS in the bin `floor((L + 70) / 0.1)` (the loudness `L` includes the -0.691 of `LUFS_OFFSET`, as the library's boundary does). Only the bin width and the count are the library's; the live relative gate and 10th percentile read the histogram at the bin's middle, and the library's gate and loudness-range code is not copied (the range of Tech 3342 is read, with its own percentile estimator, in `chart-analyzer/src/loudness.rs`).
