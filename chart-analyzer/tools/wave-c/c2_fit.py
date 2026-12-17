"""Wave C C2b/C2c: the fits on the tables `--c2-dump` wrote (S3 pulse, S4 meter, S6 octave, beat strength).

    c2_fit.py pulse|meter|octave|strength --dump DIR [--dump DIR ...] --out FILE.json [--boot B]

Needs numpy. Every dump folder is one corpus (`aux-dev`, or the 864 `dev`); the fit pools them and
reports the coefficient, its group bootstrap interval and the 5-fold group out-of-fold score against
the rule it replaces. Nothing here reads a frozen split: the folders are what the guarded runs wrote.
"""

import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from c2_stats import (  # noqa: E402
    cond_logit,
    fold_of,
    group_bootstrap,
    logistic_irls,
    percentile_ci,
    sigmoid,
)


def load(dumps):
    docs = []
    for d in dumps:
        for p in sorted(Path(d).glob("*.json")):
            docs.append(json.loads(p.read_text()))
    return docs


def logloss(p, y):
    p = np.clip(p, 1e-6, 1 - 1e-6)
    return float(-np.mean(y * np.log(p) + (1 - y) * np.log(1 - p)))


def brier(p, y):
    return float(np.mean((p - y) ** 2))


def oof_logistic(X, y, groups, ridge=0.0):
    folds = np.array([fold_of(g) for g in groups])
    p = np.zeros(len(y))
    for f in range(5):
        tr, te = folds != f, folds == f
        b, _, _ = logistic_irls(X[tr], y[tr], ridge=ridge)
        p[te] = sigmoid(X[te] @ b)
    return p


def boot_coefs(X, y, groups, B, ridge=0.0):
    out = []
    for idx in group_bootstrap(groups, B):
        b, _, _ = logistic_irls(X[idx], y[idx], ridge=ridge)
        out.append(b)
    out = np.array(out)
    return [percentile_ci(out[:, j]) for j in range(out.shape[1])]


# ---- S3: P(window grid ok | clarity) -------------------------------------------------------------

def pulse(docs, boot):
    rows = [(d["dataset"], d["group"], w["clarity"], w["ok"]) for d in docs for w in d["pulse"] if w["ok"] is not None]
    ds = np.array([r[0] for r in rows])
    g = np.array([r[1] for r in rows])
    c = np.array([r[2] for r in rows])
    y = np.array([r[3] for r in rows])
    X = np.column_stack([np.ones(len(c)), c])
    b, ok, ll = logistic_irls(X, y)
    ci = boot_coefs(X, y, g, boot)
    p_oof = oof_logistic(X, y, g)
    old = np.clip((c - 0.1) / 0.25, 0, 1)
    res = {
        "n_windows": len(y), "n_tracks": len(docs), "base_rate": float(y.mean()),
        "a": float(b[0]), "b": float(b[1]), "converged": ok, "ci_a": ci[0], "ci_b": ci[1],
        "clarity_from": float(-b[0] / b[1]), "clarity_range": float(1 / b[1]),
        "oof_logloss": logloss(p_oof, y), "oof_brier": brier(p_oof, y),
        "old_brier": brier(old, y), "old_logloss": logloss(old, y),
        "by_dataset": {},
    }
    for name in sorted(set(ds)):
        m = ds == name
        res["by_dataset"][name] = {
            "n": int(m.sum()), "base_rate": float(y[m].mean()),
            "oof_brier": brier(p_oof[m], y[m]), "old_brier": brier(old[m], y[m]),
        }
    return res


# ---- S4: the conditional logit over (meter, phase) -----------------------------------------------

METERS = (3, 4)


def candidates(feats):
    f = np.array(feats)  # (4, n)
    n = f.shape[1]
    out, labels = [], []
    for m in METERS:
        for p in range(m):
            on = (np.arange(n) % m) == p
            if on.all() or (~on).all():
                return None, None
            out.append(np.concatenate([f[:, on].mean(1) - f[:, ~on].mean(1), [1.0 if m == 3 else 0.0]]))
            labels.append((m, p))
    return np.array(out), labels


def truth_phase(y, m):
    n = len(y)
    best = None
    for p in range(m):
        pred = ((np.arange(n) % m) == p).astype(float)
        acc = float(np.mean(pred == np.array(y)))
        if best is None or acc > best[1]:
            best = (p, acc)
    return best


OLD_W = np.array([1.0, 0.7, -0.7, 0.3])
OLD_PRIOR = {4: 1.0, 3: 0.8}


def old_rule(d, labels):
    scores = [(float(d[i, :4] @ OLD_W) * OLD_PRIOR[m], m, p) for i, (m, p) in enumerate(labels)]
    scores.sort(reverse=True)
    top = scores[0]
    rival = next((s for s in scores[1:] if (s[1], s[2]) != (top[1], top[2])), top)
    return top[1], top[2], float(np.clip((top[0] - rival[0]) / 0.6, 0, 1))


