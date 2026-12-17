"""Wave C C2a (S2): reads of the `c2_onsets` results.

    c2a_s2.py calib   --results R.jsonl --table T.tsv --config NAME [--boot B] --out FILE.json
    c2a_s2.py compare --results R.jsonl --base CFG --new CFG [--taus-index J | --fold-taus] --out FILE.json

`calib`: per stream the logistic calibration of the candidate peaks of config NAME
(P(match) = sigmoid(a + b ln(strength / median))), its group bootstrap interval, the pooled
F-measure over the strength thresholds the run swept, the F-optimal threshold F* and the Lipton,
Elkan and Naryanaswamy (2014) threshold F*/2 on the calibrated probability, expressed as a strength.

`compare`: the per-track F-measure of two configs (one operating point each) with a group bootstrap
of the mean difference per stream and dataset.
"""

import argparse
import json
import math
import sys
from collections import defaultdict
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from c2_stats import fold_of, group_bootstrap, logistic_irls, percentile_ci, sigmoid  # noqa: E402

STREAMS = ["low", "mid", "high", "harmonic"]


def read_results(path, configs=None):
    out = defaultdict(list)
    for line in open(path):
        r = json.loads(line)
        if configs is None or r["config"] in configs:
            out[r["config"]].append(r)
    return out


def read_table(path, config):
    ln, y, grp, ds, k = [], [], [], [], []
    for line in open(path):
        f = line.rstrip("\n").split("\t")
        if f[0] != config:
            continue
        ds.append(f[2])
        grp.append(f[3])
        k.append(int(f[4]))
        ln.append(float(f[5]))
        y.append(int(f[6]))
    return np.array(ln), np.array(y), np.array(grp), np.array(ds), np.array(k)


def stream_arrays(rows, k):
    """(groups, datasets, n_truth, est[(track, tau)], tp[(track, tau)]) of the tracks that have truth for stream k."""
    g, d, nt, ne, tp = [], [], [], [], []
    for r in rows:
        s = r["streams"][k]
        if s is None:
            continue
        g.append(r["group"])
        d.append(r["dataset"])
        nt.append(r["n_truth"][k])
        ne.append([x[0] for x in s])
        tp.append([x[1] for x in s])
    return np.array(g), np.array(d), np.array(nt), np.array(ne), np.array(tp)


def pooled_f(ne, tp, nt):
    return 2 * tp.sum(0) / np.maximum(ne.sum(0) + nt.sum(), 1)


def calib(a):
    rows = read_results(a.results, {a.config})[a.config]
    ln, y, grp, ds, ks = read_table(a.table, a.config)
    taus = json.loads(a.taus) if a.taus else None
    res = {}
    for k, name in enumerate(STREAMS):
        m = ks == k
        if m.sum() < 50:
            continue
        X = np.column_stack([np.ones(m.sum()), ln[m]])
        b, ok, ll = logistic_irls(X, y[m])
        boots = []
        if a.boot:
            for idx in group_bootstrap(grp[m], a.boot):
                bb, _, _ = logistic_irls(X[idx], y[m][idx], iters=30)
                boots.append(bb)
            boots = np.array(boots)
        g, d, nt, ne, tp = stream_arrays(rows, k)
        f = pooled_f(ne, tp, nt)
        j = int(np.argmax(f))
        fstar = float(f[j])
        floor_p = fstar / 2
        x_floor = math.exp((math.log(floor_p / (1 - floor_p)) - b[0]) / b[1]) if b[1] > 0 else None
        res[name] = {
            "n_candidates": int(m.sum()), "match_rate": float(y[m].mean()),
            "a": float(b[0]), "b": float(b[1]), "converged": ok,
            "ci_a": percentile_ci(boots[:, 0]) if a.boot else None,
            "ci_b": percentile_ci(boots[:, 1]) if a.boot else None,
            "f_star": fstar, "tau_star": taus[j] if taus else j, "floor_p": floor_p, "x_floor": x_floor,
            "n_tracks": int(len(g)),
            "pooled_f_by_tau": f.tolist(),
        }
    Path(a.out).write_text(json.dumps(res, indent=1))
    for name, r in res.items():
        print(name, {k: (round(v, 4) if isinstance(v, float) else v) for k, v in r.items() if k != "pooled_f_by_tau"})


def per_track_f(ne, tp, nt, j):
    return 2 * tp[:, j] / np.maximum(ne[:, j] + nt, 1)


def compare(a):
    rows = read_results(a.results, {a.base, a.new})
    res = {}
    for k, name in enumerate(STREAMS):
        gb, db, ntb, neb, tpb = stream_arrays(rows[a.base], k)
        gn, dn, ntn, nen, tpn = stream_arrays(rows[a.new], k)
        if len(gb) == 0:
            continue
        # the two configs list the same tracks in the same order (one writer per track)
        order_b, order_n = np.argsort([r["key"] for r in rows[a.base] if r["streams"][k] is not None]), np.argsort([r["key"] for r in rows[a.new] if r["streams"][k] is not None])
        fb = per_track_f(neb[order_b], tpb[order_b], ntb[order_b], a.base_index)
        fn = per_track_f(nen[order_n], tpn[order_n], ntn[order_n], a.new_index)
        g, d = gb[order_b], db[order_b]
        diff = fn - fb
        boots = [diff[idx].mean() for idx in group_bootstrap(g, a.boot)]
        res[name] = {"n": int(len(diff)), "base_f": float(fb.mean()), "new_f": float(fn.mean()),
                     "diff": float(diff.mean()), "ci": percentile_ci(boots, 2.5, 97.5),
                     "lower_one_sided_95": float(np.percentile(boots, 5)),
                     "by_dataset": {n: {"n": int((d == n).sum()), "base_f": float(fb[d == n].mean()), "new_f": float(fn[d == n].mean())} for n in sorted(set(d))}}
    Path(a.out).write_text(json.dumps(res, indent=1))
    print(json.dumps(res, indent=1))


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("calib")
    c.add_argument("--results", required=True)
    c.add_argument("--table", required=True)
    c.add_argument("--config", required=True)
    c.add_argument("--boot", type=int, default=0)
    c.add_argument("--taus", default=None, help="JSON list of the thresholds the run swept")
    c.add_argument("--out", required=True)
    p = sub.add_parser("compare")
    p.add_argument("--results", required=True)
    p.add_argument("--base", required=True)
    p.add_argument("--new", required=True)
    p.add_argument("--base-index", type=int, default=0)
    p.add_argument("--new-index", type=int, default=0)
    p.add_argument("--boot", type=int, default=2000)
    p.add_argument("--out", required=True)
    a = ap.parse_args()
    calib(a) if a.cmd == "calib" else compare(a)


if __name__ == "__main__":
    main()
