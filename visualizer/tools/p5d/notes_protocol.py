#!/usr/bin/env python3
"""Phase 5d, V3 and L4: the nested selection of the seven note constants (design 5.1, 5.3, 5.4).

The protocol is pre-registered in `visualizer/P5-PARAMS.md#v3` and `#l4`; this file is the
protocol as code and is committed before any candidate is run. It reads nothing but dev tracks:
`note_eval` refuses anything else (`--split dev`, the pinned split and manifest).

    notes_protocol.py run WORK     # run every configuration the protocol asks for, then judge
    notes_protocol.py judge WORK   # judge from the cache only (no configuration is run)
    notes_protocol.py selftest     # the judging rules on synthetic scores

Environment: P5_NOTE_EVAL (the `note_eval` built with `--features sweep-literals`), P5_EVAL_DATA,
P5_FOLDS (chart-analyzer/P5-FOLDS.json), P5_CHARTS (the dump of an `eval` run with no prior),
P5_PROCS (processes at once, default 3), P5_WORKERS (threads of each, default 2).
"""
import concurrent.futures
import hashlib
import itertools
import json
import os
import subprocess
import sys
import zlib

import numpy as np

# ---- Pre-registered constants ---------------------------------------------------------------
BOOT = 2000  # bootstrap draws, tracks resampled with replacement (every SMD track is its own group)
MIN_GAIN = 0.002  # the least gain that counts (design 5.1.7 (ii))
DELTA_CHART = 0.005  # TOST margin and power margin of an F (design 5.1.5)
DELTA_LIVE = 0.01  # the same for the live note F (design 5.1.5)
DELTA_FPS = 0.005  # a candidate that loses more than this at another setting is refused (5.4)
MAIN = "44100hz_60fps_steady"
OTHERS = [
    "44100hz_20fps_steady",
    "44100hz_30fps_steady",
    "48000hz_20fps_steady",
    "48000hz_30fps_steady",
    "48000hz_60fps_steady",
]
DEFAULT = {
    "CHART_NOTE_MIN": 0.3,
    "NOTE_GAP": 0.1,
    "NOTE_RISE": 0.35,
    "NOTE_SLOW": 0.6,
    "LEVEL_ATTACK": 0.03,
    "LEVEL_RELEASE": 0.15,
    "LEVEL_AVERAGE": 5.0,
}
# The four screened points of each factor (design 5.1.4: about x0.5, x0.75, x1.5 and x2).
SCREEN = {
    "CHART_NOTE_MIN": [0.15, 0.22, 0.45, 0.6],
    "NOTE_GAP": [0.05, 0.075, 0.15, 0.2],
    "NOTE_RISE": [0.18, 0.26, 0.52, 0.7],
    "NOTE_SLOW": [0.3, 0.45, 0.9, 1.2],
    "LEVEL_ATTACK": [0.015, 0.022, 0.045, 0.06],
    "LEVEL_RELEASE": [0.075, 0.11, 0.22, 0.3],
    "LEVEL_AVERAGE": [2.5, 3.8, 7.5, 10.0],
}
GROUPS = {
    "V3": {
        "kind": "chart",
        "factors": ["CHART_NOTE_MIN", "NOTE_GAP"],
        "grids": [["CHART_NOTE_MIN", "NOTE_GAP"]],
        "delta": DELTA_CHART,
    },
    "L4": {
        "kind": "live",
        "factors": ["NOTE_RISE", "NOTE_SLOW", "LEVEL_ATTACK", "LEVEL_RELEASE", "LEVEL_AVERAGE"],
        "grids": [["NOTE_RISE", "NOTE_SLOW"], ["LEVEL_ATTACK", "LEVEL_RELEASE", "LEVEL_AVERAGE"]],
        "delta": DELTA_LIVE,
    },
}


def key_of(cfg):
    """A configuration as a stable text: the overrides that differ from the default, sorted."""
    items = sorted((k, float(v)) for k, v in cfg.items() if abs(float(v) - DEFAULT[k]) > 1e-12)
    return ";".join(f"{k}={v:.6g}" for k, v in items) or "incumbent"


def norm(cfg):
    return {k: float(v) for k, v in cfg.items() if abs(float(v) - DEFAULT[k]) > 1e-12}


