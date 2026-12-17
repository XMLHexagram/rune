#!/usr/bin/env python3
"""Phase 5c driver: per group, the sweeps of the pre-registered grids and one `eval select` per factor.

  p5c.py run G1            runs CUR (with the accepted sets), every sweep of the group, every select
  p5c.py cur G1            only CUR
  p5c.py select G1 [F...]  only the selects (sweeps already there)
  p5c.py accept name=value adds a value to state.json (the accepted sets, carried to the next group)

Raw runs go to R/<g>/ (R/<g>/cur, R/<g>/<factor>/<point>/, R/<g>/<factor>.select.txt).
Dev only; the corpus cell is left out of every run (--dataset). No 888-test file is named anywhere here.
"""
import json, os, subprocess, sys, shlex, time

P = os.environ["P5_WORK"]
R = P + "/5c"
D = os.environ["P5_EVAL_DATA"]
C = os.environ["P5_CORPUS"]
WT = os.environ["P5_REPO"]
EVAL = P + "/bin/eval"
PLAN = P + "/bin/plan_eval"
FOLDS = WT + "/chart-analyzer/P5-FOLDS.json"
COMMON = f"--split dev --split-file {D}/split.json --manifest {D}/manifest.json"
RUNFLAGS = (f"{COMMON} --corpus {C} --dataset ballroom --dataset gtzan --dataset asap --dataset smd "
            f"--workers 10 --front-cache {P}/front-cache --aux --drum-measure --charts-in-run --synthetic {P}/synth")
SELFLAGS = f"{COMMON} --folds {FOLDS} --rung 3 --drum-truth"
# design 7.3: the O8 drum-truth rule is for G1 to G9; G10 and G11 judge under the original DRUM_CELL_RULES
SELFLAGS_PLAIN = f"{COMMON} --folds {FOLDS} --rung 3"
BASE = R + "/base/run"
STATE = R + "/state.json"

SBP = ["same_beat_presence", "drum_auc"]
G9C = ["drum_auc"]

# group -> ordered list of factors: (name, kind, objective, constraints, values) ; kind 'sweep' or 'grid'
# a grid factor has values = {param: [values]}; objective may be a list (run one select per objective)
GROUPS = {
    "G1": [
        ("local_seconds", "sweep", ["beat_f"], SBP, ["1.5", "2.25", "4.5", "6"]),
        ("local_floor", "sweep", ["beat_f"], SBP, ["0.05", "0.075", "0.15", "0.2"]),
    ],
    "G6": [
        ("feel_win", "sweep", ["acc1"], SBP, ["4", "6", "12", "16"]),
        ("feel_step", "sweep", ["acc1"], SBP, ["1", "1.5", "3", "4"]),
        ("feel_band", "sweep", ["acc1"], SBP, ["0.25:12", "1:12", "0.5:6", "0.5:24"]),
    ],
    "G2": [
        ("min_max_bpm", "grid", ["acc2", "acc1"], SBP,
         {"min_bpm": ["40", "45", "55", "60"], "max_bpm": ["200", "215", "250", "280"]}),
    ],
    "G4": [
        ("tempo_win", "sweep", ["acc1"], SBP, ["4", "6", "12", "16"]),
        ("tempo_step", "sweep", ["acc1"], SBP, ["0.5", "0.75", "1.5", "2"]),
        ("tempo_lag_window", "sweep", ["acc1"], SBP, ["2", "3", "6", "8"]),
    ],
    "G5": [
        ("tempo_change", "sweep", ["acc1"], SBP, ["15", "22.5", "45", "60"]),
        ("anchor_width", "sweep", ["acc1"], SBP, ["0.375", "0.5625", "1.125", "1.5"]),
        ("multiples", "sweep", ["acc1"], SBP,
         ["1:1:2:1:3:1:4:1", "0.5:1:1:1:2:1:3:1:4:1", "0.5:0.5:1:1:2:1:3:1"]),
        ("double_tolerance", "sweep", ["acc1"], SBP, ["0.05", "0.075", "0.15", "0.2"]),
        ("evidence_floor", "sweep", ["acc1"], SBP, ["0.0005", "0.00075", "0.0015", "0.002"]),
        ("bpm_span", "sweep", ["acc1"], SBP, ["8", "12", "24", "32"]),
        ("multiple_search_half_width", "sweep", ["acc1"], SBP, ["0.25", "0.375", "0.75", "1.0"]),
    ],
    "G3": [
        ("prior_bpm", "sweep", ["acc1"], SBP, ["100", "120", "160", "180"]),
        ("feel_fast", "sweep", ["acc1"], SBP, ["2.9", "4.35", "8.7", "11.6"]),
        ("fast_below", "sweep", ["acc1"], SBP, ["54", "81", "162", "216"]),
    ],
    "G7": [
        ("beat_tightness", "sweep", ["beat_f"], SBP, ["50", "75", "150", "200"]),
        ("skipped_beat", "sweep", ["beat_f"], SBP, ["1.25", "1.375", "1.75", "2"]),
        ("half_beat_span", "sweep", ["beat_f"], SBP, ["8", "12", "24", "32"]),
        ("half_beat_min", "sweep", ["beat_f"], SBP, ["4", "6", "12", "16"]),
        ("near_frames", "sweep", ["beat_f"], SBP, ["1", "2", "4", "6"]),
        ("beat_tail", "sweep", ["beat_f"], SBP, ["1", "1.5", "3", "4"]),
    ],
    "G8": [
        ("clarity_from_range", "grid", ["ece_oof5"], SBP,
         {"clarity_from": ["0.05", "0.075", "0.15", "0.2"], "clarity_range": ["0.125", "0.1875", "0.375", "0.5"]}),
        ("clarity_peak_half_width", "sweep", ["ece_oof5"], SBP, ["1", "3", "4", "5"]),
    ],
    "G9": [
        ("pulse_percentile", "sweep", ["youden_usable_grid"], G9C, ["50", "62.5", "87.5", "95"]),
        ("min_pulse", "sweep", ["youden_usable_grid"], G9C, ["0.95"]),
    ],
    "G10": [
        ("meters", "sweep", ["down_f", "meter_acc"], SBP, ["4:1:3:0.4", "4:1:3:0.6", "4:1:3:1", "4:1:3:1.2"]),
        ("meter_min_beats", "sweep", ["down_f", "meter_acc"], SBP, ["8", "12", "24", "32"]),
    ],
    "G11": [
        ("meter_margin", "sweep", ["meter_ece"], SBP, ["0.3", "0.45", "0.9", "1.2"]),
    ],
}
# the inline literals are swept under their `chart_analyzer::sweep` names
INLINE = {"tempo_lag_window", "multiple_search_half_width", "clarity_peak_half_width", "beat_tail"}
# field name of a sweep factor when it differs from the factor name (none today)


