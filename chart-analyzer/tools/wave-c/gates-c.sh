#!/bin/bash
# Wave C gates on the clean HEAD of the viz-wave-c worktree. Every line of summary.txt is
# `name rc=N`; the last line is DONE. Targeted tests only; no `final-test-confirm`, no
# `--all-features`; the frozen test split is never read.
#
#   WC_STAGE   c0 (default): C0 changes nothing under `*/src/` (the analysis is untouched), so
#              the diff of every source directory against WC_BASE must be empty.
#              c1ab: C1a (bytes-identical on the analyzer) and C1b (pre-registered live changes):
#              the 864-dev eval (none and some) and the 285-D are held byte-equal to the base run
#              (`--strict`); the plan of the scenes reads the live signals that C1b changes, so
#              `plan_eval compare` is a report plus the structural check of `plan_structure.py`
#              (every track paired, grid beats unchanged, hits, strong hits and `r(intensity)` not
#              moved); the live fields and series are compared to the base's and reported (not
#              gated); `rhythm_bench` runs the head against the base, and `bench_noise_floor.py`
#              holds its p99 to 1.01, or to the host's own A/A noise floor plus 0.005.
#              Its environment: WC_BASE_RUN (the dev results of WC_BASE), WC_BASE_BIN (its release
#              binaries and a file COMMIT), WC_EVAL_DATA, WC_CORPUS, WC_PRIORS_FINAL, WC_TONE_MODEL,
#              WC_LIVE_TRACKS, WC_BENCH_TRACKS.
#              c1cde (CP3: C1c loudness, C1d annotation normalisation, C1e live same-source): as c1ab, but the
#              dev compare is the R1 one (`eval compare` without `--strict`: stratified reports, no failing
#              rule; the 285-D stays byte-equal), and the aux-dev run is compared with WC_AUX_BASE's
#              (`aux_compare.py`, no score falls by more than the margin 0.01).
#              c2abc (CP4: C2a onset calibration, C2b pulse and meter, C2c tempo and feel): as c1cde, on the CP3
#              head (`WC_BASE`, its analysis: nothing under `compat_v1` or `semantic-tone/weights` moves, and
#              `Params::v1_frozen` is the literal of WC_BASE); the 864-dev and the aux-dev runs are compared
#              with WC_BASE_RUN and WC_AUX_BASE (R1: stratified, no failing rule; `aux_compare.py` gates a fall of
#              more than 0.01), and the 285-D of every dev track stays byte-equal (`features-bytes-equal`).
#              c2de (CP5: C2d signal-layer flash limiter and the melody-note and level fit, C2e live drum fit and the
#              integrated loudness): as c2abc on the CP4 head, and the analyzer's `src/` is the base's byte for byte
#              (`chart-analyzer-src-unchanged`: every change of the batch is in `visualizer/`); the full `rhythm_bench`
#              (A/A and 5 ABBA rounds) always runs (no waiver); `wave_c_c2d`, `wave_c_c2e` and `odd_meter_clock` run,
#              and `note_calib` reports the three melody domains at the head.
#              c2fh (CP6: C2f section and phrase fit on the Slakh constructed proxy, C2h clock fit): on the CP5 head
#              (`WC_BASE`, its runs in WC_BASE_RUN, WC_BASE_BIN and WC_AUX_BASE, built for that commit). The batch
#              changes no default (`phrase_unit` keeps 0.25 and moves in the ledger only), so the analysis of the head
#              is the base's byte for byte: the 864-dev compare is `--strict`, the plan structure holds without any
#              live move, and the 285-D is byte-equal. The analyzer's `src/` differs from the base's in `sections.rs`
#              only and the visualizer's in `chart.rs` and `lib.rs` only (`SongClock::tick_with`, the probe re-export);
#              `compat_v1`, the weights and `v1_frozen` are the base's. `rhythm_bench` runs in full, unless
#              WC_WAIVE_BENCH_STATIC=1 and `visualizer/src/rhythm.rs`, `scene/audio.rs`, `scene/live.rs`, `scene/inputs.rs`, `sweep.rs`, the `rhythm_bench` example and its replay support, `chart-analyzer/src/loudness.rs`, `front.rs` and `playback/` are
#              the base's byte for byte (the live rhythm path does not read the clock or the sections). Needs
#              WC_NUMPY_PY (a python with numpy: the `c2f_fit.py` selftest).
#   WC_BASE    the Wave B freeze commit W_B (default 6c22f7570)
#   WC_REPO    the worktree     WC_TARGET   CARGO_TARGET_DIR     WC_TMP   TMPDIR
#   WC_GATES   output directory (head, status, summary, logs)
#   WC_AUX_ROOT, WC_MANIFEST, WC_FROZEN_SPLIT   the aux corpus, and the frozen manifest and split (read for
#              their counts only): pins are checked and the annotation exclusion asserted
set -u
STAGE=${WC_STAGE:-c0}
case $STAGE in c0|c1ab|c1cde|c2abc|c2de|c2fh) ;; *) echo "WC_STAGE is c0, c1ab, c1cde, c2abc, c2de or c2fh, not $STAGE" >&2; exit 2 ;; esac
R1=0; case $STAGE in c1cde|c2abc|c2de|c2fh) R1=1 ;; esac
# c2fh changes no default: the head's analysis is the base's, so its compares are strict.
STRICT=0; [ "$STAGE" = c2fh ] && STRICT=1
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR=${WC_TARGET:?set WC_TARGET} TMPDIR=${WC_TMP:?set WC_TMP} PYTHONDONTWRITEBYTECODE=1 CARGO_INCREMENTAL=0 GIT_LFS_SKIP_SMUDGE=1
V=${WC_REPO:?set WC_REPO}; G=${WC_GATES:?set WC_GATES}
R_BASE=${WC_BASE:-6c22f7570}
mkdir -p "$G"
cd "$V" || exit 1
GIT="/usr/bin/git -c core.fsmonitor=false"
$GIT rev-parse HEAD > "$G/head"
$GIT status --short > "$G/status-at-start.txt"
S=$G/summary.txt; : > "$S"
# Runs one gate, records `name rc=N` and returns that rc.
run() { local name=$1 rc; shift; "$@" > "$G/$name.log" 2>&1; rc=$?; echo "$name rc=$rc" >> "$S"; return $rc; }
C="cargo +1.98.1"
T=chart-analyzer/tools/wave-c
echo "stage=$STAGE base=$R_BASE" > "$G/stage.txt"
run status-clean-at-start test ! -s "$G/status-at-start.txt"
run base-is-an-ancestor $GIT merge-base --is-ancestor "$R_BASE" HEAD
run fmt $C fmt --all -- --check
run clippy-chart_analyzer $C clippy -p chart_analyzer --all-targets -- -D warnings
run clippy-visualizer $C clippy -p visualizer --all-targets -- -D warnings
[ "$STAGE" != c0 ] && run clippy-playback $C clippy -p playback --all-targets -- -D warnings