class Runner:
    """Runs `note_eval` once per configuration and keeps its rows (the cache is by configuration)."""

    def __init__(self, work, may_run):
        self.dir = os.path.join(work, "cache")
        os.makedirs(self.dir, exist_ok=True)
        self.may_run = may_run
        self.mem = {}
        self.exe = os.environ["P5_NOTE_EVAL"]
        self.data = os.environ["P5_EVAL_DATA"]
        self.folds = os.environ["P5_FOLDS"]
        self.charts = os.environ.get("P5_CHARTS", "")
        self.procs = int(os.environ.get("P5_PROCS", "3"))
        self.workers = os.environ.get("P5_WORKERS", "2")
        self.order = None  # the tracks, in a fixed order, and their fold

    def path(self, kind, cfg):
        name = hashlib.sha256(f"{kind}|{key_of(cfg)}".encode()).hexdigest()[:20]
        return os.path.join(self.dir, f"{kind}-{name}.json")

    def command(self, kind, cfg, out):
        d = self.data
        c = [
            self.exe, kind, "--split", "dev", "--split-file", f"{d}/split.json",
            "--manifest", f"{d}/manifest.json", "--folds", self.folds,
            "--workers", self.workers, "--out", out,
        ]
        if kind == "chart":
            c += ["--charts", self.charts]
        for k, v in sorted(norm(cfg).items()):
            c += ["--set", f"{k}={v!r}"]
        return c

    def ensure(self, kind, cfgs):
        todo = []
        for cfg in cfgs:
            p = self.path(kind, cfg)
            if not os.path.exists(p) and (kind, key_of(cfg)) not in [(k, key_of(c)) for k, c, _ in todo]:
                todo.append((kind, cfg, p))
        if not todo:
            return
        if not self.may_run:
            raise SystemExit(f"judge: {len(todo)} configurations are not in the cache, e.g. {kind} {key_of(todo[0][1])}")

        def one(job):
            kind, cfg, p = job
            tmp = p + ".part"
            subprocess.run(self.command(kind, cfg, tmp), check=True, stdout=subprocess.DEVNULL)
            os.replace(tmp, p)
            with open(p + ".cfg", "w") as f:
                json.dump({"kind": kind, "key": key_of(cfg), "cfg": norm(cfg)}, f)
            print(f"ran {kind} {key_of(cfg)}", file=sys.stderr, flush=True)

        with concurrent.futures.ThreadPoolExecutor(self.procs if kind == "live" else 1) as pool:
            list(pool.map(one, todo))

    def rows(self, kind, cfg):
        k = (kind, key_of(cfg))
        if k not in self.mem:
            self.ensure(kind, [cfg])
            with open(self.path(kind, cfg)) as f:
                self.mem[k] = json.load(f)["rows"]
        return self.mem[k]

    def tracks(self):
        if self.order is None:
            rows = self.rows("chart", {})
            keys = sorted(rows)
            self.order = [(k.split("|")[0], rows[k]["fold"]) for k in keys]
        return self.order

    def f(self, kind, cfg, setting):
        """The per-track F at 50 ms, in the order of `tracks()`, and the notes counted."""
        rows = self.rows(kind, cfg)
        names = [t for t, _ in self.tracks()]
        suffix = "chart" if kind == "chart" else setting
        r = [rows[f"{t}|{suffix}"] for t in names]
        return np.array([x["f50"] for x in r]), np.array([x["n_est"] for x in r])


class Boot:
    """The paired bootstrap, with one fixed index matrix per sample size."""

    def __init__(self, seed):
        self.seed = seed
        self.idx = {}

    def matrix(self, n):
        if n not in self.idx:
            self.idx[n] = np.random.default_rng(self.seed + n).integers(0, n, (BOOT, n))
        return self.idx[n]

    def means(self, d):
        return d[self.matrix(len(d))].mean(axis=1)

    def interval(self, d, level):
        lo = (1 - level) / 2
        m = self.means(np.asarray(d, float))
        return float(np.quantile(m, lo)), float(np.quantile(m, 1 - lo))


def grid_axes(factors, entered, base, train_best):
    """The axes of a grid (design 5.1.6: at most 25 points): the factors of it that entered. One
    or two of them: the base value and the four screened ones each (at most 5 x 5 points). Three:
    the base value and the training tracks' best screened one each (2 x 2 x 2 points)."""
    live = [f for f in factors if f in entered]
    if not live:
        return None
    if len(live) <= 2:
        return {f: [base[f]] + SCREEN[f] for f in live}
    return {f: [base[f], train_best[f]] for f in live}


