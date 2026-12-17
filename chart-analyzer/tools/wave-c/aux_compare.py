#!/usr/bin/env python3
"""The aux-dev run of a head against the base's (Wave C CP3): no metric may fall.

usage: aux_compare.py BASE_TRACKS.jsonl HEAD_TRACKS.jsonl [--md FILE]    (exit 1 on a failing rule)
       aux_compare.py --selftest

The rows are paired by `key`. For each dataset and each score the mean paired difference (head minus
base) is reported with a bootstrap 95 % interval over `group`s (B = 2000, fixed seed); a rule fails
when the lower bound is under -0.01 (the margin of the dev compare's R1). A track missing from the head
fails too. The split is whatever the two files hold: `aux-holdout` is never given here.
"""
import json
import random
import sys

SCORES = ["acc1", "acc2", "beat_f", "meter_ok", "meter_brier", "meter_logloss",
          "drum_f_kick", "drum_f_snare", "drum_f_hat", "drum_f_union", "note_f_harmonic", "note_f_union"]
LOWER_IS_BETTER = {"meter_brier", "meter_logloss"}
MARGIN = 0.01
B = 2000
SEED = 20261216


def rows(path):
    out = {}
    for line in open(path):
        if line.strip():
            r = json.loads(line)
            out[r["key"]] = r
    return out


def interval(pairs, rnd):
    """Bootstrap 95 % interval of the mean of `[(group, diff)]` over groups."""
    groups = {}
    for g, d in pairs:
        groups.setdefault(g, []).append(d)
    keys = sorted(groups)
    s = {k: (sum(groups[k]), len(groups[k])) for k in keys}
    draws = []
    for _ in range(B):
        tot = n = 0
        for _ in keys:
            a, c = s[keys[rnd.randrange(len(keys))]]
            tot += a
            n += c
        draws.append(tot / n)
    draws.sort()
    return draws[int(0.025 * B)], draws[int(0.975 * B) - 1]


def compare(base, head):
    problems, lines = [], []
    missing = sorted(set(base) - set(head))
    if missing:
        problems.append(f"{len(missing)} tracks missing in the head, first {missing[0]}")
    rnd = random.Random(SEED)
    datasets = sorted({r["dataset"] for r in base.values()})
    lines.append("| dataset | score | n | mean diff | 95 % interval | rule |")
    lines.append("|---|---|---|---|---|---|")
    for ds in datasets:
        for sc in SCORES:
            pairs = []
            for k, b in base.items():
                h = head.get(k)
                if b["dataset"] != ds or h is None or sc not in b or sc not in h:
                    continue
                d = h[sc] - b[sc]
                pairs.append((b["group"], -d if sc in LOWER_IS_BETTER else d))
            if not pairs:
                continue
            lo, hi = interval(pairs, rnd)
            mean = sum(d for _, d in pairs) / len(pairs)
            ok = lo >= -MARGIN
            lines.append(f"| {ds} | {sc} | {len(pairs)} | {mean:+.4f} | [{lo:+.4f}, {hi:+.4f}] | {'ok' if ok else 'FAIL'} |")
            if not ok:
                problems.append(f"{ds}/{sc}: the lower bound {lo:+.4f} is beyond the margin {MARGIN}")
    return problems, lines


def selftest():
    base = {f"k{i}": {"key": f"k{i}", "dataset": "d", "group": f"g{i % 5}", "acc1": 1.0, "beat_f": 0.5} for i in range(40)}
    same = {k: dict(v) for k, v in base.items()}
    p, _ = compare(base, same)
    assert not p, p
    worse = {k: dict(v, beat_f=0.4) for k, v in base.items()}
    p, _ = compare(base, worse)
    assert any("beat_f" in x for x in p), p
    short = {k: v for k, v in list(same.items())[:-1]}
    p, _ = compare(base, short)
    assert any("missing" in x for x in p), p
    print("selftest ok")


def main(argv):
    if "--selftest" in argv:
        return selftest()
    paths = [a for a in argv if not a.startswith("--")]
    md = argv[argv.index("--md") + 1] if "--md" in argv else None
    if md:
        paths.remove(md)
    if len(paths) != 2:
        sys.exit(__doc__)
    problems, lines = compare(rows(paths[0]), rows(paths[1]))
    text = "\n".join(lines + [""] + [f"FAIL {p}" for p in problems] + [f"RESULT: {'FAIL' if problems else 'PASS'}"])
    if md:
        open(md, "w").write(text + "\n")
    print(text)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]) or 0)