# ---- The analysis is untouched: no source file, no frozen front end, no weights.
# The pathspec sees a `src/` file at any depth (`'*/src/'` matched none), and a known change proves it.
SRC=':(glob)**/src/**'
if [ "$STAGE" = c0 ]; then
  run src-pathspec-sees-a-known-change test -n "$($GIT diff "${WC_SRC_PROBE:-1edd92fd865d77af83f265512d82abc0fc04c85d}".."$R_BASE" --stat -- "$SRC")"
  run src-unchanged test -z "$($GIT diff "$R_BASE"..HEAD --stat -- "$SRC")"
fi
# C1c-0 made `compat_v1::onset_strength` `pub(crate)` (c0ae77750, the one line of its signature, pre-registered).
if [ "$STAGE" = c0 ]; then
  run compat-v1-unchanged test -z "$($GIT diff "$R_BASE"..HEAD -- chart-analyzer/src/compat_v1.rs chart-analyzer/src/compat_v1/)"
elif [ "$STAGE" = c2abc ] || [ "$STAGE" = c2de ] || [ "$STAGE" = c2fh ]; then
  run compat-v1-unchanged test -z "$($GIT diff "$R_BASE"..HEAD -- chart-analyzer/src/compat_v1.rs chart-analyzer/src/compat_v1/)"