def select(R, boot, group, train, base):
    """The whole group pipeline on the `train` tracks (a boolean mask) from the config `base`."""
    g = GROUPS[group]
    kind = g["kind"]
    main = MAIN if kind == "live" else None
    base = {**DEFAULT, **base}
    settings = [MAIN] + OTHERS if kind == "live" else [None]
    # Everything the screening asks for, run together.
    R.ensure(kind, [base] + [{**base, f: v} for f in g["factors"] for v in SCREEN[f]])
    tr = lambda cfg, s=main: R.f(kind, norm(cfg), s)[0][train]
    base_means = {s: tr(base, s).mean() for s in settings}

    def admissible(cfg):
        if kind != "live":
            return True
        return all(tr(cfg, s).mean() - base_means[s] >= -DELTA_FPS for s in OTHERS)

    # Screening: a factor enters a grid when one of its points beats the base with a 95 % interval
    # above 0 on the training tracks (an admissible point only).
    shots, entered, train_best, strict = {}, set(), {}, {}
    for fac in g["factors"]:
        best = None
        for v in SCREEN[fac]:
            cfg = {**base, fac: v}
            d = tr(cfg) - tr(base)
            lo, hi = boot.interval(d, 0.95)
            ok = admissible(cfg)
            shots[f"{fac}={v}"] = {"gain": float(d.mean()), "lo95": lo, "hi95": hi, "admissible": ok}
            if ok and lo > 0 and (best is None or d.mean() > best[0]):
                best = (d.mean(), v)
        strict[fac] = all(tr({**base, fac: v}).mean() < base_means[main] for v in SCREEN[fac])
        if best:
            entered.add(fac)
            train_best[fac] = best[1]
        else:
            train_best[fac] = max(SCREEN[fac], key=lambda v: tr({**base, fac: v}).mean())
    # The grids, run together, then each one's best admissible point.
    plans = []
    for grid in g["grids"]:
        axes = grid_axes(grid, entered, base, train_best)
        if axes:
            names = list(axes)
            points = [dict(zip(names, vals)) for vals in itertools.product(*[axes[n] for n in names])]
            assert len(points) <= 25
            plans.append((names, points))
    R.ensure(kind, [{**base, **p} for _, pts in plans for p in pts])
    winners, grids_run = [], []
    for names, points in plans:
        grids_run.append({"factors": names, "points": len(points)})
        cands = [(tr({**base, **p}).mean(), p) for p in points if admissible({**base, **p})]
        if cands:
            winners.append(max(cands, key=lambda c: c[0])[1])
    pool = [{}] + winners
    if len(winners) == 2:
        pool.append({**winners[0], **winners[1]})
    R.ensure(kind, [{**base, **p} for p in pool])
    scored = [(tr({**base, **p}).mean(), p) for p in pool if admissible({**base, **p})]
    top = max(scored, key=lambda c: (c[0], -len(c[1])))
    gain = float(top[0] - base_means[main])
    choice = top[1] if gain > MIN_GAIN else {}
    return {
        "choice": {k: v for k, v in choice.items() if abs(v - base[k]) > 1e-12},
        "entered": sorted(entered),
        "grids": grids_run,
        "screen": shots,
        "train_gain": gain,
        "incumbent_strict_best": strict,
    }


def cfg_with(base, choice):
    return {**DEFAULT, **base, **choice}


