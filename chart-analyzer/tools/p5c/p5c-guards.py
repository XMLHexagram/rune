#!/Volumes/SSD2T2/tmp/viz-arch/venv/bin/python
"""Guards of Phase 5c that `eval select` does not compute (design 5.2). Dev rows only (the rows of the
runs name only dev tracks); no test file is opened.

  p5c-guards.py spearman CUR RUN       Spearman(feel, truth tempo): the difference RUN - CUR with a
                                       group-bootstrap 95 % interval (guard: lower bound > -0.01)
  p5c-guards.py flips CUR RUN          the tracks whose `slow_taken` differs (G11)
  p5c-guards.py cpu SETS_CUR SETS_RUN  back-end CPU of RUN over CUR, median of 3 interleaved runs
"""
import json, sys, subprocess, os, statistics
import numpy as np
from scipy.stats import spearmanr

D = "/Volumes/SSD2T2/rune-eval-data"
P = "/Volumes/SSD2T2/tmp/viz-arch/p5"


def rows(d):
    return {r["audio"]: r for r in map(json.loads, open(d + "/tracks.jsonl")) if "error" not in r}


def groups():
    s = json.load(open(D + "/split.json"))
    dev = {a for a, v in s["assignments"].items() if v == "dev"}
    g = s["groups"]
    return {a: g.get(a, a) for a in dev}


def spearman(cur, run):
    a, b, g = rows(cur), rows(run), groups()
    keys = [k for k in a if k in b and "feel" in a[k] and "feel" in b[k] and "truth_bpm" in a[k] and k in g]
    gl = sorted({g[k] for k in keys})
    idx = {x: [i for i, k in enumerate(keys) if g[k] == x] for x in gl}
    t = np.array([a[k]["truth_bpm"] for k in keys])
    fa = np.array([a[k]["feel"] for k in keys])
    fb = np.array([b[k]["feel"] for k in keys])
    rho = lambda f, ix: spearmanr(f[ix], t[ix])[0]
    allix = np.arange(len(keys))
    r0, r1 = rho(fa, allix), rho(fb, allix)
    rng = np.random.default_rng(0x5EED0005)
    diffs = []
    for _ in range(2000):
        pick = rng.integers(0, len(gl), len(gl))
        ix = np.concatenate([idx[gl[i]] for i in pick]).astype(int)
        diffs.append(rho(fb, ix) - rho(fa, ix))
    lo, hi = np.percentile(diffs, [2.5, 97.5])
    print(f"spearman n={len(keys)} cur={r0:.4f} run={r1:.4f} diff={r1-r0:+.4f} [{lo:+.4f}, {hi:+.4f}] guard(lo>-0.01)={'PASS' if lo > -0.01 else 'FAIL'}")
    return lo > -0.01


def flips(cur, run):
    a, b = rows(cur), rows(run)
    out = [(k, a[k].get("slow_taken"), b[k].get("slow_taken")) for k in a if k in b and a[k].get("slow_taken") != b[k].get("slow_taken")]
    print(f"slow_taken flips: {len(out)}")
    for k, x, y in out:
        print(f"  {os.path.basename(k)}: {x} -> {y}")


def cpu(sets_cur, sets_run, reps=3):
    sys.path.insert(0, P)
    import importlib.util
    spec = importlib.util.spec_from_file_location("p5c", P + "/p5c.py")
    # run eval directly (the driver module has side effects on import), flags from the same constants
    C = "/Users/hexagram/Projects/rune-losse/tools/chart"
    base = (f"--split dev --split-file {D}/split.json --manifest {D}/manifest.json --corpus {C} --dataset ballroom "
            f"--dataset gtzan --dataset asap --dataset smd --workers 4 --front-cache {P}/front-cache")
    def one(tag, sets):
        out = f"{P}/5c/cpu-{tag}"
        subprocess.run(["rm", "-rf", out])
        subprocess.run(["bash", "-c", f"{P}/bin/eval --out {out} {base} " + " ".join(f"--set {s}" for s in sets) + " > /dev/null 2>&1"], check=True)
        return sum(r.get("analysis_seconds", 0) for r in rows(out).values())
    ratios = []
    for i in range(reps):
        order = [("cur", sets_cur), ("run", sets_run)] if i % 2 == 0 else [("run", sets_run), ("cur", sets_cur)]
        t = {tag: one(tag, s) for tag, s in order}
        ratios.append(t["run"] / t["cur"])
        print(f"  rep {i}: cur {t['cur']:.1f} s, run {t['run']:.1f} s, ratio {ratios[-1]:.4f}")
    m = statistics.median(ratios)
    print(f"cpu ratio median {m:.4f} guard(<=1.02)={'PASS' if m <= 1.02 else 'FAIL'}")


if __name__ == "__main__":
    c = sys.argv[1]
    if c == "spearman":
        spearman(sys.argv[2], sys.argv[3])
    elif c == "flips":
        flips(sys.argv[2], sys.argv[3])
    elif c == "cpu":
        cpu(sys.argv[2].split(";") if sys.argv[2] else [], sys.argv[3].split(";") if sys.argv[3] else [])