else
  $GIT diff "$R_BASE"..HEAD -U0 -- chart-analyzer/src/compat_v1.rs chart-analyzer/src/compat_v1/ | /usr/bin/grep -E '^[-+][^-+]' > "$G/compat-v1.changed"
  run compat-v1-only-the-visibility-of-onset-strength test "$(/bin/cat "$G/compat-v1.changed")" = "-fn onset_strength(f: &Front, nf: usize) -> Vec<f64> {
+pub(crate) fn onset_strength(f: &Front, nf: usize) -> Vec<f64> {"
fi
[ "$STAGE" = c2de ] && run chart-analyzer-src-unchanged test -z "$($GIT diff "$R_BASE"..HEAD --stat -- chart-analyzer/src)"
if [ "$STAGE" = c2fh ]; then
  : "${WC_NUMPY_PY:?set WC_NUMPY_PY (a python with numpy, for the c2f_fit selftest)}"
  run chart-analyzer-src-only-sections test "$($GIT diff "$R_BASE"..HEAD --name-only -- chart-analyzer/src)" = chart-analyzer/src/sections.rs
  run visualizer-src-only-the-clock test "$($GIT diff "$R_BASE"..HEAD --name-only -- visualizer/src | tr '\n' ' ')" = "visualizer/src/chart.rs visualizer/src/lib.rs "
fi
run weights-unchanged test -z "$($GIT diff "$R_BASE"..HEAD -- semantic-tone/weights)"
if [ "$STAGE" = c0 ]; then
  run params-unchanged test -z "$($GIT diff "$R_BASE"..HEAD -- chart-analyzer/src/params.rs)"
else
  # I-v1: `Params::v1_frozen` may not change, whatever else `params.rs` does.
  v1_frozen_of() { awk '/pub fn v1_frozen\(\)/ {on=1} on {print} on && /^    }$/ {exit}'; }
  $GIT show "$R_BASE:chart-analyzer/src/params.rs" | v1_frozen_of > "$G/v1-frozen.base"
  v1_frozen_of < chart-analyzer/src/params.rs > "$G/v1-frozen.head"
  run v1-frozen-literal-unchanged sh -c "test -s '$G/v1-frozen.base' && cmp '$G/v1-frozen.base' '$G/v1-frozen.head'"
fi

# ---- The ledgers (the ratchet and the Wave C rules) and the guards.
run test-chart-analyzer-ledger $C test -p chart_analyzer --test ledger
run test-visualizer-ledger $C test -p visualizer --test ledger -- --test-threads=4
run test-guard-eval-example $C test -p chart_analyzer --example eval
run test-guard-aux-eval-example $C test -p chart_analyzer --example aux_eval
run test-visualizer-clock-record $C test -p visualizer --example clock_record

# ---- The tools: each has a selftest, run isolated (-I).
for t in build_melody_tracks build_drum_tracks calib_select gen_grid wc_common plan_structure aux_compare annot_stats bench_noise_floor extract_guitarset extract_groove extract_slakh build_aux_annot build_aux_manifest pin_aux_hashes; do
  tp=$T; case $t in build_melody_tracks|build_drum_tracks|calib_select|gen_grid) tp=visualizer/tools/wave-c ;; esac
  run selftest-$t python3 -I -B "$tp/$t.py" --selftest
done
if [ "$STAGE" = c2fh ]; then
  run selftest-c2f_truth python3 -I -B "$T/c2f_truth.py" --selftest
  run selftest-c2f_fit "$WC_NUMPY_PY" -I -B "$T/c2f_fit.py" selftest
fi

# ---- The default build refuses the holdout and the frozen splits: no `final-test-confirm`.
$C build -q -p chart_analyzer --example aux_eval > "$G/build-aux-eval.log" 2>&1
AE=$CARGO_TARGET_DIR/debug/examples/aux_eval
for split in aux-holdout test dev all; do
  "$AE" run --split "$split" --aux-root /nonexistent --aux-split /nonexistent --aux-manifest /nonexistent --manifest /nonexistent --out "$G/refused-$split" > "$G/refuse-$split.log" 2>&1
  rc=$?
  if [ $rc -ne 0 ] && /usr/bin/grep -q "refused" "$G/refuse-$split.log"; then echo "refuses-split-$split rc=0" >> "$S"; else echo "refuses-split-$split rc=1" >> "$S"; fi
