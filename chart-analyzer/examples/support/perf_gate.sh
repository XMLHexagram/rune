#!/bin/bash
# The orchestration of `perf_gate` (design §6.2): three interleaved matrices, each the best of 5 per
# track, then the memory runs (one fresh process per track and cell), then the verdicts.
#
#   perf_gate.sh OUT_DIR TRACKS NEW_NAME:NEW_BIN BASE_NAME:BASE_BIN [BASE_NAME:BASE_BIN ...]
#
# TRACKS is the file `perf_gate tracks` wrote: 16 bench tracks, then the longest dev tracks.
# Every binary is the same driver (`perf_gate.rs`) built over its own tree. A baseline built with
# `--cfg perf_legacy` (ae587d38e) has the two chart cells only, and is compared on those.
# The first matrix runs the trees in the order given, the second rotated by one, and so on, so that
# load from other processes falls on all trees alike. Exit status 1 when a verdict fails.
set -u
OUT=$1; TRACKS=$2; shift 2
mkdir -p "$OUT"
names=(); bins=()
for t in "$@"; do names+=("${t%%:*}"); bins+=("${t#*:}"); done
n=${#names[@]}
REPS=${REPS:-5}
FIRST=${FIRST:-16}
[ -z "${ONLY_RSS:-}" ] && for round in 1 2 3; do
  for ((k = 0; k < n; k++)); do
    i=$(( (k + round - 1) % n ))
    nice -n 5 "${bins[$i]}" time --tracks "$TRACKS" --first "$FIRST" --reps "$REPS" \
      --out "$OUT/${names[$i]}-m$round.json" > /dev/null 2> "$OUT/${names[$i]}-m$round.log"
  done
  echo "matrix $round done"
done
# Memory: the lowest peak resident set of RSS_REPS runs (default 7) of each cell on each track, a
# fresh process each. One run varies by a few MB with the allocator and the load, so the trees take
# turns inside each repetition, and the lowest of the repetitions is kept. A run that fails (a cell
# the tree has not) leaves no row for that tree.
RSS_REPS=${RSS_REPS:-7}
declare -a rows best
for ((i = 0; i < n; i++)); do rows[$i]=""; done
while read -r track; do
  case "$track" in ''|'#'*) continue;; esac
  for cell in chart_decode_none bundle_decode_none; do
    for ((i = 0; i < n; i++)); do best[$i]=""; done
    for ((r = 0; r < RSS_REPS; r++)); do
      for ((k = 0; k < n; k++)); do
        i=$(( (k + r) % n ))
        [ "${best[$i]}" = "fail" ] && continue
        out=$( { /usr/bin/time -l "${bins[$i]}" rss --track "$track" --cell "$cell" > /dev/null; echo "exit=$?" >&2; } 2>&1 )
        case "$out" in *"exit=0"*) ;; *) best[$i]="fail"; continue;; esac
        kb=$(echo "$out" | /usr/bin/awk '/maximum resident set size/ {print $1/1024}')
        if [ -z "${best[$i]}" ] || [ "$(echo "$kb < ${best[$i]}" | bc)" = 1 ]; then best[$i]=$kb; fi
      done
    done
    for ((i = 0; i < n; i++)); do
      [ -z "${best[$i]}" ] || [ "${best[$i]}" = "fail" ] && continue
      rows[$i]="${rows[$i]}{\"audio\":\"$track\",\"cell\":\"$cell\",\"kb\":${best[$i]}},"
    done
  done
done < "$TRACKS"
for ((i = 0; i < n; i++)); do
  echo "{\"rows\":[${rows[$i]%,}]}" > "$OUT/${names[$i]}-rss.json"
done
rc=0
for ((i = 1; i < n; i++)); do
  V="$OUT/verdict-${names[0]}-vs-${names[$i]}.md"
  echo "## ${names[0]} against ${names[$i]}" > "$V"
  "${bins[0]}" verdict --base "$OUT/${names[$i]}"-m{1,2,3}.json --new "$OUT/${names[0]}"-m{1,2,3}.json >> "$V" || rc=1
  echo >> "$V"
  "${bins[0]}" rss-verdict --base "$OUT/${names[$i]}-rss.json" --new "$OUT/${names[0]}-rss.json" >> "$V" || rc=1
  /bin/cat "$V"
done
exit $rc
