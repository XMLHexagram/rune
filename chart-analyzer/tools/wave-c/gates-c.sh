#!/bin/bash
# Wave C gates on the clean HEAD of the viz-wave-c worktree. Every line of summary.txt is
# `name rc=N`; the last line is DONE. Targeted tests only; no `final-test-confirm`, no
# `--all-features`; the frozen test split is never read.
#
#   WC_STAGE   c0 (default): C0 changes nothing under `*/src/` (the analysis is untouched), so
#              the diff of every source directory against WC_BASE must be empty.
#   WC_BASE    the Wave B freeze commit W_B (default 6c22f7570)
#   WC_REPO    the worktree     WC_TARGET   CARGO_TARGET_DIR     WC_TMP   TMPDIR
#   WC_GATES   output directory (head, status, summary, logs)
#   WC_AUX_ROOT, WC_MANIFEST, WC_FROZEN_SPLIT   the aux corpus, and the frozen manifest and split (read for
#              their counts only): pins are checked and the annotation exclusion asserted
set -u
STAGE=${WC_STAGE:-c0}
case $STAGE in c0) ;; *) echo "WC_STAGE is c0, not $STAGE" >&2; exit 2 ;; esac
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR=${WC_TARGET:?set WC_TARGET} TMPDIR=${WC_TMP:?set WC_TMP} PYTHONDONTWRITEBYTECODE=1 CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1
V=${WC_REPO:?set WC_REPO}; G=${WC_GATES:?set WC_GATES}
R_BASE=${WC_BASE:-6c22f7570}
mkdir -p "$G"
cd "$V" || exit 1
GIT="/usr/bin/git -c core.fsmonitor=false"
$GIT rev-parse HEAD > "$G/head"
$GIT status --short > "$G/status-at-start.txt"
S=$G/summary.txt; : > "$S"
# Runs one gate, records `name rc=N` and returns that rc.
run() { local name=$1 rc; shift; "$@" > "$G/$name.log" 2>&1; rc=$?; echo "$name rc=$rc" >> "$S"; return $rc; }
C="cargo +1.98.1"
T=chart-analyzer/tools/wave-c
echo "stage=$STAGE base=$R_BASE" > "$G/stage.txt"
run status-clean-at-start test ! -s "$G/status-at-start.txt"
run base-is-an-ancestor $GIT merge-base --is-ancestor "$R_BASE" HEAD
run fmt $C fmt --all -- --check
run clippy-chart_analyzer $C clippy -p chart_analyzer --all-targets -- -D warnings
run clippy-visualizer $C clippy -p visualizer --all-targets -- -D warnings

# ---- The analysis is untouched: no source file, no frozen front end, no weights.
# The pathspec sees a `src/` file at any depth (`'*/src/'` matched none), and a known change proves it.
SRC=':(glob)**/src/**'
run src-pathspec-sees-a-known-change test -n "$($GIT diff "${WC_SRC_PROBE:-1edd92fd865d77af83f265512d82abc0fc04c85d}".."$R_BASE" --stat -- "$SRC")"
run src-unchanged test -z "$($GIT diff "$R_BASE"..HEAD --stat -- "$SRC")"
run compat-v1-unchanged test -z "$($GIT diff "$R_BASE"..HEAD -- chart-analyzer/src/compat_v1.rs chart-analyzer/src/compat_v1/)"
run weights-unchanged test -z "$($GIT diff "$R_BASE"..HEAD -- semantic-tone/weights)"
run params-unchanged test -z "$($GIT diff "$R_BASE"..HEAD -- chart-analyzer/src/params.rs)"

# ---- The ledgers (the ratchet and the Wave C rules) and the guards.
run test-chart-analyzer-ledger $C test -p chart_analyzer --test ledger
run test-visualizer-ledger $C test -p visualizer --test ledger -- --test-threads=4
run test-guard-eval-example $C test -p chart_analyzer --example eval
run test-guard-aux-eval-example $C test -p chart_analyzer --example aux_eval
run test-visualizer-clock-record $C test -p visualizer --example clock_record

