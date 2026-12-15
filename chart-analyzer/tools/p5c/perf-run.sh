#!/bin/bash
BIN=/Volumes/SSD2T2/tmp/viz-arch/p5c-perf-bins; O=/Volumes/SSD2T2/tmp/viz-arch/p5c-perf; D=/Volumes/SSD2T2/rune-eval-data
cp /Volumes/SSD2T2/tmp/viz-arch/p5c-gates/bin/perf_gate $BIN/perf_gate-head
export GUARD="--split dev --split-file $D/split.json --manifest $D/manifest.json"
export RSS_REPS=5
cd /tmp
bash /Volumes/SSD2T2/rune-losse-cache/wt-viz-arch/chart-analyzer/examples/support/perf_gate.sh $O $O/tracks.txt head:$BIN/perf_gate-head 377e8dfa1:$BIN/perf_gate-377e8dfa1 f57974b46:$BIN/perf_gate-f57974b46 ae587d38e:$BIN/perf_gate-ae587d38e > $O/run.log 2>&1
echo "perf-gate rc=$?" > $O/rc.txt
echo PERF-DONE >> $O/rc.txt
