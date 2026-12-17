# P5-SOURCES: the sources the Phase 5 rows of class A, B and C (contract) quote

phase5-design.md (TASK-4.39 Phase 5, v2), section numbers below refer to it. Phase 5b quotes each
source at a pinned tag or file hash, with the file and line, and moves the row (or keeps it `none`,
with its reason). Nothing here changes a value. Rows `N`, `PRIOR_OCTAVES` and `novelty taper` are
quoted (5b-1); the contract rows below quote the line of the constant and the test that pins it (5b-2, R2).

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

Class A. Böck and Widmer, "Maximum Filter Vibrato Suppression for Onset Detection" (SuperFlux), Proc. of the 16th Int. Conference on Digital Audio Effects (DAFx-13), Maynooth, 2013. File `Boeck_Widmer_DAFx_2013.pdf` from `https://www.cp.jku.at/research/papers/Boeck_Widmer_DAFx_2013.pdf`, fetched 2026-12-14, sha256 `313b9767900fee8c8063ba032a34f2090624a402f4eef1d00713bea61a1f8fb1`, 7 pages. Section 2 "Proposed method", page 2, left column:

> The system processes the signal in a frame-wise manner. Thus the signal is divided into overlapping chunks of length N = 2048 samples, and each frame is weighted with a Hann window of the same length before being transformed to the spectral domain via the Discrete Fourier Transform (DFT).

The same page, right column, gives the sample rate of that setting: "... for a frame-rate fr = 200 fps and the standard sample-rate fs = 44.1 kHz of the audio signal."

Conversion. The paper's frame is 2048 / 44100 Hz = 46.44 ms with bins of 44100 / 2048 = 21.53 Hz. `front.rs:35` has `N = 1024` at `SR = 22050` (`front.rs:33`): 1024 / 22050 = 46.44 ms and 22050 / 1024 = 21.53 Hz. The frame length in time and the bin width are the paper's; only the sample rate is half, so the count of samples is half.

Differences, so that nothing is claimed that the paper does not say:
- The paper's window is "a Hann window". Ours is `np::hanning(n)` (`np.rs:11-19`), numpy's symmetric `np.hanning`, the same Hann shape with the denominator `n - 1`. The paper does not say symmetric or periodic.
- The paper's frame rate is 200 fps. Ours is `HOP = 220` at 22050 Hz, 100.23 fps. SuperFlux backs `N` only, not `HOP`.
- The paper's input to the flux is a 138-band quarter-tone filtered spectrogram (section 2); ours is the linear magnitude spectrogram of `front.rs` with its own bands. Only the frame length is claimed.

