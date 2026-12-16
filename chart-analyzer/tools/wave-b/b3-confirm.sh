#!/bin/bash
# Wave B, B3: the one 888-test confirmation of the frozen Wave B commit W_B (design section 6).
# It confirms, it does not select: nothing here changes a parameter or a source file, and a failed
# step stops the run (the failure goes to the lead, nothing is run again with a changed tree).
#
# Every step appends `name rc=N` to $WB_B3_DIR/status; the last line is DONE when all steps ran.
# A stop leaves `STOPPED name` as the last line and no DONE. The one rc that may be non-zero is
# `cmp-eval-L3`: the raw Line 3 compare names the one disclosed Rumba track and is adjudicated.
# Reads every place from the environment (none is written here):
#
#   WB_REPO        the worktree (its HEAD must differ from WB_FROZEN in no `src/`)
#   WB_FROZEN      W_B, the frozen commit
#   WB_WA          W_A, the Wave A commit the base run comes from (for the live_eval base only)
#   WB_TARGET      CARGO_TARGET_DIR of the W_B build      WB_WA_TARGET  CARGO_TARGET_DIR of the W_A live_eval build
#   WB_TMP         TMPDIR
#   WB_B3_DIR      output directory (bin/, none/, some/, plan/, note/, live/, status, verify_test.*)
#   WB_A4_DIR      the files of the Wave A A4 888-test run (none/, some/, plan/, note/, features-head.jsonl)
#   WB_P3B_DIR     the P3b (48bdf814a) test outputs (test/, test_priors.jsonl)
#   WB_EVAL_DATA   evaluation data root (split.json, manifest.json)    WB_CORPUS   tools/chart corpus
#   WB_TONE_MODEL  the 285-D model file (SEMANTIC_TONE_MODEL_FILE)
#   WB_LIVE_TRACKS chart-analyzer/tools/p5f/live_tracks.txt (paths relative to WB_EVAL_DATA)
#   WB_P5_FOLDS    (optional) the P5 `smd_test_folds.json`, to check that the new folds name the same tracks
set -u
export PATH="$HOME/.cargo/bin:$PATH" TMPDIR=${WB_TMP:?set WB_TMP} CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1
V=${WB_REPO:?set WB_REPO}; FZ=${WB_FROZEN:?set WB_FROZEN}; WA=${WB_WA:?set WB_WA}
T=${WB_TARGET:?set WB_TARGET}; TWA=${WB_WA_TARGET:?set WB_WA_TARGET}
W=${WB_B3_DIR:?set WB_B3_DIR}; A=${WB_A4_DIR:?set WB_A4_DIR}; P3B=${WB_P3B_DIR:?set WB_P3B_DIR}
E=${WB_EVAL_DATA:?set WB_EVAL_DATA}; CORPUS=${WB_CORPUS:?set WB_CORPUS}
LT=${WB_LIVE_TRACKS:?set WB_LIVE_TRACKS}
export SEMANTIC_TONE_MODEL_FILE=${WB_TONE_MODEL:?set WB_TONE_MODEL}
SF=$E/split.json; M=$E/manifest.json
HERE=$(cd "$(dirname "$0")" && pwd)
TOOLS=$HERE/../p5f
GIT="/usr/bin/git -c core.fsmonitor=false"
C="cargo +1.98.1"
mkdir -p "$W/bin" "$W/none" "$W/some" "$W/plan" "$W/note" "$W/live"
S=$W/status; : > "$S"
B=$W/bin
# r NAME CMD...: runs one step, records `name rc=N`; stops the run on a non-zero rc (cmp-eval-L3 excepted).
r() {
  local n=$1 rc; shift
  "$@"; rc=$?
  echo "$n rc=$rc" >> "$S"
  if [ $rc -ne 0 ] && [ "$n" != cmp-eval-L3 ]; then echo "STOPPED $n" >> "$S"; exit 1; fi
  return 0
}

# ---- 0. The tree is the frozen one: no `src/` differs from W_B, and the tree is clean.
cd "$V" || exit 1
$GIT rev-parse HEAD > "$W/head"
$GIT status --short > "$W/status-at-start.txt"
r tree-clean test ! -s "$W/status-at-start.txt"
r frozen-is-ancestor $GIT merge-base --is-ancestor "$FZ" HEAD
$GIT diff "$FZ"..HEAD --stat -- '*/src/' > "$W/src-since-frozen.txt"
r src-unchanged-since-frozen test ! -s "$W/src-since-frozen.txt"
r base-is-w_a-ancestor-of-frozen $GIT merge-base --is-ancestor "$WA" "$FZ"