PRIOR_LN = math.log(0.8)  # the retained prior of the 3/4 meter against 4/4 (`Params::meters`)


def meter_fixed_prior(cases, D, T, groups, folds, boot):
    """The four coefficients with the prior of `Params::meters` kept (ln 0.8 an offset): what the
    chart ships. The confidence is the joint posterior P(top) of the chosen (meter, phase)."""
    X = [d[:, :4] for d in D]
    off = [d[:, 4] * PRIOR_LN for d in D]
    th, ok, ll = cond_logit(X, T, offsets=off)
    idx_all = list(range(len(cases)))

    def fit(idx):
        return cond_logit([X[i] for i in idx], [T[i] for i in idx], offsets=[off[i] for i in idx], iters=40)[0]

    def read(i, th_):
        s = X[i] @ th_ + off[i]
        pr = np.exp(s - s.max())
        pr /= pr.sum()
        top = int(np.argmax(pr))
        labels = cases[i][2]
        m = labels[top][0]
        marg = sum(pr[j] for j, (mm, _) in enumerate(labels) if mm == m)
        return top, m, marg, float(pr[top])

    ths = {f: fit([i for i in idx_all if folds[i] != f]) for f in range(5)}
    rm = rp = 0
    brier, brier_phase, brier_marg, low = [], [], [], 0
    for i in idx_all:
        top, m, marg, ptop = read(i, ths[folds[i]])
        labels = cases[i][2]
        ok_m = float(m == labels[T[i]][0])
        rm += ok_m
        rp += top == T[i]
        brier.append((ptop - ok_m) ** 2)
        brier_phase.append((ptop - float(top == T[i])) ** 2)
        brier_marg.append((marg - ok_m) ** 2)
        low += ptop < 0.5
    boots = np.array([fit(idx) for idx in group_bootstrap(groups, boot)])
    n = len(cases)
    return {
        "theta": th.tolist(), "ln_prior_3_over_4": PRIOR_LN, "converged": ok, "loglik": ll,
        "ci": [percentile_ci(boots[:, j]) for j in range(4)],
        "oof_meter_acc": rm / n, "oof_meter_phase_acc": rp / n, "oof_brier_meter_confidence": float(np.mean(brier)),
        "oof_brier_meter_phase_confidence": float(np.mean(brier_phase)),
        "oof_brier_marginal_reference": float(np.mean(brier_marg)),
        "share_below_half": low / n,
    }


def meter(docs, boot, min_beats=9):
    cases = []
    for d in docs:
        mt = d["truth"]["meter"]
        mm = d["meter"]
        if mt not in METERS or not mm or len(mm["t"]) < min_beats or mm["n_truth_downbeats"] < 2:
            continue
        cand, labels = candidates(mm["f"])
        if cand is None:
            continue
        p, acc = truth_phase(mm["y"], mt)
        if acc < 0.75:
            continue
        cases.append((d, cand, labels, labels.index((mt, p))))
    D = [c[1] for c in cases]
    T = [c[3] for c in cases]
    groups = np.array([c[0]["group"] for c in cases])
    th, ok, ll = cond_logit(D, T)
    folds = np.array([fold_of(g) for g in groups])

    def score(th_, idx):
        right_m = right_p = 0
        pr_true = []
        for i in idx:
            s = D[i] @ th_
            pr = np.exp(s - s.max())
            pr /= pr.sum()
            top = int(np.argmax(pr))
            right_m += cases[i][2][top][0] == cases[i][2][T[i]][0]
            right_p += top == T[i]
            pr_true.append(pr[T[i]])
        return right_m / len(idx), right_p / len(idx), -float(np.mean(np.log(np.maximum(pr_true, 1e-9))))

    # out of fold
    oof_idx = {}
    ths = {}
    for f in range(5):
        tr = [i for i in range(len(cases)) if folds[i] != f]
        ths[f], _, _ = cond_logit([D[i] for i in tr], [T[i] for i in tr])
    right_m = right_p = 0
    nll = []
    brier_m = []
    brier_old = []
    right_old_m = right_old_p = 0
    for i in range(len(cases)):
        s = D[i] @ ths[folds[i]]
        pr = np.exp(s - s.max())
        pr /= pr.sum()
        top = int(np.argmax(pr))
        labels = cases[i][2]
        right_m += labels[top][0] == labels[T[i]][0]
        right_p += top == T[i]
        nll.append(-math.log(max(pr[T[i]], 1e-9)))
        ok_meter = float(labels[top][0] == labels[T[i]][0])
        brier_m.append((pr[top] - ok_meter) ** 2)
        mo, po, co = old_rule(D[i], labels)
        right_old_m += mo == labels[T[i]][0]
        right_old_p += (mo, po) == labels[T[i]]
        brier_old.append((co - float(mo == labels[T[i]][0])) ** 2)
    n = len(cases)
    boots = []
    for idx in group_bootstrap(groups, boot):
        t_, _, _ = cond_logit([D[i] for i in idx], [T[i] for i in idx], iters=40)
        boots.append(t_)
    boots = np.array(boots)
    fixed = meter_fixed_prior(cases, D, T, groups, folds, boot)
    return {
        "fixed_prior": fixed,
        "n_tracks": n, "theta": th.tolist(), "converged": ok, "loglik": ll,
        "ci": [percentile_ci(boots[:, j]) for j in range(boots.shape[1])],
        "ln_pi3_over_pi4": float(th[4]),
        "oof_meter_acc": right_m / n, "oof_meter_phase_acc": right_p / n, "oof_nll": float(np.mean(nll)),
        "oof_brier_meter_confidence": float(np.mean(brier_m)),
        "old_meter_acc": right_old_m / n, "old_meter_phase_acc": right_old_p / n,
        "old_brier_confidence": float(np.mean(brier_old)),
        "by_dataset": {
            name: {"n": sum(1 for c in cases if c[0]["dataset"] == name)}
            for name in sorted({c[0]["dataset"] for c in cases})
        },
    }