done
# The aux corpus: the pins are the files', the annotation file keeps the 888-test out and agrees
# with the manifest's split, and no row or annotation is of another tier than L1. A missing
# WC_AUX_ROOT is an error, not a skipped gate.
: "${WC_AUX_ROOT:?set WC_AUX_ROOT (the aux corpus)}" "${WC_MANIFEST:?set WC_MANIFEST}" "${WC_FROZEN_SPLIT:?set WC_FROZEN_SPLIT}"
run pins-are-current python3 -I -B "$T/pin_aux_hashes.py" --root "$WC_AUX_ROOT" --check
run annot-excludes-the-frozen-test "$AE" check-annot --aux-annot "$WC_AUX_ROOT/aux-annot.json" --split-file "$WC_FROZEN_SPLIT" --manifest "$WC_MANIFEST" --split aux-dev
run annot-agrees-with-the-aux-split python3 -I -B "$T/build_aux_annot.py" --check-consistency --annot "$WC_AUX_ROOT/aux-annot.json" --aux-manifest "$WC_AUX_ROOT/aux-manifest.json" --aux-split "$WC_AUX_ROOT/aux-split.json"
run aux-split-opens-as-aux-dev "$AE" run --aux-root "$WC_AUX_ROOT" --aux-split "$WC_AUX_ROOT/aux-split.json" --aux-manifest "$WC_AUX_ROOT/aux-manifest.json" --manifest "$WC_MANIFEST" --out "$G/open-check" --split aux-dev --limit 0


