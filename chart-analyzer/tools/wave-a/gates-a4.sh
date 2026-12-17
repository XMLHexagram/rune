#!/bin/bash
# Wave A, A4 final gates on the clean HEAD of the viz-wave-a worktree (after the report commit).
# Every line of summary.txt is `name rc=N`; the last line is DONE. Targeted tests only: the whole
# suites run in CI. Nothing here reads the test split: it only checks the files of the two 888-test
# runs and that the default builds refuse `--split test`.
# Reads every place from the environment (none is written here).
#
#   WA_REPO         the worktree          WA_TARGET   CARGO_TARGET_DIR        WA_TMP   TMPDIR
#   WA_GATES        output directory (head, status, summary, logs)
#   WA_FROZEN       the commit of the final 888-test run (FROZEN_HEAD_2)
#   WA_FROZEN_FIRST the commit of the first, failed run (FROZEN_HEAD)
#   WA_TEST_V1      the files of the first run     WA_TEST_V2   the files of the final run
#   WA_EVAL_DATA    evaluation data root (split.json, manifest.json)
#   WA_REF_BASE     the commit Wave A starts from (2a074e572), for the hygiene checks
set -u
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR=${WA_TARGET:?set WA_TARGET} TMPDIR=${WA_TMP:?set WA_TMP} CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1
V=${WA_REPO:?set WA_REPO}; G=${WA_GATES:?set WA_GATES}; FZ=${WA_FROZEN:?set WA_FROZEN}; FZ1=${WA_FROZEN_FIRST:?set WA_FROZEN_FIRST}
T1=${WA_TEST_V1:?set WA_TEST_V1}; T2=${WA_TEST_V2:?set WA_TEST_V2}; D=${WA_EVAL_DATA:?set WA_EVAL_DATA}; R_BASE=${WA_REF_BASE:?set WA_REF_BASE}
mkdir -p "$G"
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
run clippy-chart_analyzer $C clippy -p chart_analyzer --all-targets -- -D warnings
run clippy-chart-analyzer-no-simd $C clippy -p chart_analyzer --no-default-features --all-targets -- -D warnings
run clippy-chart-analyzer-count $C clippy -p chart_analyzer --all-targets --features count-construction -- -D warnings
run clippy-chart-analyzer-simd $C clippy -p chart_analyzer --all-targets --features simd -- -D warnings
run clippy-chart-analyzer-sweep $C clippy -p chart_analyzer --all-targets --features sweep-literals -- -D warnings
run clippy-visualizer $C clippy -p visualizer --all-targets -- -D warnings
run clippy-database $C clippy -p database --tests --examples -- -D warnings
run clippy-playback $C clippy -p playback --all-targets -- -D warnings
run clippy-playback-test-output $C clippy -p playback --all-targets --features test-output -- -D warnings

# Targeted tests (the audio-heavy ones in release).
run test-chart-analyzer-lib $C test -p chart_analyzer --release --lib
run test-chart-analyzer-pins $C test -p chart_analyzer --test ledger --test eval_params --test synthetic
run test-chart-analyzer-odd-meter $C test -p chart_analyzer --release --test odd_meter
run test-visualizer-ledger $C test -p visualizer --test ledger -- --test-threads=4
run test-visualizer-clock $C test -p visualizer --release --lib the_song_clock -- --test-threads=4
run test-visualizer-odd-meter-clock $C test -p visualizer --release --test odd_meter_clock -- --test-threads=4
run test-visualizer-rhythm-bench $C test -p visualizer --release --example rhythm_bench -- --test-threads=4
run test-playback-pcm-tap $C test -p playback --lib pcm_tap
run test-database-tier2-quantisation $C test -p database --release --test semantic_prior tier2_decimal_quantisation_keeps_thresholded_predictions

