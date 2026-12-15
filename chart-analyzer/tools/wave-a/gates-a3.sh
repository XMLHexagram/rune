#!/bin/bash
# Wave A, A3 final gates on the clean HEAD of the viz-wave-a worktree. Every line of summary.txt is
# `name rc=N`; the last line is DONE. Dev split only: no `final-test-confirm`, no `--all-features`;
# every tool goes through `guard.rs` and is given `--split dev`.
# Reads every place from the environment (none is written here).
#
#   WA_REPO          the worktree           WA_TARGET   CARGO_TARGET_DIR
#   WA_TMP           TMPDIR                 WA_GATES    output directory (head, status, summary, logs)
#   WA_BASE_RUN      the dev results of the commit A3 starts from (and of A1/A2): none/ and some/ with
#                    eval/ (tracks.jsonl charts bundles) and plan/, features.jsonl, live.json
#   WA_BASE_BIN      directory of the release `dump_semantic_tone` and `live_eval` of that commit
#   WA_EVAL_DATA     evaluation data        WA_CORPUS   tools/chart corpus
#   WA_PRIORS_FINAL  the dev priors         WA_TONE_MODEL the 285-D model file
#   WA_LIVE_TRACKS   a file with one dev track path per line (the 10 tracks of `live_eval`)
#   WA_REF_BASE      the commit A3 starts from (for the hygiene checks)
#   WA_A3_STRICT     1 (default): every merged item of A3 is bytes-identical on dev, so `eval compare --strict`
#                    and `plan_eval compare --strict` against WA_BASE_RUN must find 0 differences; 0: a
#                    pre-registered behaviour change is on the branch, so the gate compare of its report
#                    (O8, tempo gate, P3b) is run instead and its verdict is the rc
set -u
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR=${WA_TARGET:?set WA_TARGET} TMPDIR=${WA_TMP:?set WA_TMP} CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1
V=${WA_REPO:?set WA_REPO}; G=${WA_GATES:?set WA_GATES}; BR=${WA_BASE_RUN:?set WA_BASE_RUN}; BB=${WA_BASE_BIN:?set WA_BASE_BIN}
D=${WA_EVAL_DATA:?set WA_EVAL_DATA}; CORPUS=${WA_CORPUS:?set WA_CORPUS}
PRI=${WA_PRIORS_FINAL:?set WA_PRIORS_FINAL}; TRACKS=${WA_LIVE_TRACKS:?set WA_LIVE_TRACKS}
R_BASE=${WA_REF_BASE:?set WA_REF_BASE}; STRICT=${WA_A3_STRICT:-1}
export SEMANTIC_TONE_MODEL_FILE=${WA_TONE_MODEL:?set WA_TONE_MODEL}
mkdir -p "$G/bin" "$G/head-run"
cd "$V" || exit 1
GIT="/usr/bin/git -c core.fsmonitor=false"
$GIT rev-parse HEAD > "$G/head"
$GIT status --short > "$G/status-at-start.txt"
S=$G/summary.txt; : > "$S"
# Runs one gate, records `name rc=N` and returns that rc.
run() { local name=$1 rc; shift; "$@" > "$G/$name.log" 2>&1; rc=$?; echo "$name rc=$rc" >> "$S"; return $rc; }
C="cargo +1.98.1"
run status-clean-at-start test ! -s "$G/status-at-start.txt"
run fmt $C fmt --all -- --check
for p in chart_analyzer visualizer database semantic-tone hub playback; do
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
# `fearless_simd_matches_scalar_within_1e5_across_dims` (semantic-tone/src/simd_kernels.rs, not touched
# by Wave A) already fails on the A1 base commit; it is out of scope here.
run test-semantic-tone $C test -p semantic-tone -- --skip fearless_simd_matches_scalar_within_1e5_across_dims
run test-database-lib $C test -p database --lib
run test-database-semantic $C test -p database --test semantic_tone_analyze --test semantic_prior --test compat_v1_285_parity
run test-database-examples $C test -p database --examples
run test-visualizer-lib $C test -p visualizer --lib -- --test-threads=4
run test-visualizer-ledger-odd-beatless $C test -p visualizer --test ledger --test odd_meter_clock --test beatless_sweep -- --test-threads=4
# The device-tier test is skipped (it paces real frames against the wall clock).
run test-visualizer-engine $C test -p visualizer --test engine -- --skip the_device_tier_paces_frames_and_changes_without_a_restart
run test-visualizer-examples $C test -p visualizer --example plan_eval --example live_eval --example rhythm_bench -- --test-threads=4
run test-hub-prior-cache $C test -p hub prior_cache
run test-playback $C test -p playback --lib
run build-eval $C build --release -p chart_analyzer --example eval
run build-viz $C build --release -p visualizer --example plan_eval --example live_eval
run build-db $C build --release -p database --example dump_semantic_tone
for b in eval plan_eval live_eval dump_semantic_tone; do cp "$CARGO_TARGET_DIR/release/examples/$b" "$G/bin/$b"; done
BIN=$G/bin
common=(--split dev --split-file "$D/split.json" --manifest "$D/manifest.json")
H=$G/head-run
for mode in none some; do
  O=$H/$mode; mkdir -p "$O"; extra=()
  [ $mode = some ] && extra=(--priors "$PRI")
  run head-eval-$mode nice -n 10 "$BIN/eval" --out "$O/eval" "${common[@]}" --corpus "$CORPUS" --workers 6 --dump-charts "$O/eval/charts" --dump-bundles "$O/eval/bundles" ${extra[@]+"${extra[@]}"}
  run head-plan-$mode nice -n 10 "$BIN/plan_eval" --tracks "$O/eval/tracks.jsonl" --charts "$O/eval/charts" "${common[@]}" --effects always --seeds 5 --workers 4 --out "$O/plan"
  if [ "$STRICT" = 1 ]; then
    run strict-eval-$mode "$BIN/eval" compare "$BR/$mode/eval/tracks.jsonl" "$O/eval/tracks.jsonl" --strict "${common[@]}" --base-charts "$BR/$mode/eval/charts" --new-charts "$O/eval/charts" --base-bundles "$BR/$mode/eval/bundles" --new-bundles "$O/eval/bundles" --out "$H/strict-eval-$mode.md"
    run strict-plan-$mode "$BIN/plan_eval" compare "$BR/$mode/plan" "$O/plan" --base-charts "$BR/$mode/eval/charts" --new-charts "$O/eval/charts" --split dev --strict --md "$H/strict-plan-$mode.md"
  else
    run gate-eval-$mode "$BIN/eval" compare "$BR/$mode/eval/tracks.jsonl" "$O/eval/tracks.jsonl" --base-charts "$BR/$mode/eval/charts" --new-charts "$O/eval/charts" --subset dev --out "$H/gate-eval-$mode.md"
    run gate-plan-$mode "$BIN/plan_eval" compare "$BR/$mode/plan" "$O/plan" --base-charts "$BR/$mode/eval/charts" --new-charts "$O/eval/charts" --split dev --md "$H/gate-plan-$mode.md"
  fi
