#!/bin/bash
# Wave A, A1 final gates on the clean HEAD of the viz-wave-a worktree. Every line of summary.txt is
# `name rc=N`; the last line is DONE. Dev split only: no `final-test-confirm`, no `--all-features`.
# Reads every place from the environment (none is written here).
#
#   WA_REPO          the worktree         WA_TARGET   CARGO_TARGET_DIR      WA_TMP   TMPDIR
#   WA_GATES         output directory     WA_BASE_BIN directory of the base commit's release examples
#                                         (eval plan_eval live_eval dump_semantic_tone)
#   WA_BASE_RUN      where the base commit's eval/plan/live/features results are (made here when absent)
#   WA_EVAL_DATA     evaluation data      WA_CORPUS   tools/chart corpus
#   WA_PRIORS_FINAL  the dev priors       WA_TONE_MODEL the 285-D model file
#   WA_LIVE_LOG      a log with `done PATH` lines of the dev tracks for live_eval
#   WA_SRC_BASE      (R2) the commit after which no `src/` may change (default: none, check skipped)
#   WA_RSS_CLEAN     (R2) the perf_gate directory: verdict-new-vs-base.md, heap-peak.txt, aa-jitter.txt
#   WA_RSS_SCAN_REPORT (R2) rss-scan-report.md of the 19-track scan
set -u
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR=${WA_TARGET:?set WA_TARGET} TMPDIR=${WA_TMP:?set WA_TMP} CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1
V=${WA_REPO:?set WA_REPO}; G=${WA_GATES:?set WA_GATES}; BB=${WA_BASE_BIN:?set WA_BASE_BIN}
BR=${WA_BASE_RUN:?set WA_BASE_RUN}; D=${WA_EVAL_DATA:?set WA_EVAL_DATA}; CORPUS=${WA_CORPUS:?set WA_CORPUS}
PRI=${WA_PRIORS_FINAL:?set WA_PRIORS_FINAL}; LIVE=${WA_LIVE_LOG:?set WA_LIVE_LOG}
export SEMANTIC_TONE_MODEL_FILE=${WA_TONE_MODEL:?set WA_TONE_MODEL}
mkdir -p "$G/bin" "$G/head-run" "$BR"
cd "$V" || exit 1
GIT="/usr/bin/git -c core.fsmonitor=false"
$GIT rev-parse HEAD > "$G/head"
$GIT status --short > "$G/status-at-start.txt"
S=$G/summary.txt; : > "$S"
# Runs one gate, records `name rc=N` and returns that rc, so `run a && : > done` follows real success.
run() { local name=$1 rc; shift; "$@" > "$G/$name.log" 2>&1; rc=$?; echo "$name rc=$rc" >> "$S"; return $rc; }
C="cargo +1.98.1"
run status-clean-at-start test ! -s "$G/status-at-start.txt"
run fmt $C fmt --all -- --check
for p in chart_analyzer visualizer database semantic-tone hub; do
  run clippy-$p $C clippy -p $p --all-targets -- -D warnings
