# P5-SOURCES: the sources the Phase 5 rows of class A, B and C (contract) quote

phase5-design.md (TASK-4.39 Phase 5, v2), section numbers below refer to it. At Phase 5a this file is a skeleton: each row has a heading and "quote pending (5b)".
5b quotes each source again, at a pinned tag, with the file and line, and moves the row (or keeps it
`none`, with its reason). Nothing here changes a value.

## Library anchors (design 1.6), the sources to quote

Fetched 2026-12-14. 5b pins each at a tag.

- **madmom:** `audio/signal.py` (`FRAME_SIZE = 2048`, `HOP_SIZE = 441.`); `audio/stft.py`
  (`window=np.hanning`); `features/onsets.py` (`OnsetPeakPickingProcessor.FPS = 100`);
  `features/beats.py` (DBN `MIN_BPM 55`, `MAX_BPM 215`); `features/tempo.py` (`MIN_BPM 40`,
  `MAX_BPM 250`).
- **libfmp:** `c4s4_novelty_kernel.py:29,43,45,55` (`taper = np.sqrt(1/2)/(L*var)`;
  `compute_novelty_ssm(..., L=10, var=0.5)`).
- **librosa:** `onset.py` (`pre_max 0.03`, `wait 0.03`, `delta 0.07`); `beat.py` (`tightness=100`);
  the tempo prior (`-0.5 * ((log2(bpm) - log2(start_bpm)) / std_bpm) ** 2`, `std_bpm=1.0`).
- **msaf foote:** `M_gaussian 66` (an anchor only).
- **Böck and Widmer 2013 (SuperFlux), rubato 0.16.1, Harte et al. 2006:** the papers and the
  crate behind `N`, `SINC_LEN`, `OVERSAMPLING` and the HCDF rows.

## Rows

One heading per row of design 4.1 to 4.4 that is an A, a B or a contract (Cc) candidate: the route
the design gives, and what 5b quotes.

### `N`

Route: A -> Cc. Bock and Widmer 2013 (SuperFlux): 2048 samples at 44.1 kHz = 46.44 ms = 1024 samples at 22050 Hz, the same 21.53 Hz bins. SuperFlux backs `N` only, not `HOP` (the paper uses 200 fps). If the paper does not give the frame length, the row is Cc.

Quote pending (5b).

### `PRIOR_OCTAVES`

Route: B. librosa tempo prior: `-0.5 * ((log2(bpm) - log2(start_bpm)) / std_bpm) ** 2` with `std_bpm = 1.0`; `visualizer/src/rhythm.rs:501-502` has the same form (the row is masked, its source is exact).

Quote pending (5b).

### `novelty taper`

Route: B -> RES. libfmp `c4s4_novelty_kernel.py:29,43,45,55`: `taper = np.sqrt(1/2)/(L*var)`; `compute_novelty_ssm(..., L=10, var=0.5)`. Ours is `exp(-0.5 (2v)^2)` with v = axis / L (`sections.rs:128`); record the discretisation differences.

Quote pending (5b).

### `HOP`

Route: Cc (contract: compat_v1). Shared `compat_v1` code and the parity tests. madmom `HOP_SIZE = 441.` and `FPS = 100` are only anchors, from another method at another rate.

Quote pending (5b).

### `CN`

Route: Cc (contract: compat_v1). Shared `compat_v1` code and the parity tests; the origin is the prototype.

Quote pending (5b).

### `CHOP`

Route: Cc (contract: compat_v1). Shared `compat_v1` code and the parity tests; the origin is the prototype.

Quote pending (5b).

### `TIMBRE_BANDS`

Route: Cc (contract: compat_v1). Shared `compat_v1` code and the parity tests; the origin is the prototype.

Quote pending (5b).

### `TIMBRE_COEFFS`

Route: Cc (contract: compat_v1). Shared `compat_v1` code and the parity tests; librosa `mfcc(n_mfcc=20)` differs and is no source.

Quote pending (5b).

### `SINC_LEN`

Route: Cc (contract: compat_v1). rubato 0.16.1 sinc resampler; `README.md:194-200` has 256 only as an example, not a default.

Quote pending (5b).

### `OVERSAMPLING`

Route: Cc (contract: compat_v1). rubato 0.16.1 sinc resampler; as `SINC_LEN`.

Quote pending (5b).

### `EPS`

Route: Cc (contract: compat_v1). Shared `compat_v1` code; a denominator guard with no guard claim.

Quote pending (5b).

### `EPS32`

Route: Cc (contract: compat_v1). Shared `compat_v1` code; a denominator guard with no guard claim.

Quote pending (5b).

### `spectral flux lag`

Route: Cc (contract: compat_v1). Shared `FrontBuilder` (`front.rs:397-413`): the frame two back; the prototype `analyze.py:136`.

Quote pending (5b).

### `SPECTRUM_WIDTH`

Route: Cc (contract: scene API). `visualizer/docs/scenes.md:305-306`. The row is of the visualizer ledger; the source is listed here with the others.

Quote pending (5b).

### `SPECTRUM_ROWS`

Route: Cc (contract: scene API). `visualizer/docs/scenes.md:305-306`.

Quote pending (5b).

### `WAVEFORM_WIDTH`

Route: Cc (contract: scene API). `visualizer/docs/scenes.md:305-306`.

Quote pending (5b).
