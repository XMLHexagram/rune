#!/bin/bash
# Wave B gates on the clean HEAD of the viz-wave-b worktree. Every line of summary.txt is
# `name rc=N`; the last line is DONE. Targeted tests only (the whole suites run in CI); the
# audio-heavy ones run in release. Dev split only: no `final-test-confirm`, no `--all-features`;
# every tool goes through `guard.rs` and is given `--split dev`. Reads every place from the
# environment (none is written here).
#
#   WB_MODE          b0 (default): every commit is bytes-identical on dev, so `eval compare --strict`
#                    and `plan_eval compare --strict` against the base run must find 0 differences
#                    and `params.rs` may not change at all.
#                    b2: a pre-registered behaviour change is on the branch: the gate compare of its
#                    report is run instead (its verdict is the rc); `params.rs` may change, its
#                    `v1_frozen` function may not; the live path is held to 0 rows changed.
#   WB_BASE          the Wave A freeze commit W_A (default 1edd92fd865d77af83f265512d82abc0fc04c85d)
#   WB_REPO          the worktree          WB_TARGET   CARGO_TARGET_DIR     WB_TMP   TMPDIR
#   WB_GATES         output directory (head, status, summary, logs)
#   WB_BASE_RUN      the dev results of W_A: none/ and some/ with eval/ (tracks.jsonl charts bundles)
#                    and plan/, features.jsonl and live-fields.json. When `WB_BASE_RUN/DONE` is
#                    missing they are made here from WB_BASE_BIN and the file is written.
#   WB_BASE_BIN      directory of the release eval, plan_eval, live_eval and dump_semantic_tone built
#                    at W_A; its file COMMIT holds the commit they were built at (must be WB_BASE)
#   WB_A1_FEATURES   (optional) the 285-D rows of an earlier base (Wave A A1): `cmp` with the base run
#   WB_EVAL_DATA     evaluation data       WB_CORPUS   tools/chart corpus
#   WB_PRIORS_FINAL  the dev priors        WB_TONE_MODEL the 285-D model file
#   WB_LIVE_TRACKS   a file with one dev track path per line (the 10 tracks of `live_eval`)
#   WB_NOTE_FOLDS    (b2, optional) the SMD folds file of `note_eval`: also runs `note_eval chart`
#   WB_SKIP_RUNS     1: skip the dev runs and the tests that read audio (a dry run of the script)
set -u
MODE=${WB_MODE:-b0}
case $MODE in b0|b2) ;; *) echo "WB_MODE is b0 or b2, not $MODE" >&2; exit 2 ;; esac
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR=${WB_TARGET:?set WB_TARGET} TMPDIR=${WB_TMP:?set WB_TMP} CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1
V=${WB_REPO:?set WB_REPO}; G=${WB_GATES:?set WB_GATES}; BR=${WB_BASE_RUN:?set WB_BASE_RUN}
R_BASE=${WB_BASE:-1edd92fd865d77af83f265512d82abc0fc04c85d}
D=${WB_EVAL_DATA:?set WB_EVAL_DATA}; CORPUS=${WB_CORPUS:?set WB_CORPUS}
PRI=${WB_PRIORS_FINAL:?set WB_PRIORS_FINAL}; TRACKS=${WB_LIVE_TRACKS:?set WB_LIVE_TRACKS}
export SEMANTIC_TONE_MODEL_FILE=${WB_TONE_MODEL:?set WB_TONE_MODEL}
SKIP=${WB_SKIP_RUNS:-0}
mkdir -p "$G/bin" "$G/head-run" "$BR"
cd "$V" || exit 1
GIT="/usr/bin/git -c core.fsmonitor=false"
$GIT rev-parse HEAD > "$G/head"
$GIT status --short > "$G/status-at-start.txt"
S=$G/summary.txt; : > "$S"
# Runs one gate, records `name rc=N` and returns that rc.
run() { local name=$1 rc; shift; "$@" > "$G/$name.log" 2>&1; rc=$?; echo "$name rc=$rc" >> "$S"; return $rc; }
C="cargo +1.98.1"
echo "mode=$MODE base=$R_BASE" > "$G/mode.txt"
run status-clean-at-start test ! -s "$G/status-at-start.txt"
run base-is-an-ancestor $GIT merge-base --is-ancestor "$R_BASE" HEAD
run fmt $C fmt --all -- --check
run clippy-chart_analyzer $C clippy -p chart_analyzer --all-targets -- -D warnings
run clippy-visualizer $C clippy -p visualizer --all-targets -- -D warnings
run clippy-database $C clippy -p database --tests -- -D warnings
run clippy-chart-analyzer-no-simd $C clippy -p chart_analyzer --no-default-features --all-targets -- -D warnings
run clippy-chart-analyzer-count $C clippy -p chart_analyzer --all-targets --features count-construction -- -D warnings
run clippy-chart-analyzer-simd $C clippy -p chart_analyzer --all-targets --features simd -- -D warnings
run clippy-chart-analyzer-sweep $C clippy -p chart_analyzer --all-targets --features sweep-literals -- -D warnings