# The default builds refuse `--split test` (no `final-test-confirm`).
run build-default $C build --release -p chart_analyzer --example eval --example heap_peak
run build-default-viz $C build --release -p visualizer --example plan_eval
run build-default-db $C build --release -p database --example rss_scan --example dump_semantic_tone
X=$CARGO_TARGET_DIR/release/examples
refuses() { # name binary args...
  local name=$1 bin=$2 rc; shift 2
  "$bin" "$@" --split test --split-file "$D/split.json" --manifest "$D/manifest.json" > "$G/$name.log" 2>&1; rc=$?
  if [ $rc -ne 0 ] && /usr/bin/grep -q "refused" "$G/$name.log"; then echo "$name rc=0" >> "$S"; else echo "$name rc=1" >> "$S"; fi
}
refuses default-refuses-eval "$X/eval" --out "$G/refused-out"
refuses default-refuses-plan_eval "$X/plan_eval" --tracks "$G/none.jsonl" --charts "$G/none" --out "$G/refused-plan"
refuses default-refuses-heap_peak "$X/heap_peak" "$G/none.wav"
refuses default-refuses-rss_scan "$X/rss_scan" --audio "$G/none.wav" --model "$G/none.bin"
refuses default-refuses-dump_semantic_tone "$X/dump_semantic_tone" --mode features --out "$G/refused-features.jsonl"

# Nothing changed in a `src/` after the final freeze, and the freeze is below this head.
$GIT merge-base --is-ancestor "$FZ" HEAD > "$G/frozen-is-ancestor.log" 2>&1; echo "frozen-is-ancestor rc=$?" >> "$S"
$GIT diff "$FZ"..HEAD --stat -- '*/src/' > "$G/src-after-freeze.log" 2>&1
[ -z "$($GIT diff "$FZ"..HEAD -- '*/src/')" ] && echo "src-unchanged-since-freeze rc=0" >> "$S" || echo "src-unchanged-since-freeze rc=1" >> "$S"
$GIT diff "$FZ1"..$FZ --stat > "$G/revert-since-first-freeze.log" 2>&1

