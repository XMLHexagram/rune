"""Wave C C2f: the grids, the scores and the decision of the section and phrase fit on the Slakh truth.

    c2f_fit.py grids --out DIR                  # the five grid files `c2f_sections grid` reads
    c2f_fit.py analyse --truth FILE --run G1=FILE.jsonl ... --out FILE.json [--boot B]

Needs numpy (the gate `c2fh` of `gates-c.sh` runs its `selftest` with WC_NUMPY_PY; it does not import this file otherwise). Everything is deterministic: the folds are the FNV-1a of
the group, the bootstrap is seeded. The rule (pre-registered in `P5-PARAMS.md#wc-c2f`):

- A cell's score on a track: group 1 (`loud_weight` x `compare_seconds` x `section_threshold`): the mean of
  the section boundary HR.5F and HR3F; groups 2 (`section_seconds` x `same_section`) and 5 (the smoothing,
  one factor): the mean of that and of the pairwise F of the section labels; group 3 (`phrase_kernel` x
  `phrase_radius` x `phrase_threshold`) and 4 (`phrase_unit`, one factor): the phrase boundary HR.5F.
  A track counts where the truth is scored for that metric (`c2f_truth.py`).
- OOF: 5 folds of whole groups; on each fold the cell with the best mean on the other four is scored on
  it. Its gain over the incumbent per track is resampled over whole groups (B = 2000, seed 20261217);
  `p = (1 + #{gain_b <= 0}) / (B + 1)`; Holm step-down over the five groups at alpha 0.025.
- MOVE (`D (fit: constructed proxy, Slakh texture)`) needs: the Holm rejection; the best cell is not the
  incumbent and is interior (no varied field at an end of its grid values); the OOF gain is positive on at
  least 4 of 5 folds; the best cell changes the score of at least 5 % of the tracks.
- PLATEAU (`D (plateau: constructed proxy, Slakh texture)`, value kept) needs: no MOVE; the incumbent is
  interior; the upper 97.5 % bound of the gain of the in-sample best cell over the incumbent is at most
  0.01 (the margin of `aux_compare.py`).
- Otherwise the row stays `none`.
"""

import argparse
import itertools
import json
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from c2_stats import fold_of, group_bootstrap  # noqa: E402

ALPHA = 0.025
BOOT = 2000
SEED = 20261217
MARGIN = 0.01
MIN_FOLDS = 4
MIN_RESPONSE = 0.05
FRAME = 0.5

# The grids: (group, [(field, [values])], incumbent value of each field), the smoothing as `smooth`.
GROUPS = {
    "G1": {
        "fields": [("loud_weight", [0.5, 1.0, 2.0, 3.0, 4.0]), ("compare_seconds", [5.0, 7.5, 10.0, 15.0, 20.0]), ("section_threshold", [0.1, 0.15, 0.2, 0.3, 0.4])],
        "score": "bnd",
    },
    "G2": {
        "fields": [("section_seconds", [4.0, 6.0, 8.0, 12.0, 16.0]), ("same_section", [0.5, 0.6, 0.75, 0.85, 0.95])],
        "score": "bnd+lab",
    },
    "G3": {
        "fields": [("phrase_kernel", [4, 6, 8, 12, 16]), ("phrase_radius", [3, 4, 6, 8, 12]), ("phrase_threshold", [0.15, 0.2, 0.3, 0.4, 0.5])],
        "score": "phr",
    },
    "G4": {"fields": [("phrase_unit", [0.1, 0.15, 0.25, 0.5, 1.0])], "score": "phr"},
    "G5": {"fields": [("smooth", [1, 2, 3])], "score": "bnd+lab"},
}
INCUMBENT = {
    "loud_weight": 2.0,
    "compare_seconds": 10.0,
    "section_threshold": 0.2,
    "section_seconds": 8.0,
    "same_section": 0.75,
    "phrase_kernel": 8,
    "phrase_radius": 6,
    "phrase_threshold": 0.3,
    "phrase_unit": 0.25,
    "smooth": 2,
}


