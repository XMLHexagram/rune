#!/bin/bash
export PATH="$HOME/.cargo/bin:$PATH" TMPDIR=${P5_TMP:?set P5_TMP} CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1
R=${P5_CACHE:?set P5_CACHE}; V=$R/wt-viz-arch; BIN=${P5_BINS:?set P5_BINS}
D=${P5_EVAL_DATA:?set P5_EVAL_DATA}
g() { git -c core.fsmonitor=false "$@"; }
# its own scratch worktree (never an existing one) and target, both removed at the end
W=$R/wt-bisect-tmp
g worktree add -q --detach $W ad8df1136 || exit 1
cd $W
export CARGO_TARGET_DIR=$R/bisect-tmp-target
for c in ad8df1136 60929faf4; do
  g checkout -q --detach $c
  mkdir -p chart-analyzer/examples/support
  cp $V/chart-analyzer/examples/perf_gate.rs chart-analyzer/examples/
  cp $V/chart-analyzer/examples/support/guard.rs chart-analyzer/examples/support/
  cargo +1.98.1 build --release -p chart_analyzer --example perf_gate 2>&1 | tail -2
  cp $CARGO_TARGET_DIR/release/examples/perf_gate $BIN/perf_gate-$c
done
GUARD="--split dev --split-file $D/split.json --manifest $D/manifest.json"
T=${P5_PERF:?set P5_PERF}/tracks.txt
mkdir -p ${P5_BISECT:?set P5_BISECT}
for round in 1 2; do
  for n in 377e8dfa1 ad8df1136 60929faf4 head; do
    $BIN/perf_gate-$n time $GUARD --tracks $T --first 4 --reps 3 --out ${P5_BISECT:?set P5_BISECT}/$n-$round.json > /dev/null 2>&1
  done
done
cd $V; g worktree remove --force $W; rm -rf $R/bisect-tmp-target
echo BISECT-DONE
