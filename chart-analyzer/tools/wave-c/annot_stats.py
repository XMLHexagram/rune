"""The annotation-only normalisations of Wave C C1d (S5 and S7): `P5-PARAMS.md#wc-c1d`.

Seven rows of `Params` are read off the annotations of `aux-annot.json` and off nothing else: no
audio, no detector, no sweep. Every definition below is the one the pre-registration fixes, and the
output is a function of `aux-annot.json` (pinned by `AUX_ANNOT_SHA256`) and the split read.

  min_bpm, max_bpm   coverage of the tempo of the steady tracks (all of them, 100 %), then half a
                     lag frame beyond (the closed interval of Wave A A3c-1)
  tempo_change       1 / (2 v): v is the variance rate (octave^2 per second) of the log2 local tempo
                     between consecutive non-overlapping windows of `tempo_win` (8 s)
  anchor_width       the standard deviation of the log2 local tempo about the log2 tempo of the song
  beat_tightness     1 / (2 s^2): s is the standard deviation of ln(IOI / the local beat period)
  half_second        the median over the tracks of their median inter-beat interval
  seconds_per_section the median length of a section of the large-scale SALAMI annotation

Stability (R1): a 5-fold cross-validation grouped by `group` (the groups, in a fixed shuffle, go to
five folds). For each fold the value is estimated without that fold (the other four, `held_in`) and on
that fold alone (`alone`); the drift of an estimate is `|x / full - 1|` against the value on all of
aux-dev. The pre-registered tolerance is TOLERANCE (`P5-PARAMS.md#wc-c1d`), read of the `held_in`
estimates; `alone` is reported, not gated.

usage: python3 -I annot_stats.py --annot FILE --split aux-dev [--out FILE]
       python3 -I annot_stats.py --selftest

`--split aux-holdout` is refused: the holdout is read only by the one confirmation run of C3.
The 95 % interval of each value is a bootstrap over groups (B = 10000, numpy-free, a fixed seed).
"""
import json
import math
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wc_common as wc  # noqa: E402

FPS = 100.2272727  # chart_analyzer::front::FPS (22050 / 220)
TEMPO_WIN = 8.0  # Params::default().tempo_win (DEFAULT_WINDOW)
TEMPO_DT = 1.0  # the default tempo_step, the step the cost of tempo_change is counted for
MIN_BEATS = 16  # a track has at least this many beats
STEADY_CV = 0.15  # a track is steady when its robust IBI coefficient of variation is at most this
WINDOW_BEATS = 4  # a local tempo window needs at least this many beats
JUMP_OCT = 0.5  # a step of the local tempo or a deviation from the song's of more than this is a jump of metrical level: left out
IOI_NEIGHBOUR = 8  # the local beat period is the median IBI of the beats this far either side
BOOTSTRAP = 10000
SEED = 20261216
NO_SECTION = ("Silence", "End")
FOLDS = 5
TOLERANCE = 0.10  # the pre-registered relative drift of a held-in estimate against the full aux-dev


