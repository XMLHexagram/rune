#!/bin/bash
export PATH="$HOME/.cargo/bin:$PATH" TMPDIR=/Volumes/SSD2T2/tmp CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1
R=/Volumes/SSD2T2/rune-losse-cache; V=$R/wt-viz-arch; BIN=/Volumes/SSD2T2/tmp/viz-arch/p5c-perf-bins
D=/Volumes/SSD2T2/rune-eval-data
g() { git -c core.fsmonitor=false "$@"; }
cd $R/wt-5c-377
export CARGO_TARGET_DIR=$R/5c-377e8dfa1-target
for c in ad8df1136 60929faf4; do
  g checkout -q -f --detach $c
  mkdir -p chart-analyzer/examples/support
  cp $V/chart-analyzer/examples/perf_gate.rs chart-analyzer/examples/
  cp $V/chart-analyzer/examples/support/guard.rs chart-analyzer/examples/support/
  cargo +1.98.1 build --release -p chart_analyzer --example perf_gate 2>&1 | tail -2
  cp $CARGO_TARGET_DIR/release/examples/perf_gate $BIN/perf_gate-$c
done
GUARD="--split dev --split-file $D/split.json --manifest $D/manifest.json"
T=/Volumes/SSD2T2/tmp/viz-arch/p5c-perf/tracks.txt
mkdir -p /Volumes/SSD2T2/tmp/viz-arch/p5c-bisect
for round in 1 2; do
  for n in 377e8dfa1 ad8df1136 60929faf4 head; do
    $BIN/perf_gate-$n time $GUARD --tracks $T --first 4 --reps 3 --out /Volumes/SSD2T2/tmp/viz-arch/p5c-bisect/$n-$round.json > /dev/null 2>&1
  done
done
echo BISECT-DONE