# ---- c1ab: the targeted tests, the dev runs against the base run, the live path and its cost.
if [ "$STAGE" != c0 ]; then
  BR=${WC_BASE_RUN:?set WC_BASE_RUN}; BB=${WC_BASE_BIN:?set WC_BASE_BIN}
  D=${WC_EVAL_DATA:?set WC_EVAL_DATA}; CORPUS=${WC_CORPUS:?set WC_CORPUS}
  PRI=${WC_PRIORS_FINAL:?set WC_PRIORS_FINAL}; TRACKS=${WC_LIVE_TRACKS:?set WC_LIVE_TRACKS}
  BT=${WC_BENCH_TRACKS:?set WC_BENCH_TRACKS}
  export SEMANTIC_TONE_MODEL_FILE=${WC_TONE_MODEL:?set WC_TONE_MODEL}
  run base-run-is-the-base test "$(/bin/cat "$BR/DONE" 2>/dev/null)" = "$(/bin/cat "$BB/COMMIT" 2>/dev/null)"
  run test-chart-analyzer-lib $C test --release -p chart_analyzer --lib
  run test-visualizer-lib $C test --release -p visualizer --lib
  run test-visualizer-mechanism $C test --release -p visualizer --test wave_c_c1b
  if [ "$STAGE" = c2fh ]; then
    run test-chart-analyzer-c2f $C test --release --no-fail-fast -p chart_analyzer --test wave_c_c2f --example c2f_sections
    run test-visualizer-c2h $C test --release --no-fail-fast -p visualizer --test wave_c_c2h --test wave_c_c2d --test wave_c_c2e --test odd_meter_clock
    run test-visualizer-examples $C test --release -p visualizer --examples
  fi
  if [ "$STAGE" = c2de ]; then
    run test-visualizer-c2de $C test --release --no-fail-fast -p visualizer --test wave_c_c2d --test wave_c_c2e --test odd_meter_clock
    run test-visualizer-examples $C test --release -p visualizer --examples
  fi
  run test-chart-analyzer-mechanism $C test --release -p chart_analyzer --test wave_c_c1c --test wave_c_c1d --test wave_c_c2 --test odd_meter
  run test-chart-analyzer-synthetic $C test --release -p chart_analyzer --test synthetic --test synthetic_genres
  run test-chart-analyzer-compat $C test --release -p chart_analyzer --test compat_v1_parity
  run test-database-compat-285 $C test --release -p database --test compat_v1_285_parity
  mkdir -p "$G/bin" "$G/head-run"
  run build-eval $C build --release -p chart_analyzer --example eval --example aux_eval
  run build-viz $C build --release -p visualizer --example plan_eval --example live_eval --example rhythm_bench
  run build-db $C build --release -p database --example dump_semantic_tone
  for b in eval plan_eval live_eval rhythm_bench aux_eval dump_semantic_tone; do cp "$CARGO_TARGET_DIR/release/examples/$b" "$G/bin/$b"; done
  BIN=$G/bin; H=$G/head-run
  common=(--split dev --split-file "$D/split.json" --manifest "$D/manifest.json")
  for mode in none some; do
    O=$H/$mode; mkdir -p "$O"; extra=()
    [ $mode = some ] && extra=(--priors "$PRI")
    run head-eval-$mode nice -n 10 "$BIN/eval" --out "$O/eval" "${common[@]}" --corpus "$CORPUS" --workers 6 --dump-charts "$O/eval/charts" --dump-bundles "$O/eval/bundles" ${extra[@]+"${extra[@]}"}
    run head-plan-$mode nice -n 10 "$BIN/plan_eval" --tracks "$O/eval/tracks.jsonl" --charts "$O/eval/charts" "${common[@]}" --effects always --seeds 5 --workers 4 --out "$O/plan"
    # c1ab: byte-equal (`--strict`). c1cde: C1c and C1d change the chart's loudness fields and three defaults on purpose,
    # so the compare is the R1 one (stratified reports, no failing rule), not byte equality.
    strict=(--strict); [ $R1 = 1 ] && [ $STRICT = 0 ] && strict=()
    run strict-eval-$mode "$BIN/eval" compare "$BR/$mode/eval/tracks.jsonl" "$O/eval/tracks.jsonl" ${strict[@]+"${strict[@]}"} "${common[@]}" --base-charts "$BR/$mode/eval/charts" --new-charts "$O/eval/charts" --base-bundles "$BR/$mode/eval/bundles" --new-bundles "$O/eval/bundles" --out "$H/strict-eval-$mode.md"
    # The report of the plan (its own gate is a tempo gate for analyzer changes: C1b moves `tempo` by design).
    run plan-report-$mode sh -c "'$BIN/plan_eval' compare '$BR/$mode/plan' '$O/plan' --base-charts '$BR/$mode/eval/charts' --new-charts '$O/eval/charts' --split dev --md '$H/plan-$mode.md'; echo \"compare rc=\$?\"; true"
    lm=(); [ $R1 = 1 ] && [ $STRICT = 0 ] && lm=(--live-moves)
    run plan-structure-$mode python3 -I -B "$T/plan_structure.py" ${lm[@]+"${lm[@]}"} "$H/plan-$mode.md"
  done
  # I-compat-bit: the 285-D of every dev track is the base's, byte for byte.
  run head-features nice -n 10 "$BIN/dump_semantic_tone" --mode features "${common[@]}" --out "$H/features.jsonl" --threads 4
  run features-diff "$BIN/dump_semantic_tone" --mode features-diff --a "$BR/features.jsonl" --b "$H/features.jsonl"
  cmp "$BR/features.jsonl" "$H/features.jsonl" > "$H/features.cmp" 2>&1; echo "features-bytes-equal rc=$?" >> "$S"
  if [ $R1 = 1 ]; then
    # The aux-dev run against the base's (the aux corpus is read through `aux_eval`, aux-dev only).
    AB=${WC_AUX_BASE:?set WC_AUX_BASE (the aux-dev base run)}
    run aux-eval-head nice -n 10 "$BIN/aux_eval" run --aux-root "$WC_AUX_ROOT" --aux-split "$WC_AUX_ROOT/aux-split.json" --aux-manifest "$WC_AUX_ROOT/aux-manifest.json" --manifest "$WC_MANIFEST" --out "$G/aux-head" --split aux-dev --workers 6
    run aux-compare python3 -I -B "$T/aux_compare.py" "$AB/tracks.jsonl" "$G/aux-head/tracks.jsonl" --md "$G/aux-compare.md"
  fi
  # The live path: C1b changes the signals on purpose, so the compare and the series-diff are reports
  # (their output is the evidence; the rc of `compare` is kept in a file, not gated).
  L=$G/live; mkdir -p "$L"
  run live-head-fields "$BIN/live_eval" run "${common[@]}" --tracks "$TRACKS" --fields --out "$L/head-fields.json"
  "$BIN/live_eval" compare "$BR/live-fields.json" "$L/head-fields.json" > "$L/compare-fields.txt" 2>&1; echo "compare rc=$?" > "$L/compare-fields.rc"
  run live-base-series "$BB/live_eval" run "${common[@]}" --tracks "$TRACKS" --series "$L/series-base" --out "$L/base-series.json"
  run live-head-series "$BIN/live_eval" run "${common[@]}" --tracks "$TRACKS" --series "$L/series-head" --out "$L/head-series.json"
  run live-series-diff-report sh -c "'$BIN/live_eval' series-diff '$L/series-base' '$L/series-head' --md '$L/series-diff.md'; true"
  if [ "$STAGE" = c2de ]; then
    # The three melody domains at the head (a grid of the incumbent alone): chart notes and live notes,
    # `aux-dev` and the SMD dev tracks only (the guards of `note_calib` refuse the rest).
    NC=$G/note-calib; mkdir -p "$NC"
    run build-note-calib $C build --release -p visualizer --example note_calib
    printf '{"points":[{"label":"inc","sets":{}}]}' > "$NC/inc.json"
    run note-calib-chart "$CARGO_TARGET_DIR/release/examples/note_calib" grid chart --tracks "${WC_NOTE_TRACKS:?set WC_NOTE_TRACKS}" --grid "$NC/inc.json" --charts "${WC_NOTE_CHARTS:?set WC_NOTE_CHARTS}" --split-file "$WC_FROZEN_SPLIT" --manifest "$WC_MANIFEST" --aux-split "$WC_AUX_ROOT/aux-split.json" --aux-manifest "$WC_AUX_ROOT/aux-manifest.json" --workers 6 --out "$NC/chart.json"
    run note-calib-live "$CARGO_TARGET_DIR/release/examples/note_calib" grid live --tracks "$WC_NOTE_TRACKS" --grid "$NC/inc.json" --split-file "$WC_FROZEN_SPLIT" --manifest "$WC_MANIFEST" --aux-split "$WC_AUX_ROOT/aux-split.json" --aux-manifest "$WC_AUX_ROOT/aux-manifest.json" --workers 6 --out "$NC/live.json"
    python3 -I -B -c "
