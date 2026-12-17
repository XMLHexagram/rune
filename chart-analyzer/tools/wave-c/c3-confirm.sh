#!/bin/bash
# Wave C, C3: the one 888-test and aux-holdout confirmation of the frozen Wave C commit (design section 5.5).
# It confirms, it does not select: nothing here changes a parameter or a source file, and a failed
# step stops the run (the failure goes to the lead, nothing is run again with a changed tree).
#
# Every step appends `name rc=N` to $WC_C3_DIR/status; the last line is DONE when all steps ran.
# A stop leaves `STOPPED name` as the last line and no DONE. The one rc that may be non-zero is
# `cmp-eval-L3`: the raw Line 3 compare names the one disclosed Rumba track and is adjudicated.
# Reads every place from the environment (none is written here):
#
#   WC_REPO        the worktree (its HEAD may differ from WC_FROZEN in no `src/`, example, test or manifest)
#   WC_FROZEN      the frozen commit FROZEN_HEAD     WC_C0   the Wave C start (the aux-holdout base; its analysis is Wave B's)
#   WC_TARGET      CARGO_TARGET_DIR of every build   WC_TMP   TMPDIR
#   WC_C3_DIR      output directory (bin/, none/, some/, plan/, note/, live/, aux/, status, verify_test.*)
#   WC_B3_DIR      the files of the Wave B 888-test run (none/, some/, plan/, note/, live/, features-head.jsonl)
#   WC_A4_DIR      the files of the Wave A A4 888-test run (none/, some/, plan/, note/, features-head.jsonl)
#   WC_P3B_DIR     the P3b (48bdf814a) test outputs (test/, test_priors.jsonl)
#   WC_EVAL_DATA   evaluation data root (split.json, manifest.json)    WC_CORPUS   tools/chart corpus
#   WC_AUX_ROOT    the aux corpus (aux-manifest.json, aux-split.json, aux-annot.json)
#   WC_TONE_MODEL  the 285-D model file (SEMANTIC_TONE_MODEL_FILE)
#   WC_FEATURE     the cargo feature of the final confirmation (the caller names it; no file of the repository does)
#   WC_LIVE_TRACKS chart-analyzer/tools/p5f/live_tracks.txt (paths relative to WC_EVAL_DATA)
#   WC_P5_FOLDS    (optional) the P5 `smd_test_folds.json`, to check that the new folds name the same tracks
set -u
export PATH="$HOME/.cargo/bin:$PATH" TMPDIR=${WC_TMP:?set WC_TMP} CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1 PYTHONDONTWRITEBYTECODE=1
V=${WC_REPO:?set WC_REPO}; FZ=${WC_FROZEN:?set WC_FROZEN}; C0=${WC_C0:?set WC_C0}
T=${WC_TARGET:?set WC_TARGET}
W=${WC_C3_DIR:?set WC_C3_DIR}; BW=${WC_B3_DIR:?set WC_B3_DIR}; A=${WC_A4_DIR:?set WC_A4_DIR}; P3B=${WC_P3B_DIR:?set WC_P3B_DIR}
E=${WC_EVAL_DATA:?set WC_EVAL_DATA}; CORPUS=${WC_CORPUS:?set WC_CORPUS}; AX=${WC_AUX_ROOT:?set WC_AUX_ROOT}
LT=${WC_LIVE_TRACKS:?set WC_LIVE_TRACKS}
FEAT=${WC_FEATURE:?set WC_FEATURE}
export SEMANTIC_TONE_MODEL_FILE=${WC_TONE_MODEL:?set WC_TONE_MODEL}
SF=$E/split.json; M=$E/manifest.json
HERE=$(cd "$(dirname "$0")" && pwd)
TOOLS=$HERE/../p5f
GIT="/usr/bin/git -c core.fsmonitor=false"
C="cargo +1.98.1"
mkdir -p "$W/bin" "$W/bin-c0" "$W/none" "$W/some" "$W/plan" "$W/note" "$W/live" "$W/aux"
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

