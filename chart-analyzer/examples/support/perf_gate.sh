#!/bin/bash
# The orchestration of `perf_gate` (design §6.2): three interleaved matrices, each the best of 5 per
# track, then the memory runs (one fresh process per track, cell and repetition), then the verdicts.
#
#   GUARD="--split dev --split-file F --manifest M" \
#   perf_gate.sh OUT_DIR TRACKS NEW_NAME:NEW_BIN BASE_NAME:BASE_BIN [BASE_NAME:BASE_BIN ...]
#
# TRACKS is the file `perf_gate tracks` wrote: 16 bench tracks, then the longest dev tracks. GUARD
# is passed to every `time` and `rss` run (the binary opens the pinned split and refuses a track that
# is not a dev track of it). Every binary is the same driver (`perf_gate.rs`) built over its own
# tree. A baseline built with `--cfg perf_legacy` (ae587d38e) has the two chart cells only, and is
# compared on those. The first matrix runs the trees in the order given, the second rotated by
# one, and so on, so that load from other processes falls on all trees alike.
#
# Environment: ONLY_RSS=1 skips the matrices (their JSON files must be in OUT_DIR already),
# PERF_NO_NICE=1 runs the time matrices without `nice -n 5`, RSS_REPS (default 5) the repetitions of each memory row, whose median is kept. The first BASE
# gates the memory verdict; the others are reference only. Exit status 1 when a verdict fails.
set -u
OUT=$1; TRACKS=$2; shift 2
GUARD=${GUARD:?GUARD="--split dev --split-file F --manifest M" is needed}
mkdir -p "$OUT"
names=(); bins=()
for t in "$@"; do names+=("${t%%:*}"); bins+=("${t#*:}"); done
n=${#names[@]}
REPS=${REPS:-5}
# `nice -n 5` by default; PERF_NO_NICE=1 runs the matrices at normal priority (a busy host).
NICE=(nice -n 5)
[ -n "${PERF_NO_NICE:-}" ] && NICE=()
FIRST=${FIRST:-16}
if [ -z "${ONLY_RSS:-}" ]; then
  for round in 1 2 3; do
    for ((k = 0; k < n; k++)); do
      i=$(( (k + round - 1) % n ))
      # shellcheck disable=SC2086
      ${NICE[@]+"${NICE[@]}"} "${bins[$i]}" time $GUARD --tracks "$TRACKS" --first "$FIRST" --reps "$REPS" \
        --out "$OUT/${names[$i]}-m$round.json" > /dev/null 2> "$OUT/${names[$i]}-m$round.log" \
        || { echo "time run failed: ${names[$i]} round $round"; exit 1; }
    done
    echo "matrix $round done"
  done
fi
# Memory: the median peak resident set of RSS_REPS runs of each cell on each track, a fresh process
# each. One run varies by a few MB with the allocator and the load, so the trees take turns inside
# each repetition. A run that fails (a cell the tree has not) leaves no row for that tree, and
# `rss-verdict` then refuses the missing row.
RSS_REPS=${RSS_REPS:-5}
declare -a rows samples
for ((i = 0; i < n; i++)); do rows[$i]=""; done
median() { printf '%s\n' "$@" | sort -n | awk '{a[NR]=$1} END {print a[int((NR+1)/2)]}'; }
while read -r track; do
  case "$track" in ''|'#'*) continue;; esac
  for cell in chart_decode_none bundle_decode_none; do
    for ((i = 0; i < n; i++)); do samples[$i]=""; done
    for ((r = 0; r < RSS_REPS; r++)); do
      for ((k = 0; k < n; k++)); do
        i=$(( (k + r) % n ))
        [ "${samples[$i]}" = "fail" ] && continue
        # shellcheck disable=SC2086
        out=$( { /usr/bin/time -l "${bins[$i]}" rss $GUARD --tracks "$TRACKS" --track "$track" --cell "$cell" > /dev/null; echo "exit=$?" >&2; } 2>&1 )
        case "$out" in *"exit=0"*) ;; *) samples[$i]="fail"; continue;; esac
        kb=$(echo "$out" | /usr/bin/awk '/maximum resident set size/ {print $1/1024}')
        samples[$i]="${samples[$i]} $kb"
      done
    done
    for ((i = 0; i < n; i++)); do
      [ -z "${samples[$i]}" ] || [ "${samples[$i]}" = "fail" ] && continue
      # shellcheck disable=SC2086
      rows[$i]="${rows[$i]}{\"audio\":\"$track\",\"cell\":\"$cell\",\"kb\":$(median ${samples[$i]})},"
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
  ref=""; [ "$i" -gt 1 ] && ref="--reference"
  "${bins[0]}" rss-verdict --tracks "$TRACKS" $ref --base "$OUT/${names[$i]}-rss.json" --new "$OUT/${names[0]}-rss.json" >> "$V" || rc=1
  /bin/cat "$V"
done
exit $rc