import json,sys
for m in ('chart','live'):
    d=json.load(open('$NC/%s.json'%m))['points'][0]['rows']
    by={}
    for r in d: by.setdefault(r['domain'],[]).append(r['f50'])
    print(m,{k:round(sum(v)/len(v),4) for k,v in by.items()})
" > "$NC/domains.txt" 2>&1
  fi
  # WC_WAIVE_BENCH_STATIC=1 (c2abc only): the visualizer and the player's playback code are the same bytes as the
  # base's, so the analyzer's change cannot move the live path's time; the 20 rounds are skipped. Refused when
  # `visualizer/` or `playback/` differ from WC_BASE at all. The full run is due again at CP5.
  if [ "${WC_WAIVE_BENCH_STATIC:-0}" = 1 ]; then
    case $STAGE in c2abc|c2fh) ;; *) echo "WC_WAIVE_BENCH_STATIC is for the stages c2abc and c2fh only" >&2; exit 2 ;; esac
    if [ "$STAGE" = c2fh ]; then
      # The live rhythm path (`rhythm.rs`, its audio input and the player's playback code) is the base's byte for byte.
      run bench-waived-rhythm-path-unchanged test -z "$($GIT diff "$R_BASE"..HEAD --stat -- visualizer/src/rhythm.rs visualizer/src/scene/audio.rs visualizer/src/scene/live.rs visualizer/src/scene/inputs.rs visualizer/src/sweep.rs visualizer/examples/rhythm_bench.rs visualizer/examples/support/replay.rs chart-analyzer/src/loudness.rs chart-analyzer/src/front.rs playback)"
    else
      run bench-waived-vz-unchanged test -z "$($GIT diff "$R_BASE"..HEAD --stat -- visualizer playback)"
    fi
  else
  # rhythm_bench: A/A calibration (the base twice), then 5 paired ABBA rounds, base against head.
  RB=$G/rhythm-bench; mkdir -p "$RB"
  cp "$BB/rhythm_bench" "$RB/rhythm_bench-base"; cp "$BIN/rhythm_bench" "$RB/rhythm_bench-head"
  bench() { local bin=$1 out=$2; "$bin" run "${common[@]}" --tracks "$BT" --count 10 --reps 3 --out "$out"; }
  echo "load before: $(uptime)" > "$RB/run.log"
  for round in 1 2 3 4 5; do
    if [ $((round % 2)) = 1 ]; then order="a b"; else order="b a"; fi
    for v in $order; do run bench-aa-$v-r$round bench "$RB/rhythm_bench-base" "$RB/aa-$v-r$round.json"; done
  done
  run bench-aa-verdict "$RB/rhythm_bench-head" verdict "${common[@]}" --base "$RB"/aa-a-r{1,2,3,4,5}.json --new "$RB"/aa-b-r{1,2,3,4,5}.json
  cp "$G/bench-aa-verdict.log" "$RB/aa-verdict.md"
  for round in 1 2 3 4 5; do
    if [ $((round % 2)) = 1 ]; then order="base head"; else order="head base"; fi
    for v in $order; do run bench-ab-$v-r$round bench "$RB/rhythm_bench-$v" "$RB/ab-$v-r$round.json"; done
  done
  run bench-ab-verdict "$RB/rhythm_bench-head" verdict "${common[@]}" --base "$RB"/ab-base-r{1,2,3,4,5}.json --new "$RB"/ab-head-r{1,2,3,4,5}.json
  cp "$G/bench-ab-verdict.log" "$RB/ab-verdict.md"
  echo "load after: $(uptime)" >> "$RB/run.log"
  # I-rhythm: all 8 settings pass; the p99 of each is at most 1.01, or the A/A noise floor of this host plus 0.005 (printed).
  run bench-8-of-8 test "$(/usr/bin/grep -c '^| [0-9]*hz_' "$RB/ab-verdict.md")" = 8 -a "$(/usr/bin/grep -c '^RESULT: PASS' "$RB/ab-verdict.md")" = 1 -a "$(/usr/bin/grep -c '^RESULT: PASS' "$RB/aa-verdict.md")" = 1
  run bench-p99-noise-floor python3 -I -B "$T/bench_noise_floor.py" "$RB/aa-verdict.md" "$RB/ab-verdict.md"
  fi