def cells(group):
    spec = GROUPS[group]
    names = [f for f, _ in spec["fields"]]
    for combo in itertools.product(*[v for _, v in spec["fields"]]):
        yield dict(zip(names, combo))


def label_of(group, cell):
    return group + "|" + "|".join(f"{k}={v}" for k, v in cell.items())


def grid_file(group):
    pts = []
    for c in cells(group):
        sets = [f"{k}={v}" for k, v in c.items() if k != "smooth"]
        pts.append({"label": label_of(group, c), "sets": sets, "smooth": c.get("smooth", INCUMBENT["smooth"])})
    return {"points": pts}


# ---- the metrics

def match_count(est, ref, w):
    """The one-to-one matches of two sorted time lists within `w` seconds (greedy is optimal in 1-D)."""
    i = j = n = 0
    while i < len(est) and j < len(ref):
        d = est[i] - ref[j]
        if abs(d) <= w + 1e-9:
            n += 1
            i += 1
            j += 1
        elif d < 0:
            i += 1
        else:
            j += 1
    return n


def hit_f(est, ref, w):
    """F of the boundary hit rate (`mir_eval.segment.detection`, one-to-one)."""
    if not ref:
        return None
    if not est:
        return 0.0
    m = match_count(sorted(est), sorted(ref), w)
    p, r = m / len(est), m / len(ref)
    return 0.0 if m == 0 else 2 * p * r / (p + r)


def frame_labels(starts, labels, end):
    t = (np.arange(int(end / FRAME)) + 0.5) * FRAME
    idx = np.searchsorted(np.asarray(starts, float), t, side="right") - 1
    return np.asarray(labels)[np.clip(idx, 0, len(labels) - 1)]


