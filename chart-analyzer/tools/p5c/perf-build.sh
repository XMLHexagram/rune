#!/bin/bash
export PATH="$HOME/.cargo/bin:$PATH" TMPDIR=${P5_TMP:?set P5_TMP} CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1
R=${P5_CACHE:?set P5_CACHE}; V=$R/wt-viz-arch; D=${P5_BINS:?set P5_BINS}; mkdir -p $D
g() { git -c core.fsmonitor=false "$@"; }
cd $V
g worktree add -q --detach $R/wt-5c-377 377e8dfa1
g worktree add -q --detach $R/wt-5c-base f57974b46
g worktree add -q --detach $R/wt-5c-p0 ae587d38e
for w in wt-5c-377 wt-5c-base wt-5c-p0; do
  mkdir -p $R/$w/chart-analyzer/examples/support
  cp $V/chart-analyzer/examples/perf_gate.rs $R/$w/chart-analyzer/examples/
  cp $V/chart-analyzer/examples/support/guard.rs $R/$w/chart-analyzer/examples/support/
done
(cd $R/wt-5c-base && git apply ${P5_DEPS_PATCH:?set P5_DEPS_PATCH} 2>&1 | head -3)
for pair in "wt-5c-377:377e8dfa1:" "wt-5c-base:f57974b46:" "wt-5c-p0:ae587d38e:--cfg perf_legacy"; do
  IFS=: read w n flags <<< "$pair"
  cd $R/$w; export CARGO_TARGET_DIR=$R/5c-$n-target; export RUSTFLAGS="$flags"
  cargo +1.98.1 build --release -p chart_analyzer --example perf_gate && cp $CARGO_TARGET_DIR/release/examples/perf_gate $D/perf_gate-$n || echo FAIL-$n
done
echo PERF-BUILD-DONE
