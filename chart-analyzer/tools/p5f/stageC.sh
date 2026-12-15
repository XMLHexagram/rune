#!/bin/bash
# f57974b46's own eval (its old --subset test CLI) on all 888 test tracks: the chart baseline of §7.2.
set -u
P=/Volumes/SSD2T2/tmp/viz-arch/p5f; B=/Volumes/SSD2T2/rune-losse-cache/p5f-base-target/release/examples/eval
CORPUS=/Users/hexagram/Projects/rune-losse/tools/chart; SF=/Volumes/SSD2T2/rune-eval-data/split.json
export TMPDIR=/Volumes/SSD2T2/tmp
S=$P/statusC; : > $S
$B --out $P/base-eval/none --subset test --corpus $CORPUS --workers 8 --dump-charts $P/base-eval/none/charts > $P/base-eval-none.log 2>&1; echo "base-eval-none rc=$?" >> $S
$B --out $P/base-eval/some --subset test --corpus $CORPUS --workers 8 --dump-charts $P/base-eval/some/charts --priors /Volumes/SSD2T2/tmp/viz-arch/p3b/test_priors.jsonl --split-file $SF > $P/base-eval-some.log 2>&1; echo "base-eval-some rc=$?" >> $S
echo DONE >> $S