# ---- 0. The tree is the frozen one: nothing that builds a binary differs from FROZEN_HEAD, and the tree is clean.
cd "$V" || exit 1
$GIT rev-parse HEAD > "$W/head"
$GIT status --short > "$W/status-at-start.txt"
r tree-clean test ! -s "$W/status-at-start.txt"
r frozen-is-ancestor $GIT merge-base --is-ancestor "$FZ" HEAD
r c0-is-ancestor-of-frozen $GIT merge-base --is-ancestor "$C0" "$FZ"
$GIT diff "$FZ"..HEAD --stat -- ':(glob)**/src/**' ':(glob)**/examples/**' ':(glob)**/tests/**' ':(glob)**/Cargo.toml' Cargo.lock > "$W/src-since-frozen.txt"
r src-unchanged-since-frozen test ! -s "$W/src-since-frozen.txt"

# ---- 1. The binaries of the head, built with the one feature that opens the test split (named by WC_FEATURE; never the all-features switch).
export CARGO_TARGET_DIR=$T
r build-eval $C build --release -p chart_analyzer --features "$FEAT" --example eval --example aux_eval > "$W/build-eval.log" 2>&1
r build-viz $C build --release -p visualizer --features "$FEAT" --example plan_eval --example note_eval --example live_eval > "$W/build-viz.log" 2>&1
r build-db $C build --release -p database --features "$FEAT" --example dump_semantic_tone > "$W/build-db.log" 2>&1
for b in eval aux_eval plan_eval note_eval live_eval dump_semantic_tone; do cp "$T/release/examples/$b" "$B/$b"; done
shasum -a 256 "$B"/* | sed "s|$B/||" > "$W/bin-sha256.txt"

# ---- 1b. The aux-holdout base: `aux_eval` of the Wave C start (the analysis is Wave B's), same feature, a temporary worktree.
CB=$W/bin-c0
if [ ! -x "$CB/aux_eval" ]; then
  CS=$W/c0-src
  r c0-worktree-add $GIT worktree add --detach "$CS" "$C0" > "$W/c0-worktree.log" 2>&1
  ( cd "$CS" && CARGO_TARGET_DIR=$T $C build --release -p chart_analyzer --features "$FEAT" --example aux_eval ) > "$W/build-c0-aux.log" 2>&1
  echo "build-c0-aux rc=$?" >> "$S"
  cp "$T/release/examples/aux_eval" "$CB/aux_eval" || { echo "STOPPED build-c0-aux" >> "$S"; exit 1; }
  echo "$C0" > "$CB/COMMIT"
  r c0-worktree-remove $GIT worktree remove --force "$CS"
  shasum -a 256 "$CB/aux_eval" | sed "s|$CB/||" >> "$W/bin-sha256.txt"
fi
cd "$V" || exit 1

# ---- 2. Check 2: eval on the 888 test tracks, prior None and Some, then the compares.
r eval-none "$B/eval" --out "$W/none/eval" --split test --split-file "$SF" --manifest "$M" --corpus "$CORPUS" --workers 6 --dump-charts "$W/none/eval/charts" --dump-bundles "$W/none/eval/bundles" > "$W/none.eval.log" 2>&1
r eval-some "$B/eval" --out "$W/some/eval" --split test --split-file "$SF" --manifest "$M" --corpus "$CORPUS" --workers 6 --dump-charts "$W/some/eval/charts" --dump-bundles "$W/some/eval/bundles" --priors "$P3B/test_priors.jsonl" > "$W/some.eval.log" 2>&1
# L1: Wave B None -> Wave C None; L2: Wave B Some -> Wave C Some; L3: Wave C None -> Wave C Some.
# L1A, L2A: the same against Wave A (the cumulative line over both waves).
r cmp-eval-L1 "$B/eval" compare "$BW/none/eval/tracks.jsonl" "$W/none/eval/tracks.jsonl" --base-charts "$BW/none/eval/charts" --new-charts "$W/none/eval/charts" --subset test --out "$W/eval-compare-L1.md" > "$W/eval-compare-L1.log" 2>&1
r cmp-eval-L2 "$B/eval" compare "$BW/some/eval/tracks.jsonl" "$W/some/eval/tracks.jsonl" --base-charts "$BW/some/eval/charts" --new-charts "$W/some/eval/charts" --subset test --out "$W/eval-compare-L2.md" > "$W/eval-compare-L2.log" 2>&1
r cmp-eval-L3 "$B/eval" compare "$W/none/eval/tracks.jsonl" "$W/some/eval/tracks.jsonl" --base-charts "$W/none/eval/charts" --new-charts "$W/some/eval/charts" --subset test --out "$W/eval-compare-L3.md" > "$W/eval-compare-L3.log" 2>&1
r cmp-eval-L1A "$B/eval" compare "$A/none/eval/tracks.jsonl" "$W/none/eval/tracks.jsonl" --base-charts "$A/none/eval/charts" --new-charts "$W/none/eval/charts" --subset test --out "$W/eval-compare-L1A.md" > "$W/eval-compare-L1A.log" 2>&1
r cmp-eval-L2A "$B/eval" compare "$A/some/eval/tracks.jsonl" "$W/some/eval/tracks.jsonl" --base-charts "$A/some/eval/charts" --new-charts "$W/some/eval/charts" --subset test --out "$W/eval-compare-L2A.md" > "$W/eval-compare-L2A.log" 2>&1

# ---- 3. Check 4: plan_eval on the new charts, the compares (reports: Wave C moves tempo by R1) and the structure check.
for m in none some; do
  r plan-$m "$B/plan_eval" --tracks "$W/$m/eval/tracks.jsonl" --charts "$W/$m/eval/charts" --manifest "$M" --effects always --seeds 5 --split test --split-file "$SF" --workers 6 --out "$W/plan/wc-$m" > "$W/plan/wc-$m.log" 2>&1
done
for m in none some; do
  for wave in b:$BW:wb a:$A:wa; do
    IFS=: read -r tag dir pre <<< "$wave"
    L=L1; [ $m = some ] && L=L2; [ $tag = a ] && L=${L}A
    sh -c "'$B/plan_eval' compare '$dir/plan/$pre-$m' '$W/plan/wc-$m' --split test --base-charts '$dir/$m/eval/charts' --new-charts '$W/$m/eval/charts' --md '$W/plan/compare-$L.md'; echo \"compare rc=\$?\"; true" > "$W/plan/compare-$L.out" 2>&1
    r plan-structure-$L python3 -I -B "$HERE/plan_structure.py" --live-moves --expect 888 "$W/plan/compare-$L.md" > "$W/plan/structure-$L.out" 2>&1
  done
done
r plan-cmp-L3 "$B/plan_eval" compare "$W/plan/wc-none" "$W/plan/wc-some" --split test --base-charts "$W/none/eval/charts" --new-charts "$W/some/eval/charts" --md "$W/plan/compare-L3.md" > "$W/plan/compare-L3.out" 2>&1

# ---- 4. Check 5: the 285-D features of the 888 test tracks against the Wave B run, byte for byte.
r features-head "$B/dump_semantic_tone" --mode features --split test --split-file "$SF" --manifest "$M" --out "$W/features-head.jsonl" --threads 4 > "$W/features-head.log" 2>&1
r features-diff "$B/dump_semantic_tone" --mode features-diff --a "$BW/features-head.jsonl" --b "$W/features-head.jsonl" > "$W/features-diff.log" 2>&1
cmp "$BW/features-head.jsonl" "$W/features-head.jsonl" > "$W/features.cmp" 2>&1; r features-bytes-equal test $? -eq 0

# ---- 5. Check 6: SMD note_eval. The folds file is made here (not in the repository): the SMD test
# tracks of split.json, in 5 folds, whole groups together, groups in sorted order, round robin.
F=$W/smd_test_folds.json
WC_SF=$SF python3 -I - "$F" <<'PY' > "$W/folds.log" 2>&1
import json, os, sys
split = json.load(open(os.environ['WC_SF']))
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
r folds-same-as-wave-b cmp "$F" "$BW/smd_test_folds.json"
if [ -n "${WC_P5_FOLDS:-}" ]; then
  python3 -I -c '
import json, sys
a = sorted(x for f in json.load(open(sys.argv[1]))["folds"] for x in f)
b = sorted(x for f in json.load(open(sys.argv[2]))["folds"] for x in f)
print(len(a), len(b)); sys.exit(0 if a == b and len(a) == 25 else 1)' "$F" "$WC_P5_FOLDS" > "$W/folds-same-tracks.log" 2>&1
  echo "folds-same-tracks-as-p5 rc=$?" >> "$S"
fi
ST=44100:20,44100:30,44100:60,48000:20,48000:30,48000:60
for m in none some; do
  r note-chart-$m "$B/note_eval" chart --split test --split-file "$SF" --manifest "$M" --folds "$F" --charts "$W/$m/eval/charts" --out "$W/note/chart_$m.json" > "$W/note/chart_$m.log" 2>&1
done
r note-live "$B/note_eval" live --split test --split-file "$SF" --manifest "$M" --folds "$F" --settings "$ST" --out "$W/note/live.json" > "$W/note/live.log" 2>&1

# ---- 6. Check 7: live_eval --events --fields on 10 tracks x 8 settings. Wave C moves the live signals by design
# (C1b, C1e, C2d, C2e), so the compare with Wave B's run is a report, not a gate.
sed -e '/^#/d' -e "s|^|$E/|" "$LT" > "$W/live_tracks.abs.txt"
r live-wc "$B/live_eval" run --split test --split-file "$SF" --manifest "$M" --tracks "$W/live_tracks.abs.txt" --events --fields --out "$W/live/wc.json" > "$W/live/wc.log" 2>&1
sh -c "'$B/live_eval' compare '$BW/live/wb.json' '$W/live/wc.json'; true" > "$W/live/compare.txt" 2>&1

# ---- 7. Checks 2 and 3: non-inferiority, ECE, tempo flips and the Line 3 adjudication.
export WC_C3_DIR=$W WC_B3_DIR=$BW WC_A4_DIR=$A WC_P3B_DIR=$P3B WC_EVAL_DATA=$E
r verify-test python3 -I -B "$HERE/verify_test_c.py" > "$W/verify_test.out" 2> "$W/verify_test.err"
export P5F_DIR=$W P3B_DIR=$P3B EVAL_DATA=$E
r adjudicate-l3 python3 -I -B "$TOOLS/adjudicate_l3.py" > "$W/adjudicate_l3.out" 2> "$W/adjudicate_l3.err"

# ---- 8. aux-holdout, once: the head against the Wave C start, each dataset's score, 95 % lower bound above -0.01.
AUXA=(--aux-root "$AX" --aux-split "$AX/aux-split.json" --aux-manifest "$AX/aux-manifest.json" --manifest "$M")
r aux-holdout-head nice -n 10 "$B/aux_eval" run "${AUXA[@]}" --out "$W/aux/head" --split aux-holdout --workers 6 > "$W/aux/head.log" 2>&1
r aux-holdout-base nice -n 10 "$CB/aux_eval" run "${AUXA[@]}" --out "$W/aux/base" --split aux-holdout --workers 6 > "$W/aux/base.log" 2>&1
r aux-compare python3 -I -B "$HERE/aux_compare.py" "$W/aux/base/tracks.jsonl" "$W/aux/head/tracks.jsonl" --md "$W/aux/compare.md" > "$W/aux/compare.out" 2>&1
echo DONE >> "$S"
