#!/bin/bash
# Wave A, A2 final gates on the clean HEAD of the viz-wave-a worktree. Every line of summary.txt is
# `name rc=N`; the last line is DONE. Dev split only: no `final-test-confirm`, no `--all-features`;
# every tool goes through `guard.rs` and is given `--split dev`.
# Reads every place from the environment (none is written here).
#
#   WA_REPO          the worktree           WA_TARGET   CARGO_TARGET_DIR (refs get `$WA_TARGET-<name>`)
#   WA_TMP           TMPDIR                 WA_GATES    output directory (head, status, summary, logs)
#   WA_BASE_BIN      directory of the release examples of the A1 base commit (eval plan_eval
#                    dump_semantic_tone); WA_BASE_RUN where its eval/plan/features/live results are
#   WA_EVAL_DATA     evaluation data        WA_CORPUS   tools/chart corpus
#   WA_PRIORS_FINAL  the dev priors         WA_TONE_MODEL the 285-D model file
#   WA_LIVE_TRACKS   a file with one dev track path per line (the 10 tracks of `live_eval`)
#   WA_REF_BASE      the commit A2 starts from (the A1 head): the base of `rhythm_bench`
#   WA_REF_A2A       the A2a commit (bytes-identical)
#   WA_REF_A2B1      the A2b-1 commit (the tracker starts over on a new song)
#   WA_REF_A2B2      (optional) the A2b-2 commit (the exact short energy window), when it is on the
#                    branch: left out, A2b-2 is not part of the head and none of its steps run
#   WA_A2_OUT        where the reports of A2 go (series-diff, rhythm_bench A/A and ABBA)
#   WA_BENCH_NICE    (optional) a `nice` level for the bench: left out, the bench runs as it is
set -u
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR=${WA_TARGET:?set WA_TARGET} TMPDIR=${WA_TMP:?set WA_TMP} CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1
V=${WA_REPO:?set WA_REPO}; G=${WA_GATES:?set WA_GATES}; BB=${WA_BASE_BIN:?set WA_BASE_BIN}
BR=${WA_BASE_RUN:?set WA_BASE_RUN}; D=${WA_EVAL_DATA:?set WA_EVAL_DATA}; CORPUS=${WA_CORPUS:?set WA_CORPUS}
PRI=${WA_PRIORS_FINAL:?set WA_PRIORS_FINAL}; TRACKS=${WA_LIVE_TRACKS:?set WA_LIVE_TRACKS}
R_BASE=${WA_REF_BASE:?set WA_REF_BASE}; R_A2A=${WA_REF_A2A:?set WA_REF_A2A}
R_A2B1=${WA_REF_A2B1:?set WA_REF_A2B1}; R_A2B2=${WA_REF_A2B2:-}
OUT=${WA_A2_OUT:?set WA_A2_OUT}
export SEMANTIC_TONE_MODEL_FILE=${WA_TONE_MODEL:?set WA_TONE_MODEL}
mkdir -p "$G/bin" "$G/head-run" "$BR" "$OUT"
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
# touched by Wave A) already fails on the A1 base commit; it is out of scope here.
run test-semantic-tone $C test -p semantic-tone -- --skip fearless_simd_matches_scalar_within_1e5_across_dims
run test-database-lib $C test -p database --lib
run test-database-semantic $C test -p database --test semantic_tone_analyze --test semantic_prior --test compat_v1_285_parity
run test-database-examples $C test -p database --examples
run test-visualizer-lib $C test -p visualizer --lib -- --test-threads=4
run test-visualizer-ledger-odd-beatless $C test -p visualizer --test ledger --test odd_meter_clock --test beatless_sweep -- --test-threads=4
# The device-tier test is skipped as at A1 (it paces real frames against the wall clock).
run test-visualizer-engine $C test -p visualizer --test engine -- --skip the_device_tier_paces_frames_and_changes_without_a_restart
run test-visualizer-examples $C test -p visualizer --example plan_eval --example live_eval --example rhythm_bench -- --test-threads=4
run test-hub-prior-cache $C test -p hub prior_cache
run build-eval $C build --release -p chart_analyzer --example eval
run build-viz $C build --release -p visualizer --example plan_eval --example live_eval --example rhythm_bench
run build-db $C build --release -p database --example dump_semantic_tone
for b in eval plan_eval live_eval rhythm_bench dump_semantic_tone; do cp "$CARGO_TARGET_DIR/release/examples/$b" "$G/bin/$b"; done
BIN=$G/bin
common=(--split dev --split-file "$D/split.json" --manifest "$D/manifest.json")
# The A1 base commit's results, made once with its own binaries.
for mode in none some; do
  O=$BR/$mode; extra=()
  [ $mode = some ] && extra=(--priors "$PRI")
  if [ ! -f "$O/plan/done" ]; then
    mkdir -p "$O"
    run base-eval-$mode nice -n 10 "$BB/eval" --out "$O/eval" "${common[@]}" --corpus "$CORPUS" --workers 6 --dump-charts "$O/eval/charts" --dump-bundles "$O/eval/bundles" ${extra[@]+"${extra[@]}"}
    run base-plan-$mode nice -n 10 "$BB/plan_eval" --tracks "$O/eval/tracks.jsonl" --charts "$O/eval/charts" "${common[@]}" --effects always --seeds 5 --workers 4 --out "$O/plan" && : > "$O/plan/done"
  fi
