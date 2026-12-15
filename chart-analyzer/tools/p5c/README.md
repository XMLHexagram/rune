# tools/p5c

The scripts of Phase 5c (the nested sweeps of the analyzer params, the final gates, the perf record). None of
them holds a path of one machine: each reads its places from the environment and stops with a message when one
is missing (`${VAR:?...}` in the shell scripts, `os.environ[...]` in the Python ones).

| variable | what it is |
|---|---|
| `P5_REPO` | the worktree of the `viz-arch` branch |
| `P5_CACHE` | the directory that holds the worktrees (`$P5_CACHE/wt-viz-arch`) and the build targets |
| `P5_TARGET` | the `CARGO_TARGET_DIR` of the final gates |
| `P5_TMP` | scratch directory for `TMPDIR` |
| `P5_WORK` | the work directory of the sweeps (`bin/eval`, `bin/plan_eval`, `front-cache/`, `synth/`, `5c/`) |
| `P5_EVAL_DATA` | the evaluation data (`split.json`, `manifest.json`, the dataset folders) |
| `P5_CORPUS` | the `tools/chart` corpus directory |
| `P5_BASE` | the `p5a-base` run (`none/`, `some/`, `features.jsonl`) |
| `P5_PRIORS_FINAL`, `P5_PRIORS_OOF` | the P3b prior files of the dual-prior gate |
| `P5_TONE_MODEL` | the 285-D semantic tone model file |
| `P5_LIVE_HEAD_LOG`, `P5_LIVE_BASE_JSON` | the `live_eval` track list and the base result |
| `P5_GATES`, `P5_PERF`, `P5_BINS`, `P5_BISECT` | output directories of the gates, the perf matrices, the built `perf_gate` binaries and the bisection |
| `P5_DEPS_PATCH` | the patch that lets `f57974b46` build the final `perf_gate` |
| `P5_PY` | a Python with numpy and scipy for the fit and guard scripts |

`bisect.sh` makes its own scratch worktree and target and removes both at the end; it never touches another worktree.
`perf_gate.sh` runs with `nice -n 5` unless `PERF_NO_NICE=1`.