def pair_f(ref, est):
    """The pairwise F of two frame labellings (Levy and Bello)."""
    def pairs(x):
        _, c = np.unique(x, return_counts=True)
        return float((c * (c - 1) // 2).sum())
    joint = ref.astype(np.int64) * 1000 + est.astype(np.int64)
    both, a, b = pairs(joint), pairs(ref), pairs(est)
    if a == 0 or b == 0 or both == 0:
        return 0.0
    p, r = both / b, both / a
    return 2 * p * r / (p + r)


def letters(label):
    return ord(label) - ord("A")


def metrics(truth, out):
    """`{bnd, lab, phr}` (and the two hit rates) of one track under one cell, `None` where the truth is not scored."""
    starts = [s[0] for s in out["s"]]
    est_b = starts[1:]
    m = {}
    if truth["scored_boundaries"]:
        f05, f3 = hit_f(est_b, truth["boundaries"], 0.5), hit_f(est_b, truth["boundaries"], 3.0)
        m["f05"], m["f3"], m["bnd"] = f05, f3, (f05 + f3) / 2
    if truth["scored_labels"]:
        seg = truth["segments"]
        end = seg[-1][1]
        ref = frame_labels([s[0] for s in seg], [s[2] for s in seg], end)
        est = frame_labels(starts, [letters(s[1]) for s in out["s"]], end)
        m["lab"] = pair_f(ref, est)
    if truth["scored_phrases"]:
        m["p05"] = hit_f(out["p"], truth["phrases"], 0.5)
        m["p3"] = hit_f(out["p"], truth["phrases"], 3.0)
        m["phr"] = m["p05"]
    return m


def score_of(kind, m):
    if kind == "bnd":
        return m.get("bnd")
    if kind == "phr":
        return m.get("phr")
    if "bnd" in m and "lab" in m:
        return (m["bnd"] + m["lab"]) / 2
    return None


# ---- the decision

def interior(cell, spec):
    for f, vals in spec["fields"]:
        if len(vals) >= 3 and cell[f] in (min(vals), max(vals)):
            return False
    return True


def analyse(group, truth_rows, runs_rows, B=BOOT):
    spec = GROUPS[group]
    cl = list(cells(group))
    labels = [label_of(group, c) for c in cl]
    inc = [i for i, c in enumerate(cl) if all(c[k] == INCUMBENT[k] for k in c)]
    assert len(inc) == 1, "the grid has the incumbent once"
    inc = inc[0]
    by_key = {r["key"]: r for r in truth_rows}
    keys, grp, S, M = [], [], [], []
    for r in runs_rows:
        t = by_key.get(r["key"])
        if t is None or any(l not in r["points"] for l in labels):
            continue
        ms = [metrics(t, r["points"][l]) for l in labels]
        sc = [score_of(spec["score"], m) for m in ms]
        if any(s is None for s in sc):
            continue
        keys.append(r["key"])
        grp.append(r["group"])
        S.append(sc)
        M.append(ms)
    S = np.asarray(S)
    n = len(keys)
    fold = np.array([fold_of(g) for g in grp])
    mean = S.mean(axis=0)
    best = int(np.argmax(mean))
    oof_cell = np.zeros(n, int)
    fold_gain, fold_cell = [], []
    for k in range(5):
        tr, te = fold != k, fold == k
        c = int(np.argmax(S[tr].mean(axis=0)))
        oof_cell[te] = c
        fold_cell.append(labels[c])
        fold_gain.append(float((S[te, c] - S[te, inc]).mean()) if te.any() else 0.0)
    d = S[np.arange(n), oof_cell] - S[:, inc]
    gain = float(d.mean())
    boots = np.array([d[idx].mean() for idx in group_bootstrap(grp, B, SEED)])
    p = float((1 + np.sum(boots <= 0)) / (B + 1))
    dbest = S[:, best] - S[:, inc]
    boots_best = np.array([dbest[idx].mean() for idx in group_bootstrap(grp, B, SEED)])
    response = float(np.mean(S[:, best] != S[:, inc]))

    def avg(key, col):
        v = [m[col].get(key) for m in M if m[col].get(key) is not None]
        return float(np.mean(v)) if v else None

    return {
        "group": group,
        "score": spec["score"],
        "tracks": n,
        "groups": len(set(grp)),
        "incumbent": labels[inc],
        "best": labels[best],
        "best_cell": cl[best],
        "incumbent_mean": float(mean[inc]),
        "best_mean": float(mean[best]),
        "best_is_incumbent": best == inc,
        "best_interior": interior(cl[best], spec),
        "incumbent_interior": interior(cl[inc], spec),
        "oof_gain": gain,
        "oof_ci95": [float(np.percentile(boots, 2.5)), float(np.percentile(boots, 97.5))],
        "p": p,
        "fold_gain": fold_gain,
        "fold_cell": fold_cell,
        "folds_positive": int(sum(g > 0 for g in fold_gain)),
        "best_gain": float(dbest.mean()),
        "best_gain_ci95": [float(np.percentile(boots_best, 2.5)), float(np.percentile(boots_best, 97.5))],
        "response": response,
        "cell_means": {l: float(m) for l, m in zip(labels, mean)},
        "at_incumbent": {k: avg(k, inc) for k in ("f05", "f3", "lab", "p05", "p3")},
        "at_best": {k: avg(k, best) for k in ("f05", "f3", "lab", "p05", "p3")},
        "seed": SEED,
        "boot": B,
    }


def decide(results):
    """Holm over the groups' `p`, then the rule; mutates and returns the results."""
    order = sorted(results, key=lambda r: r["p"])
    m = len(order)
    reject = True
    for k, r in enumerate(order):
        thr = ALPHA / (m - k)
        reject = reject and r["p"] <= thr
        r["holm_threshold"] = thr
        r["holm_reject"] = bool(reject)
    for r in results:
        move = (
            r["holm_reject"]
            and r["oof_gain"] > 0
            and not r["best_is_incumbent"]
            and r["best_interior"]
            and r["folds_positive"] >= MIN_FOLDS
            and r["response"] >= MIN_RESPONSE
        )
        plateau = (not move) and r["incumbent_interior"] and r["best_gain_ci95"][1] <= MARGIN
        r["outcome"] = "move" if move else "plateau" if plateau else "none"
    return results


def selftest():
    # match_count is the maximum one-to-one matching within the window
    assert match_count([1.0, 2.0, 3.0], [1.4, 2.4], 0.5) == 2
    assert match_count([1.0], [1.4, 0.8], 0.5) == 1
    assert hit_f([1.0, 5.0], [1.2, 9.0], 0.5) == 0.5
    assert hit_f([], [1.0], 0.5) == 0.0 and hit_f([1.0], [], 0.5) is None
    # pairwise F: the same labelling is 1, a one-label estimate against two halves is a partial score
    ref = np.array([0, 0, 1, 1])
    assert pair_f(ref, np.array([5, 5, 7, 7])) == 1.0
    assert abs(pair_f(ref, np.array([0, 0, 0, 0])) - 2 * (2 / 6) * 1 / (2 / 6 + 1)) < 1e-12
    # the grids hold the incumbent once, and interior means not at an end
    for g in GROUPS:
        assert sum(all(c[k] == INCUMBENT[k] for k in c) for c in cells(g)) == 1
    assert interior({"smooth": 2}, GROUPS["G5"]) and not interior({"smooth": 1}, GROUPS["G5"])
    # an artificial group where the third cell is better in every group of tracks is a MOVE
    rng = np.random.default_rng(1)
    truth, runs = [], []
    for i in range(60):
        truth.append({"key": f"t{i}", "scored_boundaries": True, "scored_labels": False, "scored_phrases": False, "boundaries": [10.0, 20.0], "segments": [], "phrases": []})
    spec = GROUPS["G1"]
    lab = [label_of("G1", c) for c in cells("G1")]
    inc_label = [l for l, c in zip(lab, cells("G1")) if all(c[k] == INCUMBENT[k] for k in c)][0]
    good = [l for l, c in zip(lab, cells("G1")) if c == {"loud_weight": 2.0, "compare_seconds": 10.0, "section_threshold": 0.3}][0]
    for i in range(60):
        pts = {}
        for l in lab:
            est = [10.0, 20.0] if l == good else ([10.0] if l == inc_label else [10.0, 17.0, 30.0])
            pts[l] = {"s": [[0.0, "A"]] + [[t, "B"] for t in est], "p": []}
        runs.append({"key": f"t{i}", "group": f"g{i % 30}", "points": pts})
    r = analyse("G1", truth, runs, B=200)
    assert r["best"] == good and r["best_interior"], r["best"]
    res = decide([r])
    assert res[0]["outcome"] == "move", res[0]
    del spec, rng
    print("selftest ok")


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd")
    g = sub.add_parser("grids")
    g.add_argument("--out", required=True)
    a_ = sub.add_parser("analyse")
    a_.add_argument("--truth", required=True)
    a_.add_argument("--run", action="append", default=[], help="G1=FILE.jsonl")
    a_.add_argument("--out", required=True)
    a_.add_argument("--boot", type=int, default=BOOT)
    sub.add_parser("selftest")
    a = ap.parse_args()
    if a.cmd == "selftest":
        return selftest()
    if a.cmd == "grids":
        Path(a.out).mkdir(parents=True, exist_ok=True)
        for grp in GROUPS:
            (Path(a.out) / f"{grp}.json").write_text(json.dumps(grid_file(grp), indent=1))
            print(grp, len(grid_file(grp)["points"]), "points")
        return
    if a.cmd == "analyse":
        lines = Path(a.truth).read_text().splitlines()
        head = json.loads(lines[0])
        truth = [json.loads(l) for l in lines[1:]]
        results = []
        for spec in a.run:
            grp, path = spec.split("=", 1)
            runs = [json.loads(l) for l in open(path)]
            results.append(analyse(grp, truth, runs, a.boot))
        decide(results)
        Path(a.out).write_text(json.dumps({"prereg": head, "results": results}, indent=1))
        for r in results:
            print(r["group"], r["outcome"], "inc", round(r["incumbent_mean"], 4), "best", r["best"], round(r["best_mean"], 4), "oof", round(r["oof_gain"], 4), "p", round(r["p"], 4), "folds", r["folds_positive"], "resp", round(r["response"], 3), "n", r["tracks"])
        return
    ap.print_help()


if __name__ == "__main__":
    main()