# ---- 1. The five binaries of W_B, built with `final-test-confirm` (never `--all-features`).
export CARGO_TARGET_DIR=$T
r build-eval $C build --release -p chart_analyzer --features final-test-confirm --example eval > "$W/build-eval.log" 2>&1
r build-viz $C build --release -p visualizer --features final-test-confirm --example plan_eval --example note_eval --example live_eval > "$W/build-viz.log" 2>&1
r build-db $C build --release -p database --features final-test-confirm --example dump_semantic_tone > "$W/build-db.log" 2>&1
for b in eval plan_eval note_eval live_eval dump_semantic_tone; do cp "$T/release/examples/$b" "$B/$b"; done
shasum -a 256 "$B"/* | sed "s|$B/||" > "$W/bin-sha256.txt"

# ---- 1b. The Wave A live_eval (the A4 run has no live_eval): W_A source, same feature, a temporary worktree.
WAB=$W/bin-wa
if [ ! -x "$WAB/live_eval" ]; then
  mkdir -p "$WAB"
  WAS=$W/wa-src
  r wa-worktree-add $GIT worktree add --detach "$WAS" "$WA" > "$W/wa-worktree.log" 2>&1
  ( cd "$WAS" && CARGO_TARGET_DIR=$TWA $C build --release -p visualizer --features final-test-confirm --example live_eval ) > "$W/build-wa-live.log" 2>&1
  echo "build-wa-live rc=$?" >> "$S"
  cp "$TWA/release/examples/live_eval" "$WAB/live_eval" || { echo "STOPPED build-wa-live" >> "$S"; exit 1; }
  echo "$WA" > "$WAB/COMMIT"
  r wa-worktree-remove $GIT worktree remove --force "$WAS"
  shasum -a 256 "$WAB/live_eval" | sed "s|$WAB/||" >> "$W/bin-sha256.txt"
fi
cd "$V" || exit 1

# ---- 2. Check 2: eval on the 888 test tracks, prior None and Some, then the compares.
r eval-none "$B/eval" --out "$W/none/eval" --split test --split-file "$SF" --manifest "$M" --corpus "$CORPUS" --workers 6 --dump-charts "$W/none/eval/charts" --dump-bundles "$W/none/eval/bundles" > "$W/none.eval.log" 2>&1
r eval-some "$B/eval" --out "$W/some/eval" --split test --split-file "$SF" --manifest "$M" --corpus "$CORPUS" --workers 6 --dump-charts "$W/some/eval/charts" --dump-bundles "$W/some/eval/bundles" --priors "$P3B/test_priors.jsonl" > "$W/some.eval.log" 2>&1
# L1: Wave A None -> Wave B None; L2: Wave A Some -> Wave B Some; L3: Wave B None -> Wave B Some.
r cmp-eval-L1 "$B/eval" compare "$A/none/eval/tracks.jsonl" "$W/none/eval/tracks.jsonl" --base-charts "$A/none/eval/charts" --new-charts "$W/none/eval/charts" --subset test --out "$W/eval-compare-L1.md" > "$W/eval-compare-L1.log" 2>&1
r cmp-eval-L2 "$B/eval" compare "$A/some/eval/tracks.jsonl" "$W/some/eval/tracks.jsonl" --base-charts "$A/some/eval/charts" --new-charts "$W/some/eval/charts" --subset test --out "$W/eval-compare-L2.md" > "$W/eval-compare-L2.log" 2>&1
r cmp-eval-L3 "$B/eval" compare "$W/none/eval/tracks.jsonl" "$W/some/eval/tracks.jsonl" --base-charts "$W/none/eval/charts" --new-charts "$W/some/eval/charts" --subset test --out "$W/eval-compare-L3.md" > "$W/eval-compare-L3.log" 2>&1

# ---- 3. Check 4: plan_eval on the new charts, then the three compares (the current tempo gate).
for m in none some; do
  r plan-$m "$B/plan_eval" --tracks "$W/$m/eval/tracks.jsonl" --charts "$W/$m/eval/charts" --manifest "$M" --effects always --seeds 5 --split test --split-file "$SF" --workers 6 --out "$W/plan/wb-$m" > "$W/plan/wb-$m.log" 2>&1
done
r plan-cmp-L1 "$B/plan_eval" compare "$A/plan/wa-none" "$W/plan/wb-none" --split test --base-charts "$A/none/eval/charts" --new-charts "$W/none/eval/charts" --md "$W/plan/compare-L1.md" > "$W/plan/compare-L1.out" 2>&1
r plan-cmp-L2 "$B/plan_eval" compare "$A/plan/wa-some" "$W/plan/wb-some" --split test --base-charts "$A/some/eval/charts" --new-charts "$W/some/eval/charts" --md "$W/plan/compare-L2.md" > "$W/plan/compare-L2.out" 2>&1
r plan-cmp-L3 "$B/plan_eval" compare "$W/plan/wb-none" "$W/plan/wb-some" --split test --base-charts "$W/none/eval/charts" --new-charts "$W/some/eval/charts" --md "$W/plan/compare-L3.md" > "$W/plan/compare-L3.out" 2>&1

# ---- 4. Check 5: the 285-D features of the 888 test tracks against the Wave A A4 run, byte for byte.
r features-head "$B/dump_semantic_tone" --mode features --split test --split-file "$SF" --manifest "$M" --out "$W/features-head.jsonl" --threads 4 > "$W/features-head.log" 2>&1
r features-diff "$B/dump_semantic_tone" --mode features-diff --a "$A/features-head.jsonl" --b "$W/features-head.jsonl" > "$W/features-diff.log" 2>&1
cmp "$A/features-head.jsonl" "$W/features-head.jsonl" > "$W/features.cmp" 2>&1; r features-bytes-equal test $? -eq 0

# ---- 5. Check 6: SMD note_eval. The folds file is made here (not in the repository): the SMD test
# tracks of split.json, in 5 folds, whole groups together, groups in sorted order, round robin.
F=$W/smd_test_folds.json
WB_SF=$SF python3 -I - "$F" <<'PY' > "$W/folds.log" 2>&1
import json, os, sys
split = json.load(open(os.environ['WB_SF']))
smd = sorted(a for a, v in split['assignments'].items() if v == 'test' and '/smd/' in a)
groups = sorted({split['groups'][a] for a in smd})
fold_of = {g: i % 5 for i, g in enumerate(groups)}
folds = [[] for _ in range(5)]
for a in smd:
    folds[fold_of[split['groups'][a]]].append(a)
json.dump({'folds': folds}, open(sys.argv[1], 'w'), indent=1)
print(len(smd), 'SMD test tracks,', len(groups), 'groups, folds of', [len(f) for f in folds])
PY
echo "make-folds rc=$?" >> "$S"
shasum -a 256 "$F" > "$W/smd_test_folds.sha256"
if [ -n "${WB_P5_FOLDS:-}" ]; then
  python3 -I -c '
import json, sys
a = sorted(x for f in json.load(open(sys.argv[1]))["folds"] for x in f)
b = sorted(x for f in json.load(open(sys.argv[2]))["folds"] for x in f)
print(len(a), len(b)); sys.exit(0 if a == b and len(a) == 25 else 1)' "$F" "$WB_P5_FOLDS" > "$W/folds-same-tracks.log" 2>&1
  echo "folds-same-tracks-as-p5 rc=$?" >> "$S"
fi
ST=44100:20,44100:30,44100:60,48000:20,48000:30,48000:60
for m in none some; do
  r note-chart-$m "$B/note_eval" chart --split test --split-file "$SF" --manifest "$M" --folds "$F" --charts "$W/$m/eval/charts" --out "$W/note/chart_$m.json" > "$W/note/chart_$m.log" 2>&1
done
r note-live "$B/note_eval" live --split test --split-file "$SF" --manifest "$M" --folds "$F" --settings "$ST" --out "$W/note/live.json" > "$W/note/live.log" 2>&1

# ---- 6. Check 7: live_eval --events --fields on 10 tracks x 8 settings, W_B against W_A (0 rows may change).
sed -e '/^#/d' -e "s|^|$E/|" "$LT" > "$W/live_tracks.abs.txt"
r live-wa "$WAB/live_eval" run --split test --split-file "$SF" --manifest "$M" --tracks "$W/live_tracks.abs.txt" --events --fields --out "$W/live/wa.json" > "$W/live/wa.log" 2>&1
r live-wb "$B/live_eval" run --split test --split-file "$SF" --manifest "$M" --tracks "$W/live_tracks.abs.txt" --events --fields --out "$W/live/wb.json" > "$W/live/wb.log" 2>&1
r live-compare "$B/live_eval" compare "$W/live/wa.json" "$W/live/wb.json" > "$W/live/compare.txt" 2>&1

# ---- 7. Checks 2 and 3: non-inferiority, ECE, zero-change and the Line 3 adjudication.
export WB_B3_DIR=$W WB_A4_DIR=$A WB_P3B_DIR=$P3B WB_EVAL_DATA=$E
export PYTHONDONTWRITEBYTECODE=1
r verify-test python3 -I "$HERE/verify_test_b.py" > "$W/verify_test.out" 2> "$W/verify_test.err"
export P5F_DIR=$W P3B_DIR=$P3B EVAL_DATA=$E
r adjudicate-l3 python3 -I "$TOOLS/adjudicate_l3.py" > "$W/adjudicate_l3.out" 2> "$W/adjudicate_l3.err"
echo DONE >> "$S"
