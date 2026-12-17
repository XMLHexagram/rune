#!/bin/bash
# I-rss-scan (Wave A): the peak RSS of the production 285-D scan path, one track per process,
# before (BASE) and after (NEW) a change, interleaved, N runs each. Reads every place from the
# environment and stops with a message when one is missing. Writes $WA_OUT/rss-scan.tsv
# (track, which, run, rss_bytes, wall_s, answer_bits) and runs rss-summary.py over it.
#
#   WA_BASE_BIN   the `rss_scan` example built at the base commit
#   WA_NEW_BIN    the `rss_scan` example built at the head
#   WA_TRACKS     the dev tracks, one path per line
#   WA_DURATIONS  JSON {path: seconds} of the tracks
#   WA_EVAL_DATA  the evaluation data (split.json, manifest.json)
#   WA_TONE_MODEL the 285-D model file
#   WA_OUT        the output directory
#   WA_RUNS       runs per track and side (default 5)
#   WA_FULL=1     also run `analyze_audio` first, as the scan does (the scan's whole peak)
set -u
FAILED=0
BASE=${WA_BASE_BIN:?set WA_BASE_BIN}
NEW=${WA_NEW_BIN:?set WA_NEW_BIN}
TRACKS=${WA_TRACKS:?set WA_TRACKS}
DUR=${WA_DURATIONS:?set WA_DURATIONS}
D=${WA_EVAL_DATA:?set WA_EVAL_DATA}
MODEL=${WA_TONE_MODEL:?set WA_TONE_MODEL}
OUT=${WA_OUT:?set WA_OUT}
RUNS=${WA_RUNS:-5}
EXTRA=""
[ "${WA_FULL:-0}" = 1 ] && EXTRA="--full"
mkdir -p "$OUT"
TSV=$OUT/rss-scan.tsv
: > "$TSV"
one() { # which bin run track
  local which=$1 bin=$2 run=$3 track=$4 err
  err=$(mktemp "${TMPDIR:-/tmp}/rss.XXXXXX")
  local out
  out=$(/usr/bin/time -l "$bin" --audio "$track" --model "$MODEL" --split dev \
    --split-file "$D/split.json" --manifest "$D/manifest.json" $EXTRA 2> "$err")
  local rc=$?
  local rss
  rss=$(/usr/bin/awk '/maximum resident set size/ {print $1}' "$err")
  local wall bits
  wall=$(echo "$out" | python3 -I -c 'import json,sys; print(json.loads(sys.stdin.read())["wall_s"])' 2>/dev/null)
  bits=$(echo "$out" | python3 -I -c 'import json,sys; d=json.loads(sys.stdin.read()); print(d["logit_sum_bits"], d["bpm"], d["key_id"])' 2>/dev/null | tr ' ' '_')
  if [ $rc -ne 0 ]; then
    echo "FAILED $which $track rc=$rc" >&2; /usr/bin/tail -3 "$err" >&2
    FAILED=1; rss=0; bits=none # a failed process leaves no peak and no answer
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$track" "$which" "$run" "${rss:-0}" "${wall:-0}" "${bits:-none}" >> "$TSV"
  rm -f "$err"
}
while IFS= read -r track; do
  [ -z "$track" ] && continue
  for run in $(seq 1 "$RUNS"); do
    one base "$BASE" "$run" "$track"
    one new "$NEW" "$run" "$track"
  done
  echo "done $track" >&2
done < "$TRACKS"
python3 -I "$(dirname "$0")/rss-summary.py" "$TSV" "$DUR" > "$OUT/rss-scan-report.md"
SRC=$?
/bin/cat "$OUT/rss-scan-report.md"
# Fails when a process failed, a row is missing or zero, the answers differ or a peak rose.
[ $FAILED -eq 0 ] && [ $SRC -eq 0 ]
