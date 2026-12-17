"""Wave C C2: the small convex fits and the group-wise resampling the calibrations use.

Needs numpy (a venv python; the gates do not import this file). Every function is deterministic:
the folds come from a hash of the group, the bootstrap from a seeded generator.

    logistic_irls     IRLS for a logistic model, optional ridge (Firth-like safeguard of a separable set)
    cond_logit        the conditional logit over a few candidates per case, Newton, strictly convex
    ols               ordinary least squares
    fold_of           the fold (0..k-1) of a group, FNV-1a of its name
    group_bootstrap   index resamples over whole groups
"""

import numpy as np


def fnv1a(text):
    h = 0xCBF29CE484222325
    for b in text.encode():
        h ^= b
        h = (h * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def fold_of(group, k=5):
    return fnv1a(group) % k


def sigmoid(z):
    return 1.0 / (1.0 + np.exp(-np.clip(z, -35, 35)))


def logistic_irls(X, y, ridge=0.0, iters=60, tol=1e-10, w=None):
    """Maximum likelihood of P(y=1) = sigmoid(X b). X includes the intercept column. `ridge` adds
    ridge/2 |b|^2 to the negative log likelihood (not on the first column). Returns (b, ok, loglik)."""
    X = np.asarray(X, float)
    y = np.asarray(y, float)
    w = np.ones(len(y)) if w is None else np.asarray(w, float)
    n, p = X.shape
    b = np.zeros(p)
    pen = np.full(p, ridge)
    pen[0] = 0.0
    ok = False
    for _ in range(iters):
        mu = sigmoid(X @ b)
        g = X.T @ (w * (y - mu)) - pen * b
        s = np.maximum(w * mu * (1 - mu), 1e-12)
        H = (X * s[:, None]).T @ X + np.diag(pen)
        step = np.linalg.solve(H + 1e-12 * np.eye(p), g)
        b = b + step
        if np.max(np.abs(step)) < tol:
            ok = True
            break
    mu = sigmoid(X @ b)
    ll = float(np.sum(w * (y * np.log(np.maximum(mu, 1e-300)) + (1 - y) * np.log(np.maximum(1 - mu, 1e-300)))))
    return b, ok, ll


def cond_logit(D, truth, iters=100, tol=1e-10, ridge=0.0, weights=None, offsets=None):
    """Conditional logit. D is a list over cases of an array (candidates, features); `truth` the index
    of the true candidate of each case. Maximises sum log softmax(D theta)[truth]. Returns
    (theta, ok, loglik)."""
    p = D[0].shape[1]
    th = np.zeros(p)
    ok = False
    wt = np.ones(len(D)) if weights is None else np.asarray(weights, float)
    off = [0.0] * len(D) if offsets is None else offsets
    for _ in range(iters):
        g = -ridge * th
        H = ridge * np.eye(p)
        for d, t, w, o in zip(D, truth, wt, off):
            s = d @ th + o
            s = s - s.max()
            pr = np.exp(s)
            pr /= pr.sum()
            mean = pr @ d
            g += w * (d[t] - mean)
            c = (d * pr[:, None]).T @ d - np.outer(mean, mean)
            H += w * c
        step = np.linalg.solve(H + 1e-12 * np.eye(p), g)
        th = th + step
        if np.max(np.abs(step)) < tol:
            ok = True
            break
    ll = 0.0
    for d, t, w, o in zip(D, truth, wt, off):
        s = d @ th + o
        m = s.max()
        ll += float(w * (s[t] - m - np.log(np.exp(s - m).sum())))
    return th, ok, ll


def ols(X, y):
    X = np.asarray(X, float)
    b, *_ = np.linalg.lstsq(X, np.asarray(y, float), rcond=None)
    return b


def group_bootstrap(groups, B, seed=20261217):
    """B resamples of row indices, drawing whole groups with replacement."""
    groups = np.asarray(groups)
    names, inv = np.unique(groups, return_inverse=True)
    rows = [np.flatnonzero(inv == i) for i in range(len(names))]
    rng = np.random.default_rng(seed)
    for _ in range(B):
        pick = rng.integers(0, len(names), len(names))
        yield np.concatenate([rows[i] for i in pick])


def percentile_ci(values, lo=2.5, hi=97.5):
    v = np.asarray(values)
    return float(np.percentile(v, lo)), float(np.percentile(v, hi))


def _selftest():
    rng = np.random.default_rng(1)
    X = np.column_stack([np.ones(5000), rng.normal(size=5000)])
    y = (rng.random(5000) < sigmoid(X @ np.array([0.5, 1.5]))).astype(float)
    b, ok, _ = logistic_irls(X, y)
    assert ok and abs(b[0] - 0.5) < 0.15 and abs(b[1] - 1.5) < 0.2, b
    # separable data: the ridge keeps it finite
    Xs = np.column_stack([np.ones(40), np.linspace(-1, 1, 40)])
    ys = (Xs[:, 1] > 0).astype(float)
    b, ok, _ = logistic_irls(Xs, ys, ridge=1.0)
    assert np.all(np.isfinite(b))
    th = np.array([1.0, -0.5, 0.25])
    D, T = [], []
    for _ in range(2000):
        d = rng.normal(size=(5, 3))
        pr = np.exp(d @ th)
        pr /= pr.sum()
        D.append(d)
        T.append(int(rng.choice(5, p=pr)))
    est, ok, _ = cond_logit(D, T)
    assert ok and np.max(np.abs(est - th)) < 0.15, est
    assert fold_of("a") == fold_of("a") and 0 <= fold_of("zz") < 5
    idx = next(group_bootstrap(["a", "a", "b", "c"], 1))
    assert len(idx) >= 2
    print("selftest ok")


if __name__ == "__main__":
    _selftest()