# ---- The tools: each has a selftest, run isolated (-I).
for t in wc_common extract_guitarset extract_groove extract_slakh build_aux_annot build_aux_manifest pin_aux_hashes; do
  run selftest-$t python3 -I -B "$T/$t.py" --selftest
done

# ---- The default build refuses the holdout and the frozen splits: no `final-test-confirm`.
$C build -q -p chart_analyzer --example aux_eval > "$G/build-aux-eval.log" 2>&1
AE=$CARGO_TARGET_DIR/debug/examples/aux_eval
for split in aux-holdout test dev all; do
  "$AE" run --split "$split" --aux-root /nonexistent --aux-split /nonexistent --aux-manifest /nonexistent --manifest /nonexistent --out "$G/refused-$split" > "$G/refuse-$split.log" 2>&1
  rc=$?
  if [ $rc -ne 0 ] && /usr/bin/grep -q "refused" "$G/refuse-$split.log"; then echo "refuses-split-$split rc=0" >> "$S"; else echo "refuses-split-$split rc=1" >> "$S"; fi
done
# The aux corpus: the pins are the files', the annotation file keeps the 888-test out and agrees
# with the manifest's split, and no row or annotation is of another tier than L1. A missing
# WC_AUX_ROOT is an error, not a skipped gate.
: "${WC_AUX_ROOT:?set WC_AUX_ROOT (the aux corpus)}" "${WC_MANIFEST:?set WC_MANIFEST}" "${WC_FROZEN_SPLIT:?set WC_FROZEN_SPLIT}"
run pins-are-current python3 -I -B "$T/pin_aux_hashes.py" --root "$WC_AUX_ROOT" --check
run annot-excludes-the-frozen-test "$AE" check-annot --aux-annot "$WC_AUX_ROOT/aux-annot.json" --split-file "$WC_FROZEN_SPLIT" --manifest "$WC_MANIFEST" --split aux-dev
run annot-agrees-with-the-aux-split python3 -I -B "$T/build_aux_annot.py" --check-consistency --annot "$WC_AUX_ROOT/aux-annot.json" --aux-manifest "$WC_AUX_ROOT/aux-manifest.json" --aux-split "$WC_AUX_ROOT/aux-split.json"
run aux-split-opens-as-aux-dev "$AE" run --aux-root "$WC_AUX_ROOT" --aux-split "$WC_AUX_ROOT/aux-split.json" --aux-manifest "$WC_AUX_ROOT/aux-manifest.json" --manifest "$WC_MANIFEST" --out "$G/open-check" --split aux-dev --limit 0

# ---- Source hygiene.
$GIT log --format='%H%n%B%n----' "$R_BASE"..HEAD > "$G/messages.txt"
/usr/bin/grep -inE "co-authored-by|generated with|claude|anthropic|chatgpt|openai" "$G/messages.txt" > "$G/attribution-hits.txt"
[ ! -s "$G/attribution-hits.txt" ] && echo "no-ai-attribution rc=0" >> "$S" || echo "no-ai-attribution rc=1" >> "$S"
$GIT diff "$R_BASE"..HEAD > "$G/diff.txt"
$GIT diff "$R_BASE"..HEAD -- '*.rs' '*.sh' '*.py' ':!chart-analyzer/tools/wave-c/gates-c.sh' > "$G/diff-code.txt"
run no-hardcoded-paths test -z "$(/usr/bin/grep -E '^\+' "$G/diff.txt" | /usr/bin/grep -E '/Vol[u]mes|/Users/hexagr[a]m')"
run no-pycache test -z "$(find chart-analyzer/tools -name __pycache__)"
run no-test-split-flags test -z "$(/usr/bin/grep -E '^\+' "$G/diff-code.txt" | /usr/bin/grep -E '(--all-features|--features final-test-confirm)')"
$GIT status --short > "$G/status-at-end.txt"
[ ! -s "$G/status-at-end.txt" ] && echo "status-clean-at-end rc=0" >> "$S" || echo "status-clean-at-end rc=1" >> "$S"
echo DONE >> "$S"
