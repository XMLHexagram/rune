#!/bin/bash
# f57974b46's own eval (its old --subset test CLI) on all 888 test tracks: the chart baseline of §7.2.
set -u
: "${P5F_DIR:?set P5F_DIR (see README.md)}" "${P3B_DIR:?set P3B_DIR}" "${EVAL_DATA:?set EVAL_DATA}" "${CORPUS_DIR:?set CORPUS_DIR}" "${TMPDIR:?set TMPDIR}"
: "${BASE_TARGET_DIR:?set BASE_TARGET_DIR (cargo target dir of the f57974b46 tree)}"
P=$P5F_DIR; B=$BASE_TARGET_DIR/release/examples/eval
CORPUS=$CORPUS_DIR; SF=$EVAL_DATA/split.json
S=$P/statusC; : > $S
$B --out $P/base-eval/none --subset test --corpus $CORPUS --workers 8 --dump-charts $P/base-eval/none/charts > $P/base-eval-none.log 2>&1; echo "base-eval-none rc=$?" >> $S
$B --out $P/base-eval/some --subset test --corpus $CORPUS --workers 8 --dump-charts $P/base-eval/some/charts --priors $P3B_DIR/test_priors.jsonl --split-file $SF > $P/base-eval-some.log 2>&1; echo "base-eval-some rc=$?" >> $S
echo DONE >> $S