# ---- S6: P(fast octave | feel, log2 bpm) ---------------------------------------------------------

def octave(docs, boot):
    rows = []
    for d in docs:
        o, bpm = d["octave"], d["truth"]["bpm"]
        if not o or not bpm:
            continue
        exists = o["fired"] or o["fast_valid"]
        b = o["bpm_prior"]
        if not exists:
            continue
        if abs(b / bpm - 1) <= 0.04:
            y = 0
        elif abs(2 * b / bpm - 1) <= 0.04:
            y = 1
        else:
            continue
        rows.append((d["dataset"], d["group"], o["feel"], math.log2(b), y))
    ds = np.array([r[0] for r in rows])
    g = np.array([r[1] for r in rows])
    X = np.column_stack([np.ones(len(rows)), [r[2] for r in rows], [r[3] for r in rows]])
    y = np.array([r[4] for r in rows], float)
    b, ok, ll = logistic_irls(X, y)
    ci = boot_coefs(X, y, g, boot)
    p_oof = oof_logistic(X, y, g)
    old = ((X[:, 1] >= 5.8) & (2 ** X[:, 2] < 108.0)).astype(float)
    return {
        "n": len(y), "n_fast": int(y.sum()), "c0": float(b[0]), "c1_feel": float(b[1]), "c2_log2bpm": float(b[2]),
        "ci": ci, "converged": ok,
        "oof_acc": float(np.mean((p_oof >= 0.5) == (y == 1))), "old_acc": float(np.mean(old == y)),
        "oof_logloss": logloss(p_oof, y), "baseline_logloss": logloss(np.full(len(y), y.mean()), y),
        "by_dataset": {n: {"n": int((ds == n).sum()), "fast": int(y[ds == n].sum())} for n in sorted(set(ds))},
    }


# ---- beat strength: P(sound within 50 ms of the beat | onset strength at it) ---------------------

def strength(docs, boot):
    rows = [(d["group"], s[0], s[1]) for d in docs for s in d["strength"] if s[0] > 0]
    g = np.array([r[0] for r in rows])
    x = np.array([r[1] for r in rows])
    y = np.array([r[2] for r in rows])
    X = np.column_stack([np.ones(len(x)), np.log(x)])
    b, ok, ll = logistic_irls(X, y)
    ci = boot_coefs(X, y, g, boot)
    p_oof = oof_logistic(X, y, g)
    old = np.minimum(x / 3.0, 1.0)
    return {
        "n_beats": len(y), "base_rate": float(y.mean()), "a": float(b[0]), "b_slope": float(b[1]),
        "x_half": float(math.exp(-b[0] / b[1])), "ci": ci, "converged": ok,
        "oof_brier": brier(p_oof, y), "old_brier": brier(old, y),
        "oof_logloss": logloss(p_oof, y), "old_logloss": logloss(old, y),
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("what", choices=["pulse", "meter", "octave", "strength"])
    ap.add_argument("--dump", action="append", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--boot", type=int, default=2000)
    a = ap.parse_args()
    docs = load(a.dump)
    res = {"pulse": pulse, "meter": meter, "octave": octave, "strength": strength}[a.what](docs, a.boot)
    Path(a.out).write_text(json.dumps(res, indent=1))
    print(json.dumps(res, indent=1))


if __name__ == "__main__":
    main()
