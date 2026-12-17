#!/bin/bash
# 5f stage A: the eval runs of §7.2 on the frozen 5f-0 binary (final-test-confirm).
set -u
: "${P5F_DIR:?set P5F_DIR (see README.md)}" "${P3B_DIR:?set P3B_DIR}" "${EVAL_DATA:?set EVAL_DATA}" "${CORPUS_DIR:?set CORPUS_DIR}" "${TMPDIR:?set TMPDIR}"
P=$P5F_DIR; B=$P/bin/eval-bin; E=$EVAL_DATA
CORPUS=$CORPUS_DIR; SF=$E/split.json; M=$E/manifest.json
PR=$P3B_DIR/test_priors.jsonl
S=$P/statusA; : > $S
$B --out $P/none/eval --split test --split-file $SF --manifest $M --corpus $CORPUS --workers 8 --dump-charts $P/none/eval/charts --dump-bundles $P/none/eval/bundles > $P/none.eval.log 2>&1; echo "eval-none rc=$?" >> $S
$B --out $P/some/eval --split test --split-file $SF --manifest $M --corpus $CORPUS --workers 8 --dump-charts $P/some/eval/charts --dump-bundles $P/some/eval/bundles --priors $PR > $P/some.eval.log 2>&1; echo "eval-some rc=$?" >> $S
echo DONE >> $S
