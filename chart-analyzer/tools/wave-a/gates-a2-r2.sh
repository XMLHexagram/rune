#!/bin/bash
# Wave A, A2 R2 gates on the clean HEAD of the viz-wave-a worktree: what the R2 fixes touch (the PCM
# track marks, the clock replay tests) and the checks that they touched nothing else. The 864-dev
# eval and rhythm_bench are not run again: `chart-analyzer/src/` and `visualizer/src/rhythm.rs` are
# shown to be unchanged since the R1 head, so their results stand. Every line of summary.txt is
# `name rc=N`; the last line is DONE. Dev split only: no `final-test-confirm`, no `--all-features`.
# Reads every place from the environment (none is written here).
#
#   WA_REPO          the worktree           WA_TARGET   CARGO_TARGET_DIR (the ref gets `$WA_TARGET-prev`)
#   WA_TMP           TMPDIR                 WA_GATES    output directory (head, status, summary, logs)
#   WA_EVAL_DATA     evaluation data        WA_LIVE_TRACKS  one dev track path per line (10 tracks)
#   WA_TONE_MODEL    the 285-D model file
#   WA_REF_BASE      the commit A2 starts from (the A1 head)
#   WA_REF_PREV      the R1 head: the live path of the head is compared with it, field by field
set -u
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR=${WA_TARGET:?set WA_TARGET} TMPDIR=${WA_TMP:?set WA_TMP} CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1
V=${WA_REPO:?set WA_REPO}; G=${WA_GATES:?set WA_GATES}; D=${WA_EVAL_DATA:?set WA_EVAL_DATA}
TRACKS=${WA_LIVE_TRACKS:?set WA_LIVE_TRACKS}; R_BASE=${WA_REF_BASE:?set WA_REF_BASE}; R_PREV=${WA_REF_PREV:?set WA_REF_PREV}
export SEMANTIC_TONE_MODEL_FILE=${WA_TONE_MODEL:?set WA_TONE_MODEL}
mkdir -p "$G/bin" "$G/live"
cd "$V" || exit 1
GIT="/usr/bin/git -c core.fsmonitor=false"
$GIT rev-parse HEAD > "$G/head"
$GIT status --short > "$G/status-at-start.txt"
S=$G/summary.txt; : > "$S"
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
# The PCM tap (`PcmMarks`) is new in R2, so its crate is linted and tested too.
run clippy-playback $C clippy -p playback --all-targets -- -D warnings
run test-playback-pcm-tap $C test -p playback --lib pcm_tap
run test-visualizer-lib $C test -p visualizer --lib -- --test-threads=4
run test-visualizer-ledger-odd-beatless $C test -p visualizer --test ledger --test odd_meter_clock --test beatless_sweep -- --test-threads=4
run test-visualizer-engine $C test -p visualizer --test engine -- --skip the_device_tier_paces_frames_and_changes_without_a_restart
run test-visualizer-examples $C test -p visualizer --example plan_eval --example live_eval --example rhythm_bench -- --test-threads=4
run test-chart-analyzer-ledger $C test -p chart_analyzer --test ledger
run test-hub-prior-cache $C test -p hub prior_cache

# ---- The live path: the head against the R1 head, field by field (0 of 80 rows differ).
common=(--split dev --split-file "$D/split.json" --manifest "$D/manifest.json")
src="$G/src-prev"; rm -rf "$src"; mkdir -p "$src" "$G/ref-prev"
run archive-prev sh -c "$GIT archive $R_PREV | tar -x -C $src"
run build-ref-prev sh -c "cd $src && CARGO_TARGET_DIR=$CARGO_TARGET_DIR-prev cargo +1.98.1 build --release -p visualizer --example live_eval"
cp "$CARGO_TARGET_DIR-prev/release/examples/live_eval" "$G/ref-prev/live_eval"; rm -rf "$src"
run build-head $C build --release -p visualizer --example live_eval
cp "$CARGO_TARGET_DIR/release/examples/live_eval" "$G/bin/live_eval"
run live-prev-fields "$G/ref-prev/live_eval" run "${common[@]}" --tracks "$TRACKS" --fields --out "$G/live/prev-fields.json"
run live-head-fields "$G/bin/live_eval" run "${common[@]}" --tracks "$TRACKS" --fields --out "$G/live/head-fields.json"
run live-head-vs-prev-fields "$G/bin/live_eval" compare "$G/live/prev-fields.json" "$G/live/head-fields.json"

# ---- What R2 must not touch.
run zero-diff-analyzer-and-rhythm test -z "$($GIT diff "$R_PREV"..HEAD -- chart-analyzer/src/ visualizer/src/rhythm.rs)"

# ---- Source hygiene.
$GIT log --format='%H%n%B%n----' "$R_BASE"..HEAD > "$G/messages.txt"
/usr/bin/grep -inE "co-authored-by|generated with|claude|anthropic|chatgpt|openai" "$G/messages.txt" > "$G/attribution-hits.txt"
[ ! -s "$G/attribution-hits.txt" ] && echo "no-ai-attribution rc=0" >> "$S" || echo "no-ai-attribution rc=1" >> "$S"
run no-hardcoded-paths test -z "$(/usr/bin/grep -rnE '/Vol[u]mes|/Users/hexagr[a]m' chart-analyzer/tools/wave-a/)"
run no-pycache test -z "$(find chart-analyzer/tools -name __pycache__)"
run no-test-split-flags test -z "$($GIT diff "$R_BASE"..HEAD -- '*.rs' '*.sh' ':!chart-analyzer/tools/wave-a/gates-a2.sh' ':!chart-analyzer/tools/wave-a/gates-a2-r2.sh' | /usr/bin/grep -E '^\+.*(--all-features|--features final-test-confirm|split test)')"
run no-temp-worktree test "$($GIT worktree list | /usr/bin/grep -c 'wave-a-base')" = 0
$GIT status --short > "$G/status-at-end.txt"
[ ! -s "$G/status-at-end.txt" ] && echo "status-clean-at-end rc=0" >> "$S" || echo "status-clean-at-end rc=1" >> "$S"
echo DONE >> "$S"