def load_state():
    try:
        return json.load(open(STATE))
    except Exception:
        return {"sets": []}


def sh(cmd, log=None, check=True):
    t = time.time()
    r = subprocess.run(["bash", "-c", cmd], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    if log:
        open(log, "w").write(r.stdout)
    if check and r.returncode != 0:
        print(r.stdout[-3000:])
        raise SystemExit(f"FAILED rc={r.returncode}: {cmd[:200]}")
    return r


def setflags(sets):
    return " ".join(f"--set {shlex.quote(s)}" for s in sets)


def make_cur(g):
    st = load_state()
    out = f"{R}/{g}/cur"
    if os.path.exists(out + "/tracks.jsonl") and json.load(open(out + "/summary.json"))["run"]["set"] == st["sets"]:
        return out
    sh(f"rm -rf {out}; mkdir -p {R}/{g}")
    sh(f"nice -n 5 {EVAL} --out {out} {RUNFLAGS} {setflags(st['sets'])}", log=f"{R}/{g}.cur.log")
    return out


def do_sweeps(g, only=None):
    st = load_state()
    for name, kind, objs, cons, vals in GROUPS[g]:
        if only and name not in only:
            continue
        out = f"{R}/{g}/{name}"
        if os.path.exists(out + "/DONE"):
            continue
        sh(f"rm -rf {out}; mkdir -p {out}")
        if kind == "sweep":
            arg = f"--sweep {name}={','.join(vals)}"
        else:
            arg = " ".join(f"--grid {k}={','.join(v)}" for k, v in vals.items())
        sh(f"nice -n 5 {EVAL} --out {out} {RUNFLAGS} {setflags(st['sets'])} {arg}", log=f"{out}.log")
        open(out + "/DONE", "w").write("ok")


def do_select(g, only=None):
    cur = f"{R}/{g}/cur"
    for name, kind, objs, cons, vals in GROUPS[g]:
        if only and name not in only:
            continue
        out = f"{R}/{g}/{name}"
        runs = sorted(d for d in os.listdir(out) if os.path.isdir(f"{out}/{d}") and os.path.exists(f"{out}/{d}/tracks.jsonl"))
        # keep the pre-registered order of the points
        runs = [f"{out}/{d}" for d in runs]
        for obj in objs:
            cflags = " ".join(f"--constraint {c}" for c in cons)
            tag = f"{name}.{obj}"
            tdir = f"{R}/{g}/tables"
            os.makedirs(tdir, exist_ok=True)
            cmd = (f"{EVAL} select {BASE} {cur} {' '.join(runs)} --objective {obj} --param {name} "
                   f"--table-dir {tdir} {cflags} --plan-eval {PLAN} {SELFLAGS if g not in ('G10', 'G11') else SELFLAGS_PLAIN} --out {R}/{g}/{tag}.select.json")
            r = sh(cmd, log=f"{R}/{g}/{tag}.select.txt", check=False)
            summarise(g, tag, r.stdout)


def summarise(g, tag, text):
    keys = ("DECISION:", "Outcome by the nested protocol:", "Fold choices", "Response (", "TOST")
    print(f"== {g} {tag}")
    for line in text.splitlines():
        if line.startswith(keys):
            print("  ", line[:260])


def main():
    cmd, g = sys.argv[1], (sys.argv[2] if len(sys.argv) > 2 else None)
    only = sys.argv[3:] or None
    if cmd == "accept":
        st = load_state()
        st["sets"].append(g)
        json.dump(st, open(STATE, "w"), indent=1)
        return
    if cmd in ("run", "cur"):
        make_cur(g)
    if cmd == "run":
        do_sweeps(g, only)
    if cmd in ("run", "select"):
        do_select(g, only)


main()