fi

# ---- Source hygiene.
$GIT log --format='%H%n%B%n----' "$R_BASE"..HEAD > "$G/messages.txt"
/usr/bin/grep -inE "co-authored-by|generated with|claude|anthropic|chatgpt|openai" "$G/messages.txt" > "$G/attribution-hits.txt"
[ ! -s "$G/attribution-hits.txt" ] && echo "no-ai-attribution rc=0" >> "$S" || echo "no-ai-attribution rc=1" >> "$S"
$GIT diff "$R_BASE"..HEAD > "$G/diff.txt"
$GIT diff "$R_BASE"..HEAD -- '*.rs' '*.sh' '*.py' ':!chart-analyzer/tools/wave-c/gates-c.sh' > "$G/diff-code.txt"
run no-hardcoded-paths test -z "$(/usr/bin/grep -E '^\+' "$G/diff.txt" | /usr/bin/grep -E '/Vol[u]mes|/Users/hexagr[a]m')"
run no-pycache test -z "$(find chart-analyzer/tools visualizer/tools -name __pycache__)"
run no-test-split-flags test -z "$(/usr/bin/grep -E '^\+' "$G/diff-code.txt" | /usr/bin/grep -E '(--all-features|--features final-test-confirm)')"
$GIT status --short > "$G/status-at-end.txt"
[ ! -s "$G/status-at-end.txt" ] && echo "status-clean-at-end rc=0" >> "$S" || echo "status-clean-at-end rc=1" >> "$S"
echo DONE >> "$S"
