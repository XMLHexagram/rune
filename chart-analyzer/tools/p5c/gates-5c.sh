#!/bin/bash
# Phase 5c final gates on the clean HEAD of wt-viz-arch. Every line of summary.txt is `name rc=N`.
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR=/Volumes/SSD2T2/rune-losse-cache/viz-arch-target TMPDIR=/Volumes/SSD2T2/tmp CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1
G=/Volumes/SSD2T2/tmp/viz-arch/p5c-gates
B=/Volumes/SSD2T2/tmp/viz-arch/p5a-base
D=/Volumes/SSD2T2/rune-eval-data
CORPUS=/Users/hexagram/Projects/rune-losse/tools/chart
PRI=/Volumes/SSD2T2/tmp/viz-arch/p3b/dev_priors_final.jsonl
OOF=/Volumes/SSD2T2/tmp/viz-arch/p3b/dev_priors_oof_solo.jsonl
R=/Volumes/SSD2T2/rune-losse-cache
V=$R/wt-viz-arch
mkdir -p $G/bin $G/head-run $G/live $G/p3b
cd $V
/usr/bin/git -c core.fsmonitor=false rev-parse HEAD > $G/head
/usr/bin/git -c core.fsmonitor=false status --short > $G/status-at-start.txt
S=$G/summary.txt
: > $S
run() { name=$1; shift; "$@" > $G/$name.log 2>&1; echo "$name rc=$?" >> $S; }
C="cargo +1.98.1"
export SEMANTIC_TONE_MODEL_FILE=/Volumes/SSD2T2/tmp/viz-arch/semantic_tone_285d_fp16.bin
run fmt $C fmt --all -- --check
run clippy-chart-analyzer $C clippy -p chart_analyzer --all-targets -- -D warnings
run clippy-chart-analyzer-count $C clippy -p chart_analyzer --all-targets --features count-construction -- -D warnings
run clippy-chart-analyzer-sweep $C clippy -p chart_analyzer --all-targets --features sweep-literals -- -D warnings
run clippy-visualizer $C clippy -p visualizer --all-targets -- -D warnings
run clippy-database $C clippy -p database --all-targets -- -D warnings
run clippy-database-count $C clippy -p database --all-targets --features count-construction -- -D warnings
run clippy-hub $C clippy -p hub --all-targets -- -D warnings
run test-chart-analyzer $C test -p chart_analyzer
run test-chart-analyzer-examples $C test -p chart_analyzer --examples
run test-chart-analyzer-sweep $C test -p chart_analyzer --features sweep-literals --lib sweep
run test-chart-analyzer-release-parity $C test -p chart_analyzer --release --test compat_v1_parity
run test-count-construction $C test -p chart_analyzer --features count-construction --test construction
run test-database-count-construction $C test -p database --features count-construction --test count_construction -- --nocapture
run test-visualizer-lib $C test -p visualizer --lib -- --test-threads=4
run test-visualizer-ledger-odd-beatless $C test -p visualizer --lib --test ledger --test odd_meter_clock --test beatless_sweep -- --test-threads=4
run test-visualizer-engine $C test -p visualizer --test engine -- --skip the_device_tier_paces_frames_and_changes_without_a_restart
run test-visualizer-examples $C test -p visualizer --example plan_eval --example live_eval --example rhythm_bench -- --test-threads=4
run test-database-lib $C test -p database --lib
run test-database-semantic $C test -p database --test semantic_tone_analyze --test semantic_prior --test compat_v1_285_parity
run test-database-example $C test -p database --example dump_semantic_tone
run test-hub-prior-cache $C test -p hub prior_cache
run build-eval $C build --release -p chart_analyzer --example eval --example perf_gate
run build-viz $C build --release -p visualizer --example plan_eval --example live_eval
run build-db $C build --release -p database --example dump_semantic_tone
for b in eval plan_eval live_eval dump_semantic_tone perf_gate; do cp $CARGO_TARGET_DIR/release/examples/$b $G/bin/$b; done
BIN=$G/bin
H=$G/head-run
common="--split dev --split-file $D/split.json --manifest $D/manifest.json"
for mode in none some; do
  O=$H/$mode; mkdir -p $O
  extra=""; [ $mode = some ] && extra="--priors $PRI"
  run head-eval-$mode nice -n 10 $BIN/eval --out $O/eval $common --corpus $CORPUS --workers 6 --dump-charts $O/eval/charts --dump-bundles $O/eval/bundles $extra
  run head-plan-$mode nice -n 10 $BIN/plan_eval --tracks $O/eval/tracks.jsonl --charts $O/eval/charts $common --effects always --seeds 5 --workers 4 --out $O/plan
  run strict-eval-$mode $BIN/eval compare $B/$mode/eval/tracks.jsonl $O/eval/tracks.jsonl --strict $common --base-charts $B/$mode/eval/charts --new-charts $O/eval/charts --base-bundles $B/$mode/eval/bundles --new-bundles $O/eval/bundles --out $H/strict-eval-$mode.md
  run strict-plan-$mode $BIN/plan_eval compare $B/$mode/plan $O/plan --base-charts $B/$mode/eval/charts --new-charts $O/eval/charts --split dev --strict --md $H/strict-plan-$mode.md
done
run head-features nice -n 10 $BIN/dump_semantic_tone --mode features $common --out $H/features.jsonl --threads 4
cmp $B/features.jsonl $H/features.jsonl > $H/features.cmp 2>&1; echo "features-bytes-equal rc=$?" >> $S
# P3b dual-prior gate on the head: f_none, f_some (final priors), f_oof (out-of-fold priors), cached front
P=/Volumes/SSD2T2/tmp/viz-arch/p5
for tag in none some oof; do
  O=$G/p3b/f_$tag; extra=""
  dm="--drum-measure"
  [ $tag = some ] && extra="--priors $PRI" && dm=""
  [ $tag = oof ] && extra="--priors $OOF" && dm=""
  run p3b-eval-$tag nice -n 10 $BIN/eval --out $O $common --corpus $CORPUS --dataset ballroom --dataset gtzan --dataset asap --dataset smd --workers 6 --front-cache $P/front-cache $dm $extra
done
run p3b-gate /Volumes/SSD2T2/tmp/viz-arch/venv/bin/python $P/p3b-gate.py $G/p3b
run live-prep true
/usr/bin/grep "^done " /Volumes/SSD2T2/tmp/viz-arch/p5a-gates/live/head.log | /usr/bin/sed 's/^done //' > $G/live/tracks.txt
run live-run $BIN/live_eval run $common --tracks $G/live/tracks.txt --out $G/live/head.json
$BIN/live_eval compare /Volumes/SSD2T2/tmp/viz-arch/p5a-gates/live/f57974b46.json $G/live/head.json > $G/live/compare.txt 2>&1; echo "live-eval-compare rc=$? $(/usr/bin/tail -2 $G/live/compare.txt | /usr/bin/tr '\n' ' ')" >> $S
echo DONE >> $S
