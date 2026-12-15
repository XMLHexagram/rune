#!/bin/bash
# 5f stage B: plan_eval, note_eval, live_eval of §7.2 (5f-0 drivers on the P5 head; the same drivers on f57974b46).
set -u
: "${P5F_DIR:?set P5F_DIR (see README.md)}" "${P3B_DIR:?set P3B_DIR}" "${EVAL_DATA:?set EVAL_DATA}" "${CORPUS_DIR:?set CORPUS_DIR}" "${TMPDIR:?set TMPDIR}"
P=$P5F_DIR; E=$EVAL_DATA; SF=$E/split.json; M=$E/manifest.json
S=$P/statusB2; : > $S
N=$P/bin; O=$P/bin-base
mkdir -p $P/plan $P/note $P/live
for m in none some; do
  $N/plan_eval-bin --tracks $P/$m/eval/tracks.jsonl --charts $P/$m/eval/charts --manifest $M --effects always --seeds 5 --split test --split-file $SF --workers 8 --out $P/plan/p5-$m > $P/plan/p5-$m.log 2>&1; echo "plan-p5-$m rc=$?" >> $S
  $O/plan_eval-bin --tracks $P/base-p3b/$m/eval/tracks.jsonl --charts $P/base-p3b/$m/eval/charts --manifest $M --effects always --seeds 5 --split test --split-file $SF --workers 8 --out $P/plan/base-$m > $P/plan/base-$m.log 2>&1; echo "plan-base-$m rc=$?" >> $S
done
$N/plan_eval-bin compare $P/plan/base-none $P/plan/p5-none --split test --base-charts $P/base-p3b/none/eval/charts --new-charts $P/none/eval/charts --md $P/plan/compare-L1.md > $P/plan/compare-L1.out 2>&1; echo "plan-compare-L1 rc=$?" >> $S
$N/plan_eval-bin compare $P/plan/base-some $P/plan/p5-some --split test --base-charts $P/base-p3b/some/eval/charts --new-charts $P/some/eval/charts --md $P/plan/compare-L2.md > $P/plan/compare-L2.out 2>&1; echo "plan-compare-L2 rc=$?" >> $S
$N/plan_eval-bin compare $P/plan/p5-none $P/plan/p5-some --split test --base-charts $P/none/eval/charts --new-charts $P/some/eval/charts --md $P/plan/compare-L3.md > $P/plan/compare-L3.out 2>&1; echo "plan-compare-L3 rc=$?" >> $S
# note_eval
F=$P/smd_test_folds.json
ST=44100:20,44100:30,44100:60,48000:20,48000:30,48000:60
$N/note_eval-bin live --split test --split-file $SF --manifest $M --folds $F --settings $ST --out $P/note/live_p5.json > $P/note/live_p5.log 2>&1; echo "note-live-p5 rc=$?" >> $S
$O/note_eval-bin live --split test --split-file $SF --manifest $M --folds $F --settings $ST --out $P/note/live_base.json > $P/note/live_base.log 2>&1; echo "note-live-base rc=$?" >> $S
# live_eval (live_tracks.txt holds paths relative to EVAL_DATA)
sed -e '/^#/d' -e "s|^|$E/|" "$(dirname "$0")/live_tracks.txt" > $P/live_tracks.abs.txt
$N/live_eval-bin run --split test --split-file $SF --manifest $M --tracks $P/live_tracks.abs.txt --events --out $P/live/p5.json > $P/live/p5.log 2>&1; echo "live-p5 rc=$?" >> $S
$O/live_eval-bin run --split test --split-file $SF --manifest $M --tracks $P/live_tracks.abs.txt --events --out $P/live/base.json > $P/live/base.log 2>&1; echo "live-base rc=$?" >> $S
$N/live_eval-bin compare $P/live/base.json $P/live/p5.json > $P/live/compare.txt 2>&1; echo "live-compare rc=$?" >> $S
echo DONE >> $S
