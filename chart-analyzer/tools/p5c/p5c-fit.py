#!/Volumes/SSD2T2/tmp/viz-arch/venv/bin/python
"""G10: the grouped logistic fit of `downbeat_weights` (design 5.2), nested on the committed outer folds.

  p5c-fit.py check FEATDIR RUN              reproduce the meter of every track from the features and the
                                            incumbent weights (the fidelity check of the table)
  p5c-fit.py fit FEATDIR OUT.json           per outer fold k (fit without fold k) and on all eligible dev
                                            tracks: the logistic direction rescaled to the incumbent's L1
                                            norm, and the cosines with the all-dev fit

Features: the four z-scored beat columns of `back::meter_and_downbeats` (harmony change, kick, snare,
loudness rise) for every beat the analysis found, label = a truth downbeat within 70 ms. Only dev
tracks of the 5 committed folds are read (the corpus cell is not in the folds file).
"""
import glob, json, sys, os
import numpy as np

INC = np.array([1.0, 0.7, -0.7, 0.3])
METERS = [(4, 1.0), (3, 0.8)]
FOLDS = "/Volumes/SSD2T2/rune-losse-cache/wt-viz-arch/chart-analyzer/P5-FOLDS.json"


def load(featdir):
    out = {}
    for p in glob.glob(featdir + "/*.json"):
        d = json.load(open(p))
        out[d["audio"]] = d
    return out


def best_meter(F, w, meters=METERS):
    n = F.shape[1]
    res = []
    for m, prior in meters:
        for p in range(m):
            on = np.array([i % m == p for i in range(n)])
            score = sum((F[c][on].mean() - F[c][~on].mean()) * w[c] for c in range(4))
            res.append((score * prior, m, p))
    res.sort(reverse=True)
    return res


def check(featdir, run):
    feats = load(featdir)
    rows = {r["audio"]: r for r in map(json.loads, open(run + "/tracks.jsonl"))}
    bad = 0
    for a, d in feats.items():
        F = np.array(d["f"])
        r = best_meter(F, INC)
        if r[0][1] != d["meter"]:
            bad += 1
    print(f"tracks {len(feats)}, meter differs from the analysis' in {bad}")


def fit_logistic(X, y, l2=1e-3, iters=50):
    """IRLS on the 4 columns, no intercept column in the direction (an intercept is fitted and dropped)."""
    X1 = np.hstack([X, np.ones((len(X), 1))])
    w = np.zeros(5)
    for _ in range(iters):
        z = X1 @ w
        p = 1 / (1 + np.exp(-z))
        g = X1.T @ (p - y) + l2 * np.append(w[:4], 0)
        H = (X1.T * (p * (1 - p))) @ X1 + l2 * np.diag([1, 1, 1, 1, 0])
        step = np.linalg.solve(H, g)
        w -= step
        if np.abs(step).max() < 1e-9:
            break
    return w[:4]


def rescale(w):
    return w * (np.abs(INC).sum() / np.abs(w).sum())


def fit(featdir, out):
    feats = load(featdir)
    folds = json.load(open(FOLDS))["folds"]
    fold_of = {a: k for k, f in enumerate(folds) for a in f}
    rows = [(a, d) for a, d in feats.items() if a in fold_of and d["n_truth_downbeats"] > 0]
    def table(sel):
        X = np.vstack([np.array(d["f"]).T for a, d in sel])
        y = np.concatenate([np.array(d["y"]) for a, d in sel])
        return X, y
    res = {}
    X, y = table(rows)
    wall = rescale(fit_logistic(X, y))
    res["all"] = wall.tolist()
    res["n_tracks"] = len(rows)
    res["beats"] = int(len(y))
    res["positive_share"] = float(y.mean())
    res["folds"] = []
    for k in range(5):
        Xk, yk = table([(a, d) for a, d in rows if fold_of[a] != k])
        wk = rescale(fit_logistic(Xk, yk))
        cos = float(wk @ wall / (np.linalg.norm(wk) * np.linalg.norm(wall)))
        res["folds"].append({"w": wk.tolist(), "cos_all": cos})
    res["cos_inc_all"] = float(wall @ INC / (np.linalg.norm(wall) * np.linalg.norm(INC)))
    res["stable_folds"] = sum(f["cos_all"] >= 0.99 for f in res["folds"])
    json.dump(res, open(out, "w"), indent=1)
    print(json.dumps(res, indent=1))


if __name__ == "__main__":
    if sys.argv[1] == "check":
        check(sys.argv[2], sys.argv[3])
    else:
        fit(sys.argv[2], sys.argv[3])
