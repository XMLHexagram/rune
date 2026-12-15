#!/bin/bash
BIN=${P5_BINS:?set P5_BINS}; O=${P5_PERF:?set P5_PERF}; D=${P5_EVAL_DATA:?set P5_EVAL_DATA}
cp ${P5_GATES:?set P5_GATES}/bin/perf_gate $BIN/perf_gate-head
export GUARD="--split dev --split-file $D/split.json --manifest $D/manifest.json"
export RSS_REPS=5
# the first baseline (the one with all 38 RSS rows) gates the memory verdict; set PERF_NO_NICE=1 on a busy host
cd /tmp
bash ${P5_REPO:?set P5_REPO}/chart-analyzer/examples/support/perf_gate.sh $O $O/tracks.txt head:$BIN/perf_gate-head f57974b46:$BIN/perf_gate-f57974b46 377e8dfa1:$BIN/perf_gate-377e8dfa1 ae587d38e:$BIN/perf_gate-ae587d38e > $O/run.log 2>&1
echo "perf-gate rc=$?" > $O/rc.txt
echo PERF-DONE >> $O/rc.txt
