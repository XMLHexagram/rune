"""Wave C C2a: the nested out-of-fold read of the S2 calibration (delta fixed by the config).

    c2a_oof.py plan  --results R1.jsonl --table T.tsv --config NAME --taus JSON --out PLAN.json
    c2a_oof.py score --results R3.jsonl --plan PLAN.json --base-results R2.jsonl --base old_default [--boot B]

`plan`: for each of the 5 group folds (`fold_of`), fits the logistic calibration of every stream on the other
four folds' candidates and the pooled F* on their tracks, and writes the strength threshold F*/2 of the
fold (a config of `c2_onsets` with `taus` = the five fold thresholds per stream).
`score`: per track, the F-measure at the threshold of the fold the track's group is in (so no track is
scored with a threshold fitted on it), against the base config, with a group bootstrap interval.
"""

import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from c2_stats import fold_of, group_bootstrap, logistic_irls, percentile_ci  # noqa: E402
from c2a_s2 import STREAMS, pooled_f, read_results, read_table, stream_arrays  # noqa: E402


def plan(a):
    rows = read_results(a.results, {a.config})[a.config]
    ln, y, grp, ds, ks = read_table(a.table, a.config)
    folds_t = np.array([fold_of(g) for g in grp])
    out = {"streams": {}}
    for k, name in enumerate(STREAMS):
        g, d, nt, ne, tp = stream_arrays(rows, k)
        folds_r = np.array([fold_of(x) for x in g])
        thr = []
        for f in range(5):
            m = (ks == k) & (folds_t != f)
            X = np.column_stack([np.ones(m.sum()), ln[m]])
            b, _, _ = logistic_irls(X, y[m])
            tr = folds_r != f
            fs = pooled_f(ne[tr], tp[tr], nt[tr])
            fstar = float(fs.max())
            p = fstar / 2
            thr.append(math.exp((math.log(p / (1 - p)) - b[0]) / b[1]))
        out["streams"][name] = thr
    Path(a.out).write_text(json.dumps(out, indent=1))
    print(json.dumps(out))


def score(a):
    plan_ = json.loads(Path(a.plan).read_text())["streams"]
    new = read_results(a.results)
    base = read_results(a.base_results, {a.base})[a.base]
    cfg = next(iter(new))
    new = new[cfg]
    res = {}
    for k, name in enumerate(STREAMS):
        nb = {r["key"]: r for r in base if r["streams"][k] is not None}
        diffs, groups, sets, fn_all, fb_all = [], [], [], [], []
        for r in new:
            s = r["streams"][k]
            if s is None or r["key"] not in nb:
                continue
            fold = fold_of(r["group"])
            ne, tp = s[fold]
            fnew = 2 * tp / max(ne + r["n_truth"][k], 1)
            be, bt = nb[r["key"]]["streams"][k][0]
            fb = 2 * bt / max(be + r["n_truth"][k], 1)
            diffs.append(fnew - fb)
            groups.append(r["group"])
            sets.append(r["dataset"])
            fn_all.append(fnew)
            fb_all.append(fb)
        diffs = np.array(diffs)
        boots = [diffs[i].mean() for i in group_bootstrap(groups, a.boot)]
        sets = np.array(sets)
        res[name] = {
            "n": len(diffs), "base_f": float(np.mean(fb_all)), "oof_f": float(np.mean(fn_all)),
            "diff": float(diffs.mean()), "ci": percentile_ci(boots),
            "by_dataset": {s: {"n": int((sets == s).sum()), "diff": float(diffs[sets == s].mean())} for s in sorted(set(sets))},
        }
    print(json.dumps(res, indent=1))
    Path(a.out).write_text(json.dumps(res, indent=1))


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("plan")
    p.add_argument("--results", required=True)
    p.add_argument("--table", required=True)
    p.add_argument("--config", required=True)
    p.add_argument("--out", required=True)
    s = sub.add_parser("score")
    s.add_argument("--results", required=True)
    s.add_argument("--plan", required=True)
    s.add_argument("--base-results", required=True)
    s.add_argument("--base", required=True)
    s.add_argument("--boot", type=int, default=2000)
    s.add_argument("--out", required=True)
    a = ap.parse_args()
    plan(a) if a.cmd == "plan" else score(a)


if __name__ == "__main__":
    main()