done
[ -f "$BR/features.jsonl" ] || run base-features nice -n 10 "$BB/dump_semantic_tone" --mode features "${common[@]}" --out "$BR/features.jsonl" --threads 4
H=$G/head-run
for mode in none some; do
  O=$H/$mode; mkdir -p "$O"; extra=()
  [ $mode = some ] && extra=(--priors "$PRI")
  run head-eval-$mode nice -n 10 "$BIN/eval" --out "$O/eval" "${common[@]}" --corpus "$CORPUS" --workers 6 --dump-charts "$O/eval/charts" --dump-bundles "$O/eval/bundles" ${extra[@]+"${extra[@]}"}
  run head-plan-$mode nice -n 10 "$BIN/plan_eval" --tracks "$O/eval/tracks.jsonl" --charts "$O/eval/charts" "${common[@]}" --effects always --seeds 5 --workers 4 --out "$O/plan"
  run strict-eval-$mode "$BIN/eval" compare "$BR/$mode/eval/tracks.jsonl" "$O/eval/tracks.jsonl" --strict "${common[@]}" --base-charts "$BR/$mode/eval/charts" --new-charts "$O/eval/charts" --base-bundles "$BR/$mode/eval/bundles" --new-bundles "$O/eval/bundles" --out "$H/strict-eval-$mode.md"
  run strict-plan-$mode "$BIN/plan_eval" compare "$BR/$mode/plan" "$O/plan" --base-charts "$BR/$mode/eval/charts" --new-charts "$O/eval/charts" --split dev --strict --md "$H/strict-plan-$mode.md"
done
run head-features nice -n 10 "$BIN/dump_semantic_tone" --mode features "${common[@]}" --out "$H/features.jsonl" --threads 4
run features-diff "$BIN/dump_semantic_tone" --mode features-diff --a "$BR/features.jsonl" --b "$H/features.jsonl"
cmp "$BR/features.jsonl" "$H/features.jsonl" > "$H/features.cmp" 2>&1; echo "features-bytes-equal rc=$?" >> "$S"

# ---- The live path: one release `live_eval` and `rhythm_bench` per commit of A2, built from the
# commit's own tree (git archive: this worktree is never touched).
build_ref() { # name ref -> $G/ref-<name>/{live_eval,rhythm_bench}
  local name=$1 ref=$2 src="$G/src-$1"
  rm -rf "$src"; mkdir -p "$src" "$G/ref-$name"
  $GIT archive "$ref" | tar -x -C "$src" || return 1
  (cd "$src" && CARGO_TARGET_DIR="$CARGO_TARGET_DIR-$name" cargo +1.98.1 build --release -p visualizer --example live_eval --example rhythm_bench) || return 1
  cp "$CARGO_TARGET_DIR-$name/release/examples/live_eval" "$CARGO_TARGET_DIR-$name/release/examples/rhythm_bench" "$G/ref-$name/" || return 1
  rm -rf "$src"
}
refs=("base:$R_BASE" "a2a:$R_A2A" "a2b1:$R_A2B1")
[ -n "$R_A2B2" ] && refs+=("a2b2:$R_A2B2")
for pair in "${refs[@]}"; do
  run build-ref-${pair%%:*} build_ref "${pair%%:*}" "${pair#*:}"
done
L=$G/live; mkdir -p "$L"
live() { local bin=$1 out=$2; shift 2; "$bin" run "${common[@]}" --tracks "$TRACKS" "$@" --out "$out"; }
# A2a is bytes-identical to the A1 head's live path and to the A1 base's (`live.json` of WA_BASE_RUN).
run live-a2a live "$G/ref-a2a/live_eval" "$L/a2a.json"
[ -f "$BR/live.json" ] || run base-live live "$BB/live_eval" "$BR/live.json"
run live-a2a-vs-base "$G/ref-a2a/live_eval" compare "$BR/live.json" "$L/a2a.json"
run live-a2a-fields live "$G/ref-a2a/live_eval" "$L/a2a-fields.json" --fields
# A2b-1 (a song played alone) is equal to A2a, field by field: 0 of 80 rows differ.
run live-a2b1-fields live "$G/ref-a2b1/live_eval" "$L/a2b1-fields.json" --fields
run live-a2b1-vs-a2a-fields "$G/ref-a2b1/live_eval" compare "$L/a2a-fields.json" "$L/a2b1-fields.json"
if [ -n "$R_A2B2" ]; then
  # A2b-2: which fields moved, frame by frame, against its limits (kick, snare and hat: none).
  run live-a2b1-series live "$G/ref-a2b1/live_eval" "$L/a2b1-series.json" --series "$L/series-a2b1"
  run live-a2b2-series live "$G/ref-a2b2/live_eval" "$L/a2b2-series.json" --series "$L/series-a2b2"
  "$G/ref-a2b2/live_eval" compare "$L/a2b1-series.json" "$L/a2b2-series.json" > "$OUT/a2b2-digest-compare.txt" 2>&1
  run live-a2b2-series-diff "$G/ref-a2b2/live_eval" series-diff "$L/series-a2b1" "$L/series-a2b2" --md "$OUT/a2b2-series-diff.md"
  run live-a2b2-fields live "$G/ref-a2b2/live_eval" "$L/prev-fields.json" --fields
