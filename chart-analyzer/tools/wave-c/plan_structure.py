#!/usr/bin/env python3
"""Structural check of a non-strict `plan_eval compare` report (Wave C C1b).

C1b changes the live signals on purpose (the tempo share, the lock edge, the clock ease, the level
distribution), so the plan of the scenes (which reads them) is not byte-equal to the base's and the
`--strict` compare cannot pass. What may not change is the structure: every track is paired and none is
missing or failed, the grid beats of the charts are all unchanged, and the hits, the strong hits and
the cut-and-hit statistics of every cell do not move (`KS(hit)`, `hits/min`, `hits max/s`,
`strong/min`, `r(intensity)` all 0.000). The expected movements (`tempo`, `locked`, the level
changes) are reported, not asserted.

usage: plan_structure.py REPORT.md [REPORT.md ...] [--expect N]    (default N 864)
       plan_structure.py --selftest
"""
import re
import sys

ZERO_COLUMNS = ["KS(hit) mean", "hits/min", "hits max/s", "strong/min", "r(intensity)"]
# `--live-moves` (CP3: C1c, C1d and C1e): the live tracker's hop, window and gate change on purpose, so the
# hits of the plan move a little. The counts stay inside these bounds (set after the first CP3 run, from its
# largest cell moves 0.019, 2.54, 0.40, 0.09 with room, so they are a sanity bound and no pre-registered
# margin); the grid beats and the pairing are held exactly, and `r(intensity)` does not move.
LIVE_BOUNDS = {"KS(hit) mean": 0.05, "hits/min": 5.0, "hits max/s": 1.0, "strong/min": 0.5, "r(intensity)": 5e-4}


def cell_value(text):
    m = re.match(r"\s*([+-]?\d+(?:\.\d+)?)", text)
    return float(m.group(1)) if m else None


def check(md, expect, bounds=None):
    problems = []
    paired = re.search(r"tracks paired: (\d+); missing or failed in the new run: (\d+)", md)
    if not paired:
        return ["no `tracks paired` line"]
    if int(paired.group(1)) != expect:
        problems.append(f"{paired.group(1)} tracks paired, {expect} expected")
    if int(paired.group(2)) != 0:
        problems.append(f"{paired.group(2)} tracks missing or failed")
    same = re.search(r"Grid beats unchanged[^:]*: (\d+) tracks", md)
    changed = re.search(r"Grid beats changed: (\d+) tracks", md)
    if not same or not changed:
        problems.append("no grid beats lines")
    else:
        if int(same.group(1)) != expect:
            problems.append(f"grid beats unchanged in {same.group(1)} tracks, {expect} expected")
        if int(changed.group(1)) != 0:
            problems.append(f"grid beats changed in {changed.group(1)} tracks")
    rows = [line for line in md.split("\n") if line.startswith("|")]
    header = next((r for r in rows if r.startswith("| cell")), None)
    if header is None:
        return problems + ["no table"]
    names = [c.strip() for c in header.strip().strip("|").split("|")]
    index = [names.index(c) for c in ZERO_COLUMNS]
    cells = 0
    for row in rows:
        parts = [c.strip() for c in row.strip().strip("|").split("|")]
        if len(parts) != len(names) or parts[0] in ("cell", "---") or set(parts[0]) <= set("-:"):
            continue
        cells += 1
        for i in index:
            v = cell_value(parts[i])
            if v is None or abs(v) >= (bounds[names[i]] if bounds else 5e-4):
                problems.append(f"{parts[0]}: {names[i]} is {parts[i]}")
    if cells == 0:
        problems.append("no cell rows")
    return problems


def selftest():
    good = ("- tracks paired: 3; missing or failed in the new run: 0; x.\n"
            "- **Tempo gate.** Grid beats unchanged (same): 3 tracks, `t`. Grid beats changed: 0 tracks, `t`.\n"
            "| cell | n | KS(hit) mean | hits/min | hits max/s | strong/min | r(intensity) |\n"
            "|---|---:|---:|---:|---:|---:|---:|\n"
            "| a | 3 | 0.0000 | +0.000 | +0.000 (n<4) | -0.000 * | +0.000 |\n")
    assert check(good, 3) == [], check(good, 3)
    assert check(good.replace("0.0000 | +0.000 |", "0.0100 | +0.000 |"), 3)
    assert check(good.replace("missing or failed in the new run: 0", "missing or failed in the new run: 1"), 3)
    assert check(good.replace("changed: 0 tracks", "changed: 1 tracks"), 3)
    assert check(good, 4)
    moved = good.replace("0.0000 | +0.000 |", "0.0100 | +0.300 |")
    assert check(moved, 3) and check(moved, 3, LIVE_BOUNDS) == []
    assert check(good.replace("0.0000 | +0.000 |", "0.0100 | +9.000 |"), 3, LIVE_BOUNDS)
    print("selftest ok")


def main(argv):
    if argv[1:2] == ["--selftest"]:
        selftest()
        return 0
    expect = 864
    if "--expect" in argv:
        i = argv.index("--expect")
        expect = int(argv[i + 1])
        del argv[i:i + 2]
    bounds = None
    if "--live-moves" in argv:
        argv.remove("--live-moves")
        bounds = LIVE_BOUNDS
    bad = 0
    for path in argv[1:]:
        problems = check(open(path).read(), expect, bounds)
        print(path, "OK" if not problems else "FAIL")
        for p in problems:
            print("  ", p)
        bad += bool(problems)
    return 1 if bad or len(argv) < 2 else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
