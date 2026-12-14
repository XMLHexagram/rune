#!/bin/bash
# Shared settings of the Phase 5c runs (sourced). Dev only, the corpus cell left out (--dataset).
export D=/Volumes/SSD2T2/rune-eval-data
export C=/Users/hexagram/Projects/rune-losse/tools/chart
export P=/Volumes/SSD2T2/tmp/viz-arch/p5
export R=/Volumes/SSD2T2/tmp/viz-arch/p5/5c
export WT=/Volumes/SSD2T2/rune-losse-cache/wt-viz-arch
export FOLDS=$WT/chart-analyzer/P5-FOLDS.json
export EVAL=${EVAL:-$P/bin/eval}
export COMMON="--split dev --split-file $D/split.json --manifest $D/manifest.json"
export RUNFLAGS="$COMMON --corpus $C --dataset ballroom --dataset gtzan --dataset asap --dataset smd --workers 10 --front-cache $P/front-cache --aux --drum-measure --charts-in-run --synthetic $P/synth"
export SELFLAGS="--split dev --split-file $D/split.json --manifest $D/manifest.json --folds $FOLDS --rung 3 --drum-truth"