The value does not change. `N` is also read by the shared `compat_v1` code (`CONTRACT_COMPAT` does not list it, because its class is A: the paper's frame is the source, and a change would break the parity tests as well).

### `PRIOR_OCTAVES`

Class B (the width of the tempo prior). librosa 0.11.0 (git tag `0.11.0`, `https://raw.githubusercontent.com/librosa/librosa/0.11.0/`, fetched 2026-12-14). The prior is not in `librosa/beat.py`; that file only forwards it. `beat.py:236-242` calls `_tempo(onset_envelope=..., sr=sr, hop_length=hop_length, start_bpm=start_bpm, prior=prior)` and `beat.py:41-43` has `start_bpm: float = 120.0` and `tightness: float = 100`. The prior itself is in `librosa/feature/rhythm.py` (sha256 of the file at the tag `e7cb25f93af7c7ae6034a544227d4878b594c63e271567e5d1057b61aba081c8`):

- `feature/rhythm.py:288-289`: `start_bpm: float = 120,` and `std_bpm: float = 1.0,`
- `feature/rhythm.py:435-437`:

> # Weight the autocorrelation by a log-normal distribution
> if prior is None:
>     logprior = -0.5 * ((np.log2(bpms) - np.log2(start_bpm)) / std_bpm) ** 2

(`beat.py` itself has the sha256 `b2255477f6d9747c1a85abb340627104ddf5571f9d36777852d0c21a45ae6f00`, 699 lines.)

Ours, `visualizer/src/rhythm.rs:81-82,506-507`: `PRIOR_BPM = 150.0`, `PRIOR_OCTAVES = 1.0`, and `octaves = (bpm / PRIOR_BPM).log2() / PRIOR_OCTAVES; score * (-0.5 * octaves * octaves).exp()`. Since `log2(bpm / c) = log2(bpm) - log2(c)`, this is librosa's expression with `start_bpm = PRIOR_BPM` and `std_bpm = PRIOR_OCTAVES`: the same quantity. Only the **width** matches: `std_bpm = 1.0` octave is librosa's default, and `PRIOR_OCTAVES = 1.0`. The centre differs (150 against 120 bpm), so `PRIOR_BPM` is not claimed. The row is masked in production (`trusted_rhythm`), but the source of its value is exact.

### `novelty taper`

Class B (the width of the taper). libfmp v1.3.0 (`https://github.com/meinardmueller/libfmp`, tag `v1.3.0`, tag object `687ba7de4dbe87e915522b5f90045e0a97c06e8c`), file `libfmp/c4/c4s4_novelty_kernel.py` (sha256 `30c127db3399acdc4d7cd6e1f0cafdf59410e97a1e72065ea30f05f0eb92fc2d`, fetched 2026-12-14; the same bytes as `master` that day). It implements [FMP, Section 4.4.1] (Müller, Fundamentals of Music Processing). Foote 2000 ("Automatic audio segmentation using a measure of audio novelty", ICME 2000) could not be fetched in this phase, so no claim rests on it: the structure of the novelty method is Foote's, the width quoted here is libfmp's.

- `c4s4_novelty_kernel.py:29` `def compute_kernel_checkerboard_gaussian(L, var=1.0, normalize=True):`
- `c4s4_novelty_kernel.py:43-45`:

> taper = np.sqrt(1/2) / (L * var)
> axis = np.arange(-L, L+1)
> gaussian1D = np.exp(-taper**2 * (axis**2))

- `c4s4_novelty_kernel.py:55` `def compute_novelty_ssm(S, kernel=None, L=10, var=0.5, exclude=False):`, and `:71` `kernel = compute_kernel_checkerboard_gaussian(L=L, var=var)`: the novelty function's default is `var=0.5`.

Ours, `sections.rs:101-106,126-129`: `linspace_unit(m)` runs from -1 to 1, and the taper is `exp(-0.5 (2 v)^2)`. libfmp's taper is `exp(-(sqrt(1/2) / (L var))^2 axis^2) = exp(-axis^2 / (2 (L var)^2))`; with `v = axis / L` and `var = 0.5` it is `exp(-v^2 / (2 * 0.25)) = exp(-2 v^2) = exp(-0.5 (2 v)^2)`. The same function of `v`: a Gaussian with sigma `var = 0.5` of the half-width.

Differences of discretisation (the taper is the same, the kernel around it is not):
- libfmp's kernel has `2L + 1` points, with `axis = 0` in the middle and `np.sign(0) = 0`, so the middle row and column are zero. Ours has `m = 2k` points from -1 to 1, with no centre point (`sections.rs:125-129`), and the sign is positive where both indices are on the same side of the middle (`sections.rs:131-137`).
- libfmp's default `normalize=True` divides by `sum |kernel|`. Ours does not; it clips at 0 and scales so that the highest value is 1 (`sections.rs:108-112`).
- libfmp's input is a self-similarity matrix with `np.pad(S, L, mode='constant')`; ours is the cosine self-similarity band, edge-padded.

Only the taper width is claimed. The value does not change.

### `HOP`

Route: Cc (contract: compat_v1). Shared `compat_v1` code and the parity tests. madmom `HOP_SIZE = 441.` and `FPS = 100` are only anchors, from another method at another rate.

Quote: `src/front.rs:36` (`pub const HOP: usize = 220;`); the test `the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` (`src/front.rs:1551`) pins it, and the Semantic Tone parity tests (`database/tests/compat_v1_285_parity.rs`, `tests/compat_v1_parity.rs`) hold the output that depends on it byte for byte.

### `CN`

Route: Cc (contract: compat_v1). Shared `compat_v1` code and the parity tests; the origin is the prototype.

Quote: `src/front.rs:40` (`pub const CN: usize = 4096;`); the test `the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` (`src/front.rs:1551`) pins it, and the Semantic Tone parity tests (`database/tests/compat_v1_285_parity.rs`, `tests/compat_v1_parity.rs`) hold the output that depends on it byte for byte.

### `CHOP`

Route: Cc (contract: compat_v1). Shared `compat_v1` code and the parity tests; the origin is the prototype.

Quote: `src/front.rs:41` (`pub const CHOP: usize = 1102;`); the test `the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` (`src/front.rs:1551`) pins it, and the Semantic Tone parity tests (`database/tests/compat_v1_285_parity.rs`, `tests/compat_v1_parity.rs`) hold the output that depends on it byte for byte.

### `TIMBRE_BANDS`

Route: Cc (contract: compat_v1). Shared `compat_v1` code and the parity tests; the origin is the prototype.

Quote: `src/front.rs:51` (`pub(crate) const TIMBRE_BANDS: usize = 24;`); the test `the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` (`src/front.rs:1551`) pins it, and the Semantic Tone parity tests (`database/tests/compat_v1_285_parity.rs`, `tests/compat_v1_parity.rs`) hold the output that depends on it byte for byte.

### `TIMBRE_COEFFS`

Route: Cc (contract: compat_v1). Shared `compat_v1` code and the parity tests; librosa `mfcc(n_mfcc=20)` differs and is no source.

Quote: `src/front.rs:52` (`pub(crate) const TIMBRE_COEFFS: usize = 12;`); the test `the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` (`src/front.rs:1551`) pins it, and the Semantic Tone parity tests (`database/tests/compat_v1_285_parity.rs`, `tests/compat_v1_parity.rs`) hold the output that depends on it byte for byte.

### `SINC_LEN`

Route: Cc (contract: compat_v1). rubato 0.16.1 sinc resampler; `README.md:194-200` has 256 only as an example, not a default.

Quote: `src/decode.rs:43` (`const SINC_LEN: usize = 256;`); the test `the_resampler_filter_is_the_one_of_the_frozen_features` (`src/decode.rs:636`) pins it, and the parity tests hold the resampled PCM that feeds the features.

### `OVERSAMPLING`

Route: Cc (contract: compat_v1). rubato 0.16.1 sinc resampler; as `SINC_LEN`.

Quote: `src/decode.rs:44` (`const OVERSAMPLING: usize = 256;`); the test `the_resampler_filter_is_the_one_of_the_frozen_features` (`src/decode.rs:636`) pins it.

### `CHUNK`

Route: Cc (contract: compat_v1). The resampler's input frames per call (`src/decode.rs:46`, `const CHUNK: usize = 4096;`). For a rate that is not a whole ratio a different chunk moves some output samples by their last bits, so it is part of the `compat_v1` contract: the test `chunk_is_not_structural_it_moves_the_bits_of_a_rate_that_is_not_a_whole_ratio` (`src/decode.rs`) shows it, and the parity tests hold the PCM that feeds the features. No library source: rubato 0.16.1 takes any chunk size.

Quote: `src/decode.rs:46` and the test above.

### `HELD`

Route: Cc (contract: compat_v1). The output the resampler holds back so that the end can be trimmed (`src/decode.rs:284`, `const HELD: usize = 2 * CHUNK;`). It changes buffering only: the test `held_alone_changes_no_sample_bit_for_bit` (`src/decode.rs`) shows the PCM is the same bit for bit for any larger value, so the row stays in the contract only because `CHUNK` (above) is not structural and both feed the scan's `pcm_22k`.

Quote: `src/decode.rs:284` and the test above.

### `EPS`

Route: Cc (contract: compat_v1). Shared `compat_v1` code; a denominator guard with no guard claim.

Quote: `src/front.rs:45` (`pub const EPS: f64 = 1e-9;`); the test `the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` (`src/front.rs:1551`) pins it, and the Semantic Tone parity tests (`database/tests/compat_v1_285_parity.rs`, `tests/compat_v1_parity.rs`) hold the output that depends on it byte for byte.

### `EPS32`

Route: Cc (contract: compat_v1). Shared `compat_v1` code; a denominator guard with no guard claim.

Quote: `src/front.rs:47` (`pub(crate) const EPS32: f32 = 1e-9;`); the test `the_contract_constants_of_the_front_are_the_ones_of_the_frozen_features` (`src/front.rs:1551`) pins it, and the Semantic Tone parity tests (`database/tests/compat_v1_285_parity.rs`, `tests/compat_v1_parity.rs`) hold the output that depends on it byte for byte.

### `spectral flux lag`

Route: Cc (contract: compat_v1). Shared `FrontBuilder` (`front.rs:407-423`): the frame two back; the prototype `analyze.py:136`.

Quote: `src/front.rs:420` (the frame two back in `push_spectral_flux`); the test `push_spectral_flux_compares_a_frame_with_the_one_two_before` (`src/front.rs:1564`) pins it, and the prototype is `analyze.py:136`.

### `SPECTRUM_WIDTH`

Route: Cc (contract: scene API). `visualizer/docs/scenes.md:305-306`. The row is of the visualizer ledger; the source is listed here with the others.

Quote: `visualizer/src/scene/audio.rs:13` (`pub const SPECTRUM_WIDTH: usize = 256;`); `visualizer/docs/scenes.md:305` ("256 columns").

### `SPECTRUM_ROWS`

Route: Cc (contract: scene API). `visualizer/docs/scenes.md:305-306`.

Quote: `visualizer/src/scene/audio.rs:15` (`pub const SPECTRUM_ROWS: usize = 128;`); `visualizer/docs/scenes.md:305` ("by 128 rows").

### `WAVEFORM_WIDTH`

Route: Cc (contract: scene API). `visualizer/docs/scenes.md:305-306`.

Quote: `visualizer/docs/scenes.md:306` ("1024 stereo samples"); the constant is `WAVEFORM_WIDTH` in `visualizer/src/scene/audio.rs`.

### `MOMENTARY_S`

Class A (Wave C C1c, `P5-PARAMS.md#wc-c1c`). EBU Tech 3341, "Loudness Metering: 'EBU Mode' metering to supplement Loudness normalisation in accordance with EBU R 128", November 2023 (V4). File `tech3341.pdf` from `https://tech.ebu.ch/docs/tech/tech3341.pdf`, fetched 2026-12-16, sha256 `dd5a7b0b611024e616b86a42c89eed0ded33f3129afc1994204885216fa1619e`, 10 pages. Section 2.2 "Integration - times and methods, meter ballistics", item 1:

> The Momentary Loudness uses a sliding rectangular time window of length 0.4 s. The measurement is not gated.

Conversion. `loudness::MOMENTARY_S = 0.4` is that length in seconds. The chart's `loudness::momentary` is a centred mean of the K-weighted mean squares of the coarse frames over it (9 frames, 0.45 s, `half_of`: the window is centred on the frame, as `SHORT_TERM_S`'s is), and the live tracker's ring holds the 0.4 s of its hops (`rhythm.rs`, `LiveLoudness`). Test `conformance_the_momentary_window_is_four_tenths_of_a_second_to_a_frame`.

Differences, so that nothing is claimed that the text does not say: the window is centred here, not trailing (the analysis is offline); the update rate of a live meter (10 Hz) is the block step of `rhythm.rs` (100 ms, `BLOCK_OVERLAP`), a number that this text does not give.
