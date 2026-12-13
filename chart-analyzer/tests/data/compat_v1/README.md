# `compat_v1` oracle

Golden numbers recorded from `origin/master` `2527a29d3` (the deployed Semantic Tone parity
target), before any code of the `viz-arch` branch existed. They pin `chart_analyzer::compat_v1`.

| File | What |
|---|---|
| `golden.json`, `golden.bin` | Per clip: the legacy `Front` curves, the full-length onset strength, per-row energy and an FNV-1a hash of the padded coarse spectrum, and the rounded bpm, pulse and feel. `golden.bin` is little-endian `f64`; `golden.json` holds `[offset, length]` (in values) of each curve. |
| `golden285.json` | The 285-D vector `assemble_semantic_tone_285` made at `2527a29d3` from the same clips and `fixtures::rune_61()`. |
| `gen_oracle.rs.txt`, `gen_oracle_285.rs.txt` | The generators. They call the legacy API and run only on a clean `2527a29d3` tree. |

The clips are made by `tests/support/compat_v1_fixtures.rs` and must not change: (a) a 15 s drum
and harmony clip at 120 bpm, (b) a 20 s soft piano at 60 bpm whose modern slow grid (C3) halves the
tempo the legacy path reads, (c) the same clip as (a) cut to 800 and 801 fine frames (`tempo_window()`
is 801), and (d) pushes of awkward sizes (`CHUNKS`).

## Record again (only for a new model)

```sh
git worktree add --detach ../wt-oracle 2527a29d3
cp chart-analyzer/tests/support/compat_v1_fixtures.rs ../wt-oracle/chart-analyzer/tests/support/
cp chart-analyzer/tests/data/compat_v1/gen_oracle.rs.txt ../wt-oracle/chart-analyzer/examples/gen_oracle.rs
cp chart-analyzer/tests/data/compat_v1/gen_oracle_285.rs.txt ../wt-oracle/database/examples/gen_oracle_285.rs
cd ../wt-oracle
cargo run --release -p chart_analyzer --example gen_oracle -- <out dir>
cargo run -p database --example gen_oracle_285 -- <out dir>/golden285.json
```

## Platforms

The numbers were recorded on aarch64 macOS. `compat_v1_parity` compares every `f64` to `1e-12`
and, in a release build on aarch64 only, the coarse spectrum bit for bit (`cargo test --release`). On other CPUs the FFT may round differently
in the last bit of an `f32`, so there the coarse spectrum is held to its per-row energy (`1e-9`
relative) and the 285-D test to a relative L2 error of `1e-6`.