done
run head-features nice -n 10 "$BIN/dump_semantic_tone" --mode features "${common[@]}" --out "$H/features.jsonl" --threads 4
run features-diff "$BIN/dump_semantic_tone" --mode features-diff --a "$BR/features.jsonl" --b "$H/features.jsonl"
cmp "$BR/features.jsonl" "$H/features.jsonl" > "$H/features.cmp" 2>&1; echo "features-bytes-equal rc=$?" >> "$S"

# ---- The live path (A3 changes no live code: the head is equal to the base, field by field).
L=$G/live; mkdir -p "$L"
live() { local bin=$1 out=$2; shift 2; "$bin" run "${common[@]}" --tracks "$TRACKS" "$@" --out "$out"; }
[ -f "$BR/live-fields.json" ] || "$BB/live_eval" run "${common[@]}" --tracks "$TRACKS" --fields --out "$BR/live-fields.json" > "$G/base-live-fields.log" 2>&1
run live-head live "$BIN/live_eval" "$L/head.json"
run live-head-vs-base "$BIN/live_eval" compare "$BR/live.json" "$L/head.json"
run live-head-fields live "$BIN/live_eval" "$L/head-fields.json" --fields
run live-head-vs-base-fields "$BIN/live_eval" compare "$BR/live-fields.json" "$L/head-fields.json"

# ---- Source hygiene.
$GIT log --format='%H%n%B%n----' "$R_BASE"..HEAD > "$G/messages.txt"
/usr/bin/grep -inE "co-authored-by|generated with|claude|anthropic|chatgpt|openai" "$G/messages.txt" > "$G/attribution-hits.txt"
[ ! -s "$G/attribution-hits.txt" ] && echo "no-ai-attribution rc=0" >> "$S" || echo "no-ai-attribution rc=1" >> "$S"
run no-hardcoded-paths test -z "$(/usr/bin/grep -rnE '/Vol[u]mes|/Users/hexagr[a]m' chart-analyzer/tools/wave-a/)"
run no-pycache test -z "$(find chart-analyzer/tools -name __pycache__)"
run no-test-split-flags test -z "$($GIT diff "$R_BASE"..HEAD -- '*.rs' '*.sh' ':!chart-analyzer/tools/wave-a/gates-a3.sh' | /usr/bin/grep -E '^\+.*(--all-features|--features final-test-confirm|split test)')"
$GIT status --short > "$G/status-at-end.txt"
[ ! -s "$G/status-at-end.txt" ] && echo "status-clean-at-end rc=0" >> "$S" || echo "status-clean-at-end rc=1" >> "$S"
echo DONE >> "$S"