# The final 888-test run: every step ended with rc=0, except the raw Line 3 compare, which fails on the
# one Rumba track and is adjudicated; the checks that follow are read from the files of the run.
st=$T2/status
[ "$(/bin/cat "$T2/head")" = "$FZ" ] && echo "v2-head-is-frozen rc=0" >> "$S" || echo "v2-head-is-frozen rc=1" >> "$S"
bad=$(/usr/bin/grep -v '^DONE$' "$st" | /usr/bin/grep -v '^cmp-eval-L3 rc=1$' | /usr/bin/grep -vc ' rc=0')
[ "$bad" = 0 ] && /usr/bin/grep -qx DONE "$st" && echo "v2-steps-all-rc0 rc=0" >> "$S" || echo "v2-steps-all-rc0 rc=1" >> "$S"
/usr/bin/grep -qx 'cmp-eval-L3 rc=1' "$st" && /usr/bin/grep -q 'Adjudicated verdict: \*\*PASS (one disclosed exception)\*\*' "$T2/adjudicate_l3.out" && /usr/bin/grep -c '^FAIL' "$T2/eval-compare-L3.md" | /usr/bin/grep -qx 1 && echo "v2-line3-adjudicated rc=0" >> "$S" || echo "v2-line3-adjudicated rc=1" >> "$S"
[ "$(/usr/bin/grep -c '^- rumba_.*: yes' "$T2/adjudicate_l3.out")" = 4 ] && echo "v2-rumba-four-checks rc=0" >> "$S" || echo "v2-rumba-four-checks rc=1" >> "$S"
/usr/bin/grep -qx 'RESULT: PASS' "$T2/eval-compare-L1.log" && /usr/bin/grep -qx 'RESULT: PASS' "$T2/eval-compare-L2.log" && echo "v2-eval-L1-L2 rc=0" >> "$S" || echo "v2-eval-L1-L2 rc=1" >> "$S"
/usr/bin/grep -q '888 tracks equal to the byte' "$T2/strict-eval-vsP5-none.log" && /usr/bin/grep -q '888 tracks equal to the byte' "$T2/strict-eval-vsP5-some.log" && echo "v2-eval-strict-equal-to-base rc=0" >> "$S" || echo "v2-eval-strict-equal-to-base rc=1" >> "$S"
/usr/bin/grep -q 'STRICT PASS: 888 tracks' "$T2/plan/strict-vsP5-none.out" && /usr/bin/grep -q 'STRICT PASS: 888 tracks' "$T2/plan/strict-vsP5-some.out" && echo "v2-plan-strict-equal-to-base rc=0" >> "$S" || echo "v2-plan-strict-equal-to-base rc=1" >> "$S"
ok=1; for f in compare-L1 compare-L2 compare-L3 compare-vsP5-none compare-vsP5-some; do /usr/bin/grep -q 'tracks paired: 888; missing or failed in the new run: 0; tracks that fail the tempo gate: 0\.' "$T2/plan/$f.md" || ok=0; done
[ $ok = 1 ] && echo "v2-plan-tempo-gates rc=0" >> "$S" || echo "v2-plan-tempo-gates rc=1" >> "$S"
/usr/bin/grep -q 'FEATURES EQUAL: 888/888 tracks' "$T2/features-diff.log" && echo "v2-features-888-equal rc=0" >> "$S" || echo "v2-features-888-equal rc=1" >> "$S"
[ -z "$(/usr/bin/grep -E '\| FAIL' "$T2/verify_test.md")" ] && /usr/bin/grep -q '| PASS |' "$T2/verify_test.md" && echo "v2-verify-test-no-fail rc=0" >> "$S" || echo "v2-verify-test-no-fail rc=1" >> "$S"
/usr/bin/grep -q 'chart_note_f' "$T2/verify_test.md" && /usr/bin/grep -q 'live_note_f' "$T2/verify_test.md" && echo "v2-note-eval-present rc=0" >> "$S" || echo "v2-note-eval-present rc=1" >> "$S"
# The first run is kept and says what happened: it must still show the failure.
/usr/bin/grep -q 'RESULT: FAIL' "$T1/eval-compare-L1.log" && echo "v1-evidence-kept rc=0" >> "$S" || echo "v1-evidence-kept rc=1" >> "$S"

# ---- Source hygiene.
$GIT log --format='%H%n%B%n----' "$R_BASE"..HEAD > "$G/messages.txt"
/usr/bin/grep -inE "co-authored-by|generated with|claude|anthropic|chatgpt|openai" "$G/messages.txt" > "$G/attribution-hits.txt"
[ ! -s "$G/attribution-hits.txt" ] && echo "no-ai-attribution rc=0" >> "$S" || echo "no-ai-attribution rc=1" >> "$S"
run no-hardcoded-paths test -z "$(/usr/bin/grep -rnE '/Vol[u]mes|/Users/hexagr[a]m' chart-analyzer/tools/wave-a/gates-a4.sh chart-analyzer/WAVE-A-REPORT.md)"
run no-pycache test -z "$(find chart-analyzer/tools -name __pycache__)"
# `final-test-confirm` is a feature that is off by default, in no default list, and the repository has no `--all-features`.
run no-final-test-in-default test -z "$(/usr/bin/grep -rnE '^default *=.*final-test-confirm' chart-analyzer/Cargo.toml visualizer/Cargo.toml database/Cargo.toml)"
run no-all-features test -z "$($GIT diff "$R_BASE"..HEAD -- '*.rs' '*.sh' '*.toml' ':!chart-analyzer/tools/wave-a/gates-*.sh' | /usr/bin/grep -E '^\+.*(--all-features|--features final-test-confirm)')"
run no-temp-worktree test "$($GIT worktree list | /usr/bin/grep -c 'wave-a4-base')" = 0
$GIT status --short > "$G/status-at-end.txt"
[ ! -s "$G/status-at-end.txt" ] && echo "status-clean-at-end rc=0" >> "$S" || echo "status-clean-at-end rc=1" >> "$S"
echo DONE >> "$S"