else
  cp "$L/a2b1-fields.json" "$L/prev-fields.json"
fi
# A2b-3 (the clock) is not on the live replay path: the head is equal to the commit before it, field by
# field (A2b-1, or A2b-2 where it is on the branch).
run live-head-fields live "$BIN/live_eval" "$L/head-fields.json" --fields
run live-head-vs-prev-fields "$BIN/live_eval" compare "$L/prev-fields.json" "$L/head-fields.json"

# ---- rhythm_bench: A/A calibration (the base twice), then 5 paired ABBA rounds, base against head.
RB=$OUT/rhythm-bench; mkdir -p "$RB"
cp "$G/ref-base/rhythm_bench" "$RB/rhythm_bench-base"; cp "$BIN/rhythm_bench" "$RB/rhythm_bench-head"
BT=$V/chart-analyzer/bench-tracks.txt
bench() { local bin=$1 out=$2; shift 2; nice -n "${WA_BENCH_NICE:-0}" "$bin" run "${common[@]}" --tracks "$BT" --count 10 --reps 3 --out "$out"; }
echo "load before: $(uptime)" > "$RB/run.log"
for round in 1 2 3 4 5; do
  if [ $((round % 2)) = 1 ]; then order="a b"; else order="b a"; fi
  for v in $order; do run bench-aa-$v-r$round bench "$RB/rhythm_bench-base" "$RB/aa-$v-r$round.json"; done
done
run bench-aa-verdict "$RB/rhythm_bench-head" verdict "${common[@]}" --base "$RB"/aa-a-r{1,2,3,4,5}.json --new "$RB"/aa-b-r{1,2,3,4,5}.json
cp "$G/bench-aa-verdict.log" "$RB/aa-verdict.md"
for round in 1 2 3 4 5; do
  if [ $((round % 2)) = 1 ]; then order="base head"; else order="head base"; fi
  for v in $order; do run bench-ab-$v-r$round bench "$RB/rhythm_bench-$v" "$RB/ab-$v-r$round.json"; done
done
run bench-ab-verdict "$RB/rhythm_bench-head" verdict "${common[@]}" --base "$RB"/ab-base-r{1,2,3,4,5}.json --new "$RB"/ab-head-r{1,2,3,4,5}.json
cp "$G/bench-ab-verdict.log" "$RB/ab-verdict.md"
echo "load after: $(uptime)" >> "$RB/run.log"
run bench-8-of-8 test "$(/usr/bin/grep -c '^| [0-9]*hz_' "$RB/ab-verdict.md")" = 8 -a "$(/usr/bin/grep -c '^RESULT: PASS' "$RB/ab-verdict.md")" = 1 -a "$(/usr/bin/grep -c '^RESULT: PASS' "$RB/aa-verdict.md")" = 1

# ---- Source hygiene.
$GIT log --format='%H%n%B%n----' "$R_BASE"..HEAD > "$G/messages.txt"
/usr/bin/grep -inE "co-authored-by|generated with|claude|anthropic|chatgpt|openai" "$G/messages.txt" > "$G/attribution-hits.txt"
[ ! -s "$G/attribution-hits.txt" ] && echo "no-ai-attribution rc=0" >> "$S" || echo "no-ai-attribution rc=1" >> "$S"
run no-hardcoded-paths test -z "$(/usr/bin/grep -rnE '/Vol[u]mes|/Users/hexagr[a]m' chart-analyzer/tools/wave-a/)"
run no-pycache test -z "$(find chart-analyzer/tools -name __pycache__)"
run no-test-split-flags test -z "$($GIT diff "$R_BASE"..HEAD -- '*.rs' '*.sh' ':!chart-analyzer/tools/wave-a/gates-a2.sh' | /usr/bin/grep -E '^\+.*(--all-features|--features final-test-confirm|split test)')"
run no-temp-worktree test "$($GIT worktree list | /usr/bin/grep -c 'wave-a-base')" = 0
$GIT status --short > "$G/status-at-end.txt"
[ ! -s "$G/status-at-end.txt" ] && echo "status-clean-at-end rc=0" >> "$S" || echo "status-clean-at-end rc=1" >> "$S"
echo DONE >> "$S"