def judge(R, boot, group, folds, picks, final, bases, final_base):
    """The outcome of every parameter of the group, from the choices (design 5.1.7, 5.3, 5.4)."""
    g = GROUPS[group]
    kind, delta = g["kind"], g["delta"]
    main = MAIN if kind == "live" else None
    settings = [MAIN] + OTHERS if kind == "live" else [None]
    n = len(folds)
    inc_cfg = [cfg_with(b, {}) for b in bases]  # the base of each outer fold
    # The OOF score of a pipeline `choose(k) -> config` on every setting.
    def oof(choose, s):
        out = np.zeros(n)
        for k in range(5):
            m = folds == k
            out[m] = R.f(kind, norm(choose(k)), s)[0][m]
        return out

    report = {}
    for p in g["factors"]:
        v0 = DEFAULT[p]
        vfinal = final["choice"].get(p, v0)
        only = lambda k, p=p: cfg_with(bases[k], {p: picks[k]["choice"][p]} if p in picks[k]["choice"] else {})
        # Response: per-track change at a screened point of the final base, on >= 5 % of the tracks.
        fb = cfg_with(final_base, {})
        f_inc = R.f(kind, norm(fb), main)[0]
        n_inc = R.f(kind, norm(fb), main)[1]
        changed = 0
        fired = 0
        nb = {}
        for v in SCREEN[p]:
            f_s, n_s = R.f(kind, norm({**fb, p: v}), main)
            changed = max(changed, int((np.abs(f_s - f_inc) > 1e-9).sum()))
            fired = max(fired, int((n_s != n_inc).sum()))
            nb[v] = f_s - f_inc
        need_tracks = int(np.ceil(0.05 * n))
        response = changed >= need_tracks
        # The OOF difference of the pipeline restricted to this parameter, against the base of each fold.
        d_oof = {s: oof(lambda k: only(k), s) - oof(lambda k: inc_cfg[k], s) for s in settings}
        oof_lo, oof_hi = boot.interval(d_oof[main], 0.90)
        p_oof = (oof_hi - oof_lo) / 2 <= delta
        widths = {v: (lambda lo_hi: (lo_hi[1] - lo_hi[0]) / 2)(boot.interval(nb[v], 0.90)) for v in SCREEN[p]}
        p_nb = max(widths.values()) <= delta
        row = {
            "incumbent": v0,
            "final": vfinal,
            "per_fold": [picks[k]["choice"].get(p, v0) for k in range(5)],
            "changed_tracks": changed,
            "branch_fired_tracks": fired,
            "response": response,
            "oof_gain": float(d_oof[main].mean()),
            "oof_lo90": oof_lo,
            "oof_hi90": oof_hi,
            "oof_halfwidth": (oof_hi - oof_lo) / 2,
            "neighbour_halfwidth_max": max(widths.values()),
            "neighbours": {
                str(v): {"gain": float(nb[v].mean()), "ci90": boot.interval(nb[v], 0.90)} for v in SCREEN[p]
            },
            "delta": delta,
        }
        if kind == "live":
            row["oof_gain_other_settings"] = {s: float(d_oof[s].mean()) for s in OTHERS}
        if not response:
            row["label"] = "none (no response)"
            row["why"] = f"the screened values change F on at most {changed} of {n} tracks (need {need_tracks})"
            report[p] = row
            continue
        fit_claim = abs(vfinal - v0) > 1e-12
        if fit_claim and not p_oof:
            row["label"] = "none (underpowered)"
            row["why"] = f"the half-width of the 90 % interval of the OOF difference is {row['oof_halfwidth']:.4f} > {delta}"
            report[p] = row
            continue
        if not fit_claim and not p_nb:
            row["label"] = "none (underpowered)"
            row["why"] = f"the widest 90 % half-width over the screened values is {row['neighbour_halfwidth_max']:.4f} > {delta}"
            report[p] = row
            continue
        reasons = []
        if fit_claim:
            stable = sum(abs(picks[k]["choice"].get(p, v0) - vfinal) < 1e-12 for k in range(5))
            row["fold_stability"] = stable
            ok_i = stable >= 4
            ok_ii = oof_lo > MIN_GAIN
            ok_iii = True
            if group == "V3" and p == "NOTE_GAP":
                # The guard: the live note F with the NOTE_GAP each fold chose (design 5.3).
                live_inc = R.f("live", {}, MAIN)[0]
                g_oof = np.zeros(n)
                for k in range(5):
                    m = folds == k
                    g_oof[m] = R.f("live", norm(cfg_with(bases_live(picks, k), {})), MAIN)[0][m]
                glo, ghi = boot.interval(g_oof - live_inc, 0.90)
                row["guard_live_oof_gain"] = float((g_oof - live_inc).mean())
                row["guard_live_lo90"] = glo
                ok_iii = glo >= -MIN_GAIN
            if group == "L4":
                worst = min(row["oof_gain_other_settings"].values())
                row["worst_other_setting"] = worst
                ok_iii = worst >= -DELTA_FPS
            if not ok_i:
                reasons.append(f"{stable}/5 folds choose the final value")
            if not ok_ii:
                reasons.append(f"OOF gain lower bound {oof_lo:.4f} <= {MIN_GAIN}")
            if not ok_iii:
                reasons.append("a guard objective falls")
            if ok_i and ok_ii and ok_iii:
                row["label"] = "D (fit) pending gates (iv) and (v)"
                row["why"] = "(i) to (iii) hold; the full-dev gates and the perf gate are run next"
                report[p] = row
                continue
        # The incumbent confirmed, or a plateau, or unstable.
        strict_all = all(picks[k]["incumbent_strict_best"][p] for k in range(5))
        beats_every = all(boot.interval(-nb[v], 0.90)[0] > 0 for v in SCREEN[p])
        tost = all(
            (lambda lo_hi: lo_hi[0] > -delta and lo_hi[1] < delta)(boot.interval(nb[v], 0.90)) for v in SCREEN[p]
        )
        row["strict_best_5_of_5"] = bool(strict_all)
        row["beats_every_neighbour_lo90"] = bool(beats_every)
        row["tost_all"] = bool(tost)
        if not fit_claim and p_nb and strict_all and beats_every:
            row["label"] = "D (fit: incumbent confirmed)"
            row["why"] = "the incumbent is the strict best in 5/5 training folds and beats every screened value with a 90 % lower bound above 0"
        elif p_nb and tost:
            row["label"] = "D (plateau)"
            row["why"] = f"every screened value is equivalent to the incumbent within +-{delta} (TOST, 90 % interval)"
        else:
            row["label"] = "none (swept, unstable)"
            row["why"] = "; ".join(reasons) or "not strictly best, not equivalent"
        report[p] = row
    return report