# ---- I-v1, I-weights: the frozen front end and the model are untouched.
run compat-v1-unchanged test -z "$($GIT diff "$R_BASE"..HEAD -- chart-analyzer/src/compat_v1.rs chart-analyzer/src/compat_v1/)"
run weights-unchanged test -z "$($GIT diff "$R_BASE"..HEAD -- semantic-tone/weights)"
if [ "$MODE" = b0 ]; then
  run params-unchanged test -z "$($GIT diff "$R_BASE"..HEAD -- chart-analyzer/src/params.rs)"
fi
v1_frozen_of() { # the text of `fn v1_frozen`, from the file of a commit (or of the work tree)
  awk '/pub fn v1_frozen\(\)/ {on=1} on {print} on && /^    }$/ {exit}'
}
$GIT show "$R_BASE:chart-analyzer/src/params.rs" | v1_frozen_of > "$G/v1-frozen.base"
v1_frozen_of < chart-analyzer/src/params.rs > "$G/v1-frozen.head"
run v1-frozen-literal-unchanged sh -c "test -s '$G/v1-frozen.base' && cmp '$G/v1-frozen.base' '$G/v1-frozen.head'"

# ---- Targeted tests.
run test-chart-analyzer-lib $C test -p chart_analyzer --lib
run test-chart-analyzer-ledger $C test -p chart_analyzer --test ledger --test eval_params
run test-chart-analyzer-eval-example $C test -p chart_analyzer --example eval
run test-visualizer-ledger $C test -p visualizer --test ledger -- --test-threads=4
if [ "$SKIP" != 1 ]; then
  run test-chart-analyzer-synthetic $C test -p chart_analyzer --release --test synthetic --test synthetic_genres
  run test-chart-analyzer-compat $C test -p chart_analyzer --release --test compat_v1_parity
  run test-chart-analyzer-construction $C test -p chart_analyzer --release --features count-construction --test construction
  run test-database-compat-285 $C test -p database --release --test compat_v1_285_parity
  run test-database-count-construction $C test -p database --release --features count-construction --test count_construction
  run test-database-tier2-quantisation $C test -p database --release --test semantic_prior tier2_decimal_quantisation_keeps_thresholded_predictions
fi

