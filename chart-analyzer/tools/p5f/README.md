# Phase 5f: the 888-test run and the report

The scripts of the one final 888-test confirmation (design 7.2) and of `chart-analyzer/P5-REPORT.md`.
The raw files they read and write are in `$P5F_DIR` (not in the repository). No script has a machine path: set the variables below, or the script stops with a hint.

| variable | what |
|---|---|
| `P5F_DIR` | directory of the raw run files (`none/`, `some/`, `plan/`, `note/`, `live/`, `head`, `verify_test.json`, ...) |
| `P3B_DIR` | directory of the P3b (`48bdf814a`) test outputs (`test/`, `test_priors.jsonl`) |
| `EVAL_DATA` | eval data root (`split.json`, `manifest.json`, `ballroom/`, `gtzan/`, ...) |
| `CORPUS_DIR` | the `tools/chart` corpus directory (`stageA.sh`, `stageC.sh`) |
| `BASE_TARGET_DIR` | cargo target directory of the `f57974b46` tree (`stageC.sh`) |
| `TMPDIR` | scratch directory with enough space (shell scripts) |

`gen_report.py REPO OUT.md` needs `P5F_DIR`, `P3B_DIR`, `EVAL_DATA`. The report shows these paths as `$P5F_DIR`, `$P3B_DIR`, `$EVAL_DATA`.

| file | what |
|---|---|
| `stageA.sh` | `eval` on the 888 test tracks, prior None and Some, with the `final-test-confirm` build |
| `stageB2.sh` | `plan_eval` (and its compare), `note_eval live`, `live_eval` for the P5 head and for `f57974b46`; the `note_eval chart` runs came from the first try of `stageB.sh` and were kept (command: `note_eval-bin chart --split test --split-file $SF --manifest $M --folds $P/smd_test_folds.json --charts $P/$m/eval/charts --out $P/note/chart_p5_$m.json`, and the same with `base-p3b/$m/eval/charts` for the base, `m` = `none`, `some`) |
| `stageC.sh` | the old `eval` of `f57974b46` on the same 888 tracks (its charts) |
| `live_tracks.txt` | the 10 test tracks of `live_eval` |
| `base-backport-src.patch` | what was added to the `visualizer/src` of `f57974b46` so that the drivers build there (`scene/live.rs` is copied whole) |
| `verify_test.py` | non-inferiority (group bootstrap) and frozen-prediction ECE |
| `adjudicate_l3.py` | the adjudication of line 3 (the one Rumba exception) |
| `ledger_dump.py` | reads the two `P5_MIGRATION` tables |
| `gen_report.py` | writes `P5-REPORT.md` from the tables, the `PARAMS.md` files, `P5-PARAMS.md` files and the raw files |