def bases_live(picks, k):
    return {"NOTE_GAP": picks[k]["choice"].get("NOTE_GAP", DEFAULT["NOTE_GAP"])}


def oof_table(R, folds, group, bases, picks):
    """Per setting, the OOF mean F of the incumbent and of the whole pipeline, for the record."""
    g = GROUPS[group]
    kind = g["kind"]
    settings = [MAIN] + OTHERS if kind == "live" else [None]
    n = len(folds)
    out = {}
    for s in settings:
        inc, pipe = np.zeros(n), np.zeros(n)
        for k in range(5):
            m = folds == k
            inc[m] = R.f(kind, {}, s)[0][m]
            pipe[m] = R.f(kind, norm(cfg_with(bases[k], picks[k]["choice"])), s)[0][m]
        out[s or "chart"] = {"incumbent": float(inc.mean()), "pipeline": float(pipe.mean())}
    return out


class Fake(Runner):
    """A runner over synthetic scores, to test the judging rules (`selftest`): 25 tracks, 5 folds."""

    def __init__(self, effect):
        self.effect = effect
        self.order = [(f"t{i:02d}", i % 5) for i in range(25)]
        self.mem = {}
        self.may_run = False

    def ensure(self, kind, cfgs):
        pass

    def f(self, kind, cfg, setting):
        cfg = {**DEFAULT, **cfg}
        rng = np.random.default_rng(7)
        base = 0.25 + 0.05 * rng.standard_normal(25)
        noise = {k: np.random.default_rng(zlib.crc32(k.encode())).standard_normal(25) for k in DEFAULT}
        f = base.copy()
        for k, v in cfg.items():
            f += self.effect(k, v, noise[k], setting)
        return f, np.round(f * 100)


def selftest():
    def run(effect):
        R = Fake(effect)
        boot = Boot(1)
        folds = np.array([k for _, k in R.tracks()])
        v3 = [select(R, boot, "V3", folds != k, {}) for k in range(5)]
        v3f = select(R, boot, "V3", np.ones(25, bool), {})
        bases = [{"NOTE_GAP": s["choice"].get("NOTE_GAP", 0.1)} for s in v3]
        fb = {"NOTE_GAP": v3f["choice"].get("NOTE_GAP", 0.1)}
        l4 = [select(R, boot, "L4", folds != k, bases[k]) for k in range(5)]
        l4f = select(R, boot, "L4", np.ones(25, bool), fb)
        return (judge(R, boot, "V3", folds, v3, v3f, [{}] * 5, {}),
                judge(R, boot, "L4", folds, l4, l4f, bases, fb))

    # 1. NOTE_RISE has a clear optimum at 0.26 that every track shares; nothing else does anything.
    def clear(k, v, z, s):
        return -0.3 * abs(v - 0.26) if k == "NOTE_RISE" else 0.0
    v3, l4 = run(clear)
    assert l4["NOTE_RISE"]["label"].startswith("D (fit) pending"), l4["NOTE_RISE"]
    assert abs(l4["NOTE_RISE"]["final"] - 0.26) < 1e-9
    assert all(r["label"] == "none (no response)" for p, r in l4.items() if p != "NOTE_RISE"), l4
    assert all(r["label"] == "none (no response)" for r in v3.values()), v3
    # 2. Every value of CHART_NOTE_MIN moves a few tracks by about 0.0005: a response, a plateau.
    def tiny(k, v, z, s):
        return 0.0005 * z * (abs(v - DEFAULT[k]) > 1e-12) if k == "CHART_NOTE_MIN" else 0.0
    v3, l4 = run(tiny)
    assert v3["CHART_NOTE_MIN"]["label"] == "D (plateau)", v3["CHART_NOTE_MIN"]
    # 3. The incumbent is the best by a wide margin everywhere on LEVEL_RELEASE.
    def peak(k, v, z, s):
        return -0.2 * abs(v - DEFAULT[k]) / DEFAULT[k] if k == "LEVEL_RELEASE" else 0.0
    v3, l4 = run(peak)
    assert l4["LEVEL_RELEASE"]["label"] == "D (fit: incumbent confirmed)", l4["LEVEL_RELEASE"]
    # 4. Large noisy per-track effects: no power.
    def noisy(k, v, z, s):
        return 0.08 * z * (abs(v - DEFAULT[k]) > 1e-12) if k == "NOTE_SLOW" else 0.0
    v3, l4 = run(noisy)
    assert l4["NOTE_SLOW"]["label"] in ("none (underpowered)", "none (swept, unstable)"), l4["NOTE_SLOW"]
    # 5. A gain at 60 fps that costs 0.05 at 20 fps is refused (the candidate is not admissible).
    def trade(k, v, z, s):
        if k != "NOTE_RISE":
            return 0.0
        return -0.3 * abs(v - 0.26) - (0.05 if s == "44100hz_20fps_steady" and abs(v - 0.35) > 1e-9 else 0.0)
    v3, l4 = run(trade)
    assert l4["NOTE_RISE"]["final"] == DEFAULT["NOTE_RISE"], l4["NOTE_RISE"]
    print("selftest ok")


