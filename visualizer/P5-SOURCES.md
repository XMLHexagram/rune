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

Ours, `src/rhythm.rs:81-82,506-507`: `PRIOR_BPM = 150.0`, `PRIOR_OCTAVES = 1.0`, and `octaves = (bpm / PRIOR_BPM).log2() / PRIOR_OCTAVES; score * (-0.5 * octaves * octaves).exp()`. Since `log2(bpm / c) = log2(bpm) - log2(c)`, this is librosa's expression with `start_bpm = PRIOR_BPM` and `std_bpm = PRIOR_OCTAVES`: the same quantity. Only the **width** matches: `std_bpm = 1.0` octave is librosa's default, and `PRIOR_OCTAVES = 1.0`. The centre differs (150 against 120 bpm), so `PRIOR_BPM` is not claimed. The row is masked in production (`trusted_rhythm`: `chart.rs`, `lib.rs:1534`), but the source of its value is exact.