# ---- The dev runs.
run build-eval $C build --release -p chart_analyzer --example eval
run build-viz $C build --release -p visualizer --example plan_eval --example live_eval --example note_eval
run build-db $C build --release -p database --example dump_semantic_tone
for b in eval plan_eval live_eval note_eval dump_semantic_tone; do cp "$CARGO_TARGET_DIR/release/examples/$b" "$G/bin/$b"; done
BIN=$G/bin
common=(--split dev --split-file "$D/split.json" --manifest "$D/manifest.json")
if [ "$SKIP" != 1 ]; then
  # The base run: W_A, built by the caller. Made once, then reused (the file DONE holds W_A).
  if [ ! -f "$BR/DONE" ]; then
    BB=${WB_BASE_BIN:?set WB_BASE_BIN (the base run is missing)}
    run base-bin-is-w_a test "$(/bin/cat "$BB/COMMIT" 2>/dev/null)" = "$R_BASE"
    for mode in none some; do
      O=$BR/$mode; mkdir -p "$O"; extra=()
      [ $mode = some ] && extra=(--priors "$PRI")
      run base-eval-$mode nice -n 10 "$BB/eval" --out "$O/eval" "${common[@]}" --corpus "$CORPUS" --workers 6 --dump-charts "$O/eval/charts" --dump-bundles "$O/eval/bundles" ${extra[@]+"${extra[@]}"}
      run base-plan-$mode nice -n 10 "$BB/plan_eval" --tracks "$O/eval/tracks.jsonl" --charts "$O/eval/charts" "${common[@]}" --effects always --seeds 5 --workers 4 --out "$O/plan"
    done
    run base-features nice -n 10 "$BB/dump_semantic_tone" --mode features "${common[@]}" --out "$BR/features.jsonl" --threads 4
    run base-live-fields "$BB/live_eval" run "${common[@]}" --tracks "$TRACKS" --fields --out "$BR/live-fields.json"
    # DONE only when every base step passed: a failed base run is made again.
    if /usr/bin/grep "^base-" "$S" | /usr/bin/grep -qv " rc=0$"; then echo "base run failed: no DONE" >&2; else echo "$R_BASE" > "$BR/DONE"; fi
  fi
  H=$G/head-run
  for mode in none some; do
    O=$H/$mode; mkdir -p "$O"; extra=()
    [ $mode = some ] && extra=(--priors "$PRI")
    run head-eval-$mode nice -n 10 "$BIN/eval" --out "$O/eval" "${common[@]}" --corpus "$CORPUS" --workers 6 --dump-charts "$O/eval/charts" --dump-bundles "$O/eval/bundles" ${extra[@]+"${extra[@]}"}
    run head-plan-$mode nice -n 10 "$BIN/plan_eval" --tracks "$O/eval/tracks.jsonl" --charts "$O/eval/charts" "${common[@]}" --effects always --seeds 5 --workers 4 --out "$O/plan"
    if [ "$MODE" = b0 ]; then
      run strict-eval-$mode "$BIN/eval" compare "$BR/$mode/eval/tracks.jsonl" "$O/eval/tracks.jsonl" --strict "${common[@]}" --base-charts "$BR/$mode/eval/charts" --new-charts "$O/eval/charts" --base-bundles "$BR/$mode/eval/bundles" --new-bundles "$O/eval/bundles" --out "$H/strict-eval-$mode.md"
      run strict-plan-$mode "$BIN/plan_eval" compare "$BR/$mode/plan" "$O/plan" --base-charts "$BR/$mode/eval/charts" --new-charts "$O/eval/charts" --split dev --strict --md "$H/strict-plan-$mode.md"
    else
      run gate-eval-$mode "$BIN/eval" compare "$BR/$mode/eval/tracks.jsonl" "$O/eval/tracks.jsonl" --base-charts "$BR/$mode/eval/charts" --new-charts "$O/eval/charts" --subset dev --out "$H/gate-eval-$mode.md"
      run gate-plan-$mode "$BIN/plan_eval" compare "$BR/$mode/plan" "$O/plan" --base-charts "$BR/$mode/eval/charts" --new-charts "$O/eval/charts" --split dev --md "$H/gate-plan-$mode.md"
    fi
  done
  # I-compat-bit: the 285-D of every dev track is the base's, byte for byte, in every mode.
  run head-features nice -n 10 "$BIN/dump_semantic_tone" --mode features "${common[@]}" --out "$H/features.jsonl" --threads 4
  run features-diff "$BIN/dump_semantic_tone" --mode features-diff --a "$BR/features.jsonl" --b "$H/features.jsonl"
  cmp "$BR/features.jsonl" "$H/features.jsonl" > "$H/features.cmp" 2>&1; echo "features-bytes-equal rc=$?" >> "$S"
  if [ -n "${WB_A1_FEATURES:-}" ]; then
    cmp "$WB_A1_FEATURES" "$H/features.jsonl" > "$H/features-a1.cmp" 2>&1; echo "features-bytes-equal-a1 rc=$?" >> "$S"
  fi
  # I-live: the live path does not read `Params`: every field of every row is the base's.
  L=$G/live; mkdir -p "$L"
  run live-head-fields "$BIN/live_eval" run "${common[@]}" --tracks "$TRACKS" --fields --out "$L/head-fields.json"
  run live-head-vs-base-fields "$BIN/live_eval" compare "$BR/live-fields.json" "$L/head-fields.json"
  if [ "$MODE" = b2 ] && [ -n "${WB_NOTE_FOLDS:-}" ]; then
    mkdir -p "$G/note"
    run note-chart-none "$BIN/note_eval" chart "${common[@]}" --folds "$WB_NOTE_FOLDS" --charts "$H/none/eval/charts" --out "$G/note/chart-none.json"
    run note-chart-some "$BIN/note_eval" chart "${common[@]}" --folds "$WB_NOTE_FOLDS" --charts "$H/some/eval/charts" --out "$G/note/chart-some.json"
  fi
fi

# ---- Source hygiene.
$GIT log --format='%H%n%B%n----' "$R_BASE"..HEAD > "$G/messages.txt"
/usr/bin/grep -inE "co-authored-by|generated with|claude|anthropic|chatgpt|openai" "$G/messages.txt" > "$G/attribution-hits.txt"
[ ! -s "$G/attribution-hits.txt" ] && echo "no-ai-attribution rc=0" >> "$S" || echo "no-ai-attribution rc=1" >> "$S"
$GIT diff "$R_BASE"..HEAD > "$G/diff.txt"
$GIT diff "$R_BASE"..HEAD -- '*.rs' '*.sh' ':!chart-analyzer/tools/wave-b/gates-b.sh' > "$G/diff-code.txt"
run no-hardcoded-paths test -z "$(/usr/bin/grep -E '^\+' "$G/diff.txt" | /usr/bin/grep -E '/Vol[u]mes|/Users/hexagr[a]m')"
run no-pycache test -z "$(find chart-analyzer/tools -name __pycache__)"
run no-test-split-flags test -z "$(/usr/bin/grep -E '^\+' "$G/diff-code.txt" | /usr/bin/grep -E '(--all-features|--features final-test-confirm|split test)')"
$GIT status --short > "$G/status-at-end.txt"
[ ! -s "$G/status-at-end.txt" ] && echo "status-clean-at-end rc=0" >> "$S" || echo "status-clean-at-end rc=1" >> "$S"
echo DONE >> "$S"
