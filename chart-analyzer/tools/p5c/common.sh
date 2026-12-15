#!/bin/bash
# Shared settings of the Phase 5c runs (sourced). Dev only, the corpus cell left out (--dataset).
export D=${P5_EVAL_DATA:?set P5_EVAL_DATA}
export C=${P5_CORPUS:?set P5_CORPUS}
export P=${P5_WORK:?set P5_WORK}
export R=${P5_WORK:?set P5_WORK}/5c
export WT=${P5_REPO:?set P5_REPO}
export FOLDS=$WT/chart-analyzer/P5-FOLDS.json
export EVAL=${EVAL:-$P/bin/eval}
export COMMON="--split dev --split-file $D/split.json --manifest $D/manifest.json"
export RUNFLAGS="$COMMON --corpus $C --dataset ballroom --dataset gtzan --dataset asap --dataset smd --workers 10 --front-cache $P/front-cache --aux --drum-measure --charts-in-run --synthetic $P/synth"
export SELFLAGS="--split dev --split-file $D/split.json --manifest $D/manifest.json --folds $FOLDS --rung 3 --drum-truth"
