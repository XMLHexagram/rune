#!/bin/bash
# 5f stage A: the eval runs of §7.2 on the frozen 5f-0 binary (final-test-confirm).
set -u
P=/Volumes/SSD2T2/tmp/viz-arch/p5f; B=$P/bin/eval-bin; E=/Volumes/SSD2T2/rune-eval-data
CORPUS=/Users/hexagram/Projects/rune-losse/tools/chart; SF=$E/split.json; M=$E/manifest.json
PR=/Volumes/SSD2T2/tmp/viz-arch/p3b/test_priors.jsonl
export TMPDIR=/Volumes/SSD2T2/tmp
S=$P/statusA; : > $S
$B --out $P/none/eval --split test --split-file $SF --manifest $M --corpus $CORPUS --workers 8 --dump-charts $P/none/eval/charts --dump-bundles $P/none/eval/bundles > $P/none.eval.log 2>&1; echo "eval-none rc=$?" >> $S
$B --out $P/some/eval --split test --split-file $SF --manifest $M --corpus $CORPUS --workers 8 --dump-charts $P/some/eval/charts --dump-bundles $P/some/eval/bundles --priors $PR > $P/some.eval.log 2>&1; echo "eval-some rc=$?" >> $S
echo DONE >> $S
