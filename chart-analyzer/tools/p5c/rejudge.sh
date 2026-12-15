#!/bin/bash
# R2: G10 and G11 judged again without --drum-truth (design 7.3), from the cached runs; the outcome lines
# must be those of the runs made with the rule (kept in 5c/G10/with-drum-truth and 5c/G11/with-drum-truth).
set -e
W=${P5_WORK:?set P5_WORK}; R=$W/5c
for g in G10 G11; do
  python3 ${P5_REPO:?set P5_REPO}/chart-analyzer/tools/p5c/p5c.py select $g > $R/$g.rejudge.log 2>&1
  for f in $R/$g/with-drum-truth/*.select.txt; do
    b=$(basename $f)
    diff <(grep '^Outcome by the nested protocol' $f) <(grep '^Outcome by the nested protocol' $R/$g/$b) || { echo "outcome differs: $g $b"; exit 1; }
  done
done
echo "G10 and G11: every outcome is the same without --drum-truth"