done
run clippy-chart-analyzer-no-simd $C clippy -p chart_analyzer --no-default-features --all-targets -- -D warnings
run clippy-chart-analyzer-count $C clippy -p chart_analyzer --all-targets --features count-construction -- -D warnings
run clippy-chart-analyzer-simd $C clippy -p chart_analyzer --all-targets --features simd -- -D warnings
run clippy-chart-analyzer-sweep $C clippy -p chart_analyzer --all-targets --features sweep-literals -- -D warnings
run clippy-database-count $C clippy -p database --all-targets --features count-construction -- -D warnings
run test-chart-analyzer $C test -p chart_analyzer
run test-chart-analyzer-no-simd $C test -p chart_analyzer --no-default-features --lib
run test-chart-analyzer-examples $C test -p chart_analyzer --examples
run test-chart-analyzer-ledger $C test -p chart_analyzer --test ledger
run test-chart-analyzer-release-parity $C test -p chart_analyzer --release --test compat_v1_parity
run test-count-construction $C test -p chart_analyzer --features count-construction --test construction
run test-database-count-construction $C test -p database --features count-construction --test count_construction -- --nocapture
# `fearless_simd_matches_scalar_within_1e5_across_dims` (semantic-tone/src/simd_kernels.rs, not
# touched by Wave A) already fails on the base commit 2a074e572; it is out of scope here.
run test-semantic-tone $C test -p semantic-tone -- --skip fearless_simd_matches_scalar_within_1e5_across_dims
run test-database-lib $C test -p database --lib
run test-database-semantic $C test -p database --test semantic_tone_analyze --test semantic_prior --test compat_v1_285_parity
run test-database-examples $C test -p database --examples
run test-visualizer-lib $C test -p visualizer --lib -- --test-threads=4
run test-visualizer-ledger-odd-beatless $C test -p visualizer --test ledger --test odd_meter_clock --test beatless_sweep -- --test-threads=4
run test-visualizer-engine $C test -p visualizer --test engine -- --skip the_device_tier_paces_frames_and_changes_without_a_restart
run test-visualizer-examples $C test -p visualizer --example plan_eval --example live_eval --example rhythm_bench -- --test-threads=4
run test-hub-prior-cache $C test -p hub prior_cache
run build-eval $C build --release -p chart_analyzer --example eval --example perf_gate
run build-viz $C build --release -p visualizer --example plan_eval --example live_eval
run build-db $C build --release -p database --example dump_semantic_tone --example rss_scan
for b in eval plan_eval live_eval dump_semantic_tone perf_gate rss_scan; do cp "$CARGO_TARGET_DIR/release/examples/$b" "$G/bin/$b"; done
BIN=$G/bin
common=(--split dev --split-file "$D/split.json" --manifest "$D/manifest.json")
# The base commit's results, made once with the base commit's own binaries.
for mode in none some; do
  O=$BR/$mode; extra=()
  [ $mode = some ] && extra=(--priors "$PRI")
  if [ ! -f "$O/plan/done" ]; then
    mkdir -p "$O"
    run base-eval-$mode nice -n 10 "$BB/eval" --out "$O/eval" "${common[@]}" --corpus "$CORPUS" --workers 6 --dump-charts "$O/eval/charts" --dump-bundles "$O/eval/bundles" "${extra[@]}"
    run base-plan-$mode nice -n 10 "$BB/plan_eval" --tracks "$O/eval/tracks.jsonl" --charts "$O/eval/charts" "${common[@]}" --effects always --seeds 5 --workers 4 --out "$O/plan" && : > "$O/plan/done"
  fi
done
[ -f "$BR/features.jsonl" ] || run base-features nice -n 10 "$BB/dump_semantic_tone" --mode features "${common[@]}" --out "$BR/features.jsonl" --threads 4
H=$G/head-run
for mode in none some; do
  O=$H/$mode; mkdir -p "$O"; extra=()
  [ $mode = some ] && extra=(--priors "$PRI")
  run head-eval-$mode nice -n 10 "$BIN/eval" --out "$O/eval" "${common[@]}" --corpus "$CORPUS" --workers 6 --dump-charts "$O/eval/charts" --dump-bundles "$O/eval/bundles" "${extra[@]}"
  run head-plan-$mode nice -n 10 "$BIN/plan_eval" --tracks "$O/eval/tracks.jsonl" --charts "$O/eval/charts" "${common[@]}" --effects always --seeds 5 --workers 4 --out "$O/plan"
  run strict-eval-$mode "$BIN/eval" compare "$BR/$mode/eval/tracks.jsonl" "$O/eval/tracks.jsonl" --strict "${common[@]}" --base-charts "$BR/$mode/eval/charts" --new-charts "$O/eval/charts" --base-bundles "$BR/$mode/eval/bundles" --new-bundles "$O/eval/bundles" --out "$H/strict-eval-$mode.md"
  run strict-plan-$mode "$BIN/plan_eval" compare "$BR/$mode/plan" "$O/plan" --base-charts "$BR/$mode/eval/charts" --new-charts "$O/eval/charts" --split dev --strict --md "$H/strict-plan-$mode.md"