def main():
    if sys.argv[1] == "selftest":
        return selftest()
    mode, work = sys.argv[1], sys.argv[2]
    R = Runner(work, may_run=(mode == "run"))
    with open(os.environ["P5_FOLDS"]) as f:
        seed = json.load(f)["seed"]
    boot = Boot(seed)
    R.ensure("chart", [{}])
    folds = np.array([k for _, k in R.tracks()])
    n = len(folds)
    out = {"tracks": [t for t, _ in R.tracks()], "folds": folds.tolist(), "seed": seed}
    v3_folds = [select(R, boot, "V3", folds != k, {}) for k in range(5)]
    v3_final = select(R, boot, "V3", np.ones(n, bool), {})
    bases = [{"NOTE_GAP": s["choice"].get("NOTE_GAP", DEFAULT["NOTE_GAP"])} for s in v3_folds]
    final_base = {"NOTE_GAP": v3_final["choice"].get("NOTE_GAP", DEFAULT["NOTE_GAP"])}
    R.ensure("live", [{}] + [cfg_with(b, {}) for b in bases + [final_base]])
    l4_folds = [select(R, boot, "L4", folds != k, bases[k]) for k in range(5)]
    l4_final = select(R, boot, "L4", np.ones(n, bool), final_base)
    v3_bases = [{} for _ in range(5)]
    out["V3"] = {
        "folds": v3_folds, "final": v3_final,
        "oof": oof_table(R, folds, "V3", v3_bases, v3_folds),
        "judge": judge(R, boot, "V3", folds, v3_folds, v3_final, v3_bases, {}),
    }
    out["L4"] = {
        "folds": l4_folds, "final": l4_final, "bases": bases, "final_base": final_base,
        "oof": oof_table(R, folds, "L4", bases, l4_folds),
        "judge": judge(R, boot, "L4", folds, l4_folds, l4_final, bases, final_base),
    }
    # The V3 guard on live F with the NOTE_GAP each fold chose, for the record.
    live_inc = R.f("live", {}, MAIN)[0]
    g_oof = np.zeros(n)
    for k in range(5):
        m = folds == k
        g_oof[m] = R.f("live", norm(cfg_with(bases[k], {})), MAIN)[0][m]
    out["V3"]["guard_live_oof"] = {"incumbent": float(live_inc.mean()), "with_fold_note_gap": float(g_oof.mean()),
                                   "ci90": boot.interval(g_oof - live_inc, 0.90)}
    with open(os.path.join(work, f"result-{mode}.json"), "w") as f:
        json.dump(out, f, indent=1, default=float)
    for grp in ("V3", "L4"):
        for p, row in out[grp]["judge"].items():
            print(f"{grp} {p}: {row['label']} -- {row['why']}")


if __name__ == "__main__":
    main()