def median(v):
    s = sorted(v)
    n = len(s)
    if n == 0:
        return float("nan")
    return s[n // 2] if n % 2 else 0.5 * (s[n // 2 - 1] + s[n // 2])


def ibis(times):
    return [b - a for a, b in zip(times, times[1:]) if b > a]


def robust_cv(v):
    m = median(v)
    mad = median([abs(x - m) for x in v])
    return 1.4826 * mad / m


def tracks_of(entries):
    """The beat tracks: `[(group, [t, ...])]` of entries with at least MIN_BEATS beats."""
    out = []
    for e in entries:
        t = [b[0] for b in e.get("beats", [])]
        if len(t) >= MIN_BEATS:
            out.append((e["group"], t))
    return out


def song_tempo(times):
    return 60.0 / median(ibis(times))


def local_tempi(times):
    """`[log2 bpm]` of the non-overlapping windows of TEMPO_WIN seconds that hold enough beats, with
    the index of the window (consecutive windows have consecutive indices)."""
    out = []
    t0 = times[0]
    k = 0
    i = 0
    n = len(times)
    while True:
        a, b = t0 + k * TEMPO_WIN, t0 + (k + 1) * TEMPO_WIN
        if a >= times[-1]:
            break
        w = []
        while i < n and times[i] < b:
            if times[i] >= a:
                w.append(times[i])
            i += 1
        if len(w) >= WINDOW_BEATS:
            out.append((k, math.log2(60.0 / median(ibis(w)))))
        k += 1
    return out


def coverage(entries):
    tempi = [song_tempo(t) for _, t in tracks_of(entries) if robust_cv(ibis(t)) <= STEADY_CV]
    return (min(tempi), max(tempi), len(tempi)) if tempi else (float("nan"),) * 2 + (0,)


def widen(lo, hi):
    """Half a lag frame beyond the coverage: the lag `60 / bpm * FPS` of a tempo reaches half a frame
    further, so the closed range of lags holds the tempo that was measured at its edge."""
    lag_hi = 60.0 / lo * FPS + 0.5
    lag_lo = 60.0 / hi * FPS - 0.5
    return 60.0 * FPS / lag_hi, 60.0 * FPS / lag_lo


def steps(entries):
    """The steps between consecutive windows (octaves), the deviations of the windows from the
    tempo of the song (octaves), and how many jumps were left out."""
    d, dev, jumps = [], [], 0
    for _, t in tracks_of(entries):
        loc = local_tempi(t)
        home = math.log2(song_tempo(t))
        for (k0, a), (k1, b) in zip(loc, loc[1:]):
            if k1 == k0 + 1:
                if abs(b - a) > JUMP_OCT:
                    jumps += 1
                else:
                    d.append(b - a)
        for _, a in loc:
            if abs(a - home) > JUMP_OCT:
                jumps += 1
            else:
                dev.append(a - home)
    return d, dev, jumps


def tempo_change(d):
    v = sum(x * x for x in d) / len(d) / TEMPO_WIN
    return 1.0 / (2.0 * v * TEMPO_DT)


def anchor_width(dev):
    return math.sqrt(sum(x * x for x in dev) / len(dev))


def ioi_logs(entries):
    out = []
    for _, t in tracks_of(entries):
        ib = ibis(t)
        for i, x in enumerate(ib):
            lo, hi = max(0, i - IOI_NEIGHBOUR), min(len(ib), i + IOI_NEIGHBOUR + 1)
            near = ib[lo:i] + ib[i + 1 : hi]
            if len(near) < 4:
                continue
            r = math.log(x / median(near))
            if abs(r) <= math.log(2.0):
                out.append(r)
    return out


def beat_tightness(logs):
    s2 = sum(x * x for x in logs) / len(logs)
    return 1.0 / (2.0 * s2)


def half_second(entries):
    return median([median(ibis(t)) for _, t in tracks_of(entries)])


def sections(entries):
    out = []
    for e in entries:
        for a in ("a1_uppercase", "a2_uppercase"):
            seg = e.get(a)
            if not seg:
                continue
            for (t0, label), (t1, _) in zip(seg, seg[1:]):
                if label not in NO_SECTION and t1 > t0:
                    out.append(t1 - t0)
    return out


def all_values(entries):
    beat = [e for e in entries if e.get("beats")]
    salami = [e for e in entries if e["dataset"] == "salami"]
    lo, hi, n = coverage(beat)
    d, dev, jumps = steps(beat)
    logs = ioi_logs(beat)
    wlo, whi = widen(lo, hi)
    return {
        "min_bpm": (wlo, "coverage"),
        "max_bpm": (whi, "coverage"),
        "tempo_change": (tempo_change(d), "mle"),
        "anchor_width": (anchor_width(dev), "mle"),
        "beat_tightness": (beat_tightness(logs), "mle"),
        "half_second": (half_second(beat), "median"),
        "seconds_per_section": (median(sections(salami)), "median"),
    }, {
        "steady_tracks": n,
        "beat_tracks": len(tracks_of(beat)),
        "steps": len(d),
        "deviations": len(dev),
        "jumps_left_out": jumps,
        "ioi_logs": len(logs),
        "sections": len(sections(salami)),
        "coverage_raw": [lo, hi],
    }


def pieces(entries):
    """What one group contributes to the five interval values: sums and lists, computed once."""
    beat = [e for e in entries if e.get("beats")]
    d, dev, _ = steps(beat)
    logs = ioi_logs(beat)
    return {
        "d2": sum(x * x for x in d), "nd": len(d),
        "v2": sum(x * x for x in dev), "nv": len(dev),
        "l2": sum(x * x for x in logs), "nl": len(logs),
        "med": [median(ibis(t)) for _, t in tracks_of(beat)],
        "sec": sections([e for e in entries if e["dataset"] == "salami"]),
    }


def combine(ps):
    d2, nd = sum(p["d2"] for p in ps), sum(p["nd"] for p in ps)
    v2, nv = sum(p["v2"] for p in ps), sum(p["nv"] for p in ps)
    l2, nl = sum(p["l2"] for p in ps), sum(p["nl"] for p in ps)
    return {
        "tempo_change": 1.0 / (2.0 * (d2 / nd / TEMPO_WIN) * TEMPO_DT),
        "anchor_width": math.sqrt(v2 / nv),
        "beat_tightness": 1.0 / (2.0 * (l2 / nl)),
        "half_second": median([m for p in ps for m in p["med"]]),
        "seconds_per_section": median([x for p in ps for x in p["sec"]]),
    }


def bootstrap(entries, seed=SEED, reps=BOOTSTRAP):
    """95 % intervals by resampling the groups (a fixed seed), for the five values that are no
    extreme: the coverage has no interval, it is the extreme of what was seen."""
    groups = {}
    for e in entries:
        groups.setdefault(e["group"], []).append(e)
    keys = sorted(groups)
    ps = [pieces(groups[k]) for k in keys]
    rnd = random.Random(seed)
    draws = {k: [] for k in combine(ps)}
    for _ in range(reps):
        v = combine([ps[rnd.randrange(len(ps))] for _ in ps])
        for k in draws:
            draws[k].append(v[k])
    out = {}
    for k, xs in draws.items():
        xs.sort()
        out[k] = [xs[int(0.025 * len(xs))], xs[int(0.975 * len(xs)) - 1]]
    return out


def fold_of(entries):
    """`{group: fold}`: the groups, sorted then shuffled with a fixed seed, dealt to FOLDS folds."""
    keys = sorted({e["group"] for e in entries})
    random.Random(SEED).shuffle(keys)
    return {k: i % FOLDS for i, k in enumerate(keys)}


def stability(entries):
    """The grouped FOLDS-fold cross-validation of the seven values: per value the estimate of each
    fold held in (without it) and alone, their min and max, and the largest relative drift of a
    held-in estimate from the value on all of `entries`."""
    fold = fold_of(entries)
    full, _ = all_values(entries)
    held, alone = [], []
    for f in range(FOLDS):
        held.append(all_values([e for e in entries if fold[e["group"]] != f])[0])
        alone.append(all_values([e for e in entries if fold[e["group"]] == f])[0])
    out = {}
    for k, (value, _) in full.items():
        h = [v[k][0] for v in held]
        a = [v[k][0] for v in alone]
        out[k] = {
            "full": value,
            "held_in": h,
            "held_in_min": min(h),
            "held_in_max": max(h),
            "max_rel_drift": max(abs(x / value - 1.0) for x in h),
            "alone": a,
            "alone_min": min(a),
            "alone_max": max(a),
            "alone_max_rel_drift": max(abs(x / value - 1.0) for x in a),
            "within_tolerance": max(abs(x / value - 1.0) for x in h) <= TOLERANCE,
        }
    return out


def all_values_fast(entries):
    return combine([pieces(entries)]), None


def selftest():
    # A steady 120 bpm track: tempo 120, no step, ioi ratio 1.
    t = [i * 0.5 for i in range(200)]
    assert abs(song_tempo(t) - 120.0) < 1e-9
    assert robust_cv(ibis(t)) == 0.0
    loc = local_tempi(t)
    assert all(abs(x - math.log2(120.0)) < 1e-9 for _, x in loc), loc
    # A slow drift of 1 % per window gives the variance of that step.
    t, x = [], 0.0
    for k in range(40):
        period = 0.5 * (1.01 ** k)
        for _ in range(16):
            t.append(x)
            x += period
    loc = local_tempi(t)
    assert len(loc) > 20
    d = [b - a for (_, a), (_, b) in zip(loc, loc[1:])]
    assert all(abs(abs(v) - math.log2(1.01)) < 0.02 for v in d[2:-2]), d[:5]
    assert abs(median([3, 1, 2]) - 2) < 1e-12 and abs(median([4, 1, 2, 3]) - 2.5) < 1e-12
    lo, hi = widen(60.0, 180.0)
    assert lo < 60.0 and hi > 180.0
    assert abs(60.0 * FPS / (60.0 / 60.0 * FPS + 0.5) - lo) < 1e-9
    # Sections: Silence and End are no section.
    e = {"dataset": "salami", "group": "g", "a1_uppercase": [[0, "Silence"], [1, "A"], [11, "B"], [31, "End"]]}
    assert sections([e]) == [10, 20]
    # Folds: every group in one fold, the five folds used, and the same deal twice.
    es = [{"group": f"g{i}", "dataset": "x"} for i in range(50)]
    fo = fold_of(es)
    assert set(fo.values()) == set(range(FOLDS)) and fo == fold_of(es)
    assert sorted(fo) == sorted(e["group"] for e in es)
    # Stability of a homogeneous set: the half-second median and the section median do not move.
    es = []
    for i in range(25):
        beats = [[j * 0.5 + 0.01 * math.sin(j * (i + 1))] for j in range(60)]
        es.append({"group": f"g{i}", "dataset": "salami", "beats": beats,
                   "a1_uppercase": [[0, "A"], [10, "B"], [20, "End"]]})
    st = stability(es)
    for k in ("half_second", "seconds_per_section"):
        assert st[k]["within_tolerance"] and st[k]["max_rel_drift"] < 0.01, (k, st[k])
    assert st["seconds_per_section"]["held_in_min"] == st["seconds_per_section"]["held_in_max"] == 10.0
    print("selftest ok")


def main(argv):
    if "--selftest" in argv:
        return selftest()
    args = dict(zip(argv[::2], argv[1::2]))
    path, split = args.get("--annot"), args.get("--split")
    if not path or split != "aux-dev":
        wc.die("usage: annot_stats.py --annot FILE --split aux-dev [--out FILE] (aux-holdout is read only by the confirmation run)")
    if wc.sha256_file(path) != wc.guard_const("AUX_ANNOT_SHA256"):
        wc.die("aux-annot.json is not the pinned one")
    doc = json.load(open(path))
    entries = [e for e in doc["entries"] if e["split"] == split]
    values, counts = all_values(entries)
    ci = bootstrap(entries)
    out = {
        "corpus": "aux",
        "split": split,
        "aux_annot_sha256": wc.guard_const("AUX_ANNOT_SHA256"),
        "values": {k: v[0] for k, v in values.items()},
        "kind": {k: v[1] for k, v in values.items()},
        "ci95": ci,
        "counts": counts,
        "by_dataset": {},
        "cv": {"folds": FOLDS, "tolerance": TOLERANCE, "seed": SEED, "values": stability(entries)},
    }
    for ds in sorted({e["dataset"] for e in entries}):
        sub = [e for e in entries if e["dataset"] == ds]
        if ds == "salami":
            out["by_dataset"][ds] = {"seconds_per_section": median(sections(sub))}
        else:
            v, _ = all_values_fast(sub)
            v.pop("seconds_per_section")  # no section annotation outside SALAMI (NaN is no JSON)
            lo, hi, n = coverage(sub)
            out["by_dataset"][ds] = dict(v, coverage=[lo, hi], tracks=n)
    text = json.dumps(out, indent=2, sort_keys=True)
    if "--out" in args:
        open(args["--out"], "w").write(text + "\n")
    print(text)


if __name__ == "__main__":
    main(sys.argv[1:])