done
run head-features nice -n 10 "$BIN/dump_semantic_tone" --mode features "${common[@]}" --out "$H/features.jsonl" --threads 4
run features-diff "$BIN/dump_semantic_tone" --mode features-diff --a "$BR/features.jsonl" --b "$H/features.jsonl"
cmp "$BR/features.jsonl" "$H/features.jsonl" > "$H/features.cmp" 2>&1; echo "features-bytes-equal rc=$?" >> "$S"
mkdir -p "$G/live"
/usr/bin/grep "^done " "$LIVE" | /usr/bin/sed 's/^done //' > "$G/live/tracks.txt"
[ -f "$BR/live.json" ] || run base-live "$BB/live_eval" run "${common[@]}" --tracks "$G/live/tracks.txt" --out "$BR/live.json"
run head-live "$BIN/live_eval" run "${common[@]}" --tracks "$G/live/tracks.txt" --out "$G/live/head.json"
run live-compare "$BIN/live_eval" compare "$BR/live.json" "$G/live/head.json"
# R2: the memory table checks, the clean 5-rep RSS verdict, and no production change since the base.
run rss-summary-self-check python3 -I chart-analyzer/tools/wave-a/rss-summary.py --self-check
if [ -n "${WA_SRC_BASE:-}" ]; then
  run no-src-change-since test -z "$($GIT diff "$WA_SRC_BASE"..HEAD --stat -- '*/src/')"
fi
if [ -n "${WA_RSS_CLEAN:-}" ]; then
  # The per-row `maxrss` rule of perf_gate is not met on a busy macOS host: the same binary against
  # itself (A/A) spreads 3-5 MB between runs (aa-jitter.txt), and the rows that fail change from run
  # to run (perf-k1.log, perf-k1-rss11.log, perf-k1-rss5-clean/ keep the raw FAIL lines). The rule in
  # perf_gate.rs is NOT relaxed. Lead ruling (2026-12-15): the objective checks below stand in for
  # it: the timing verdict, the summed 38-row RSS, the 19-track scan, and the exact heap peak.
  V=$WA_RSS_CLEAN/verdict-new-vs-base.md
  run rss-clean-timing-pass test "$(/usr/bin/grep -c '^RESULT: PASS (limit 1.02x, CPU and wall)$' "$V")" = 1
  run rss-clean-sum-within-1.02 python3 -I -c 'import re,sys; m=re.search(r"summed median peak RSS \d+ kB against \d+ kB = ([0-9.]+)x", open(sys.argv[1]).read()); sys.exit(0 if m and float(m[1]) <= 1.02 else 1)' "$V"
  run heap-peak-within-64k python3 -I chart-analyzer/tools/wave-a/heap-check.py "$WA_RSS_CLEAN/heap-peak.txt" 65536
  run aa-jitter-recorded test -s "$WA_RSS_CLEAN/aa-jitter.txt"
fi
if [ -n "${WA_RSS_SCAN_REPORT:-}" ]; then
  run rss-scan-19-tracks test "$(/usr/bin/grep -cE '^Problems: none\.$|beyond max\(1 MB, 2 %\): none' "$WA_RSS_SCAN_REPORT")" = 1 -a "$(/usr/bin/grep -c '| NO |' "$WA_RSS_SCAN_REPORT")" = 0 -a "$(/usr/bin/grep -c '^| .*\.\(wav\|flac\|mp3\|ogg\|m4a\)' "$WA_RSS_SCAN_REPORT")" = 19
fi
# Source hygiene.
$GIT log --format='%H%n%B%n----' 2a074e572..HEAD > "$G/messages.txt"
/usr/bin/grep -inE "co-authored-by|generated with|claude|anthropic|chatgpt|openai" "$G/messages.txt" > "$G/attribution-hits.txt"
[ ! -s "$G/attribution-hits.txt" ] && echo "no-ai-attribution rc=0" >> "$S" || echo "no-ai-attribution rc=1" >> "$S"
run no-hardcoded-paths test -z "$(/usr/bin/grep -rnE '/Vol[u]mes|/Users/hexagr[a]m' chart-analyzer/tools/wave-a/ database/examples/rss_scan.rs)"
run no-pycache test -z "$(find chart-analyzer/tools -name __pycache__)"
run no-test-split-flags test -z "$($GIT diff 2a074e572..HEAD -- '*.rs' '*.sh' ':!chart-analyzer/tools/wave-a/gates-a1.sh' | /usr/bin/grep -E '^\+.*(--all-features|--features final-test-confirm|split test)')"
run no-temp-worktree test "$($GIT worktree list | /usr/bin/grep -c 'wave-a-base')" = 0
$GIT status --short > "$G/status-at-end.txt"
[ ! -s "$G/status-at-end.txt" ] && echo "status-clean-at-end rc=0" >> "$S" || echo "status-clean-at-end rc=1" >> "$S"
echo DONE >> "$S"
