"""Summarise rss-scan.tsv: the median peak RSS of each track before and after, the saving, the
slope of the saving against the track's length (MB per minute), and the checks of the gate:
no track's peak rises by more than max(1 MB, 2 %), the answer of every run is the same, and the
table is whole (each track has the same number of runs on both sides, no run failed, no peak is
zero, no answer is missing). Exit status 1 when any check fails.

usage: rss-summary.py rss-scan.tsv durations.json
       rss-summary.py --self-check
"""
import json
import statistics
import sys

MB = 1024 * 1024


def summarise(rows, dur):
    """rows: (track, which, run, rss, wall, bits) strings. Returns (report text, problems)."""
    by = {}
    for track, which, run, rss, wall, bits in rows:
        by.setdefault(track, {}).setdefault(which, []).append((int(rss), float(wall), bits))
    problems = []
    if not by:
        return "# I-rss-scan\n\nno rows.\n", ["no rows"]
    lines = ["| track | minutes | base MB | new MB | saved MB | saved % | same answer |", "|---|---|---|---|---|---|---|"]
    xs, ys = [], []
    for track, sides in by.items():
        name = track.rsplit("/", 1)[-1]
        for w in ("base", "new"):
            rs = sides.get(w, [])
            if not rs:
                problems.append(f"{name}: no {w} rows")
            elif any(r == 0 for r, _, _ in rs):
                problems.append(f"{name}: a {w} run has no peak RSS (the process failed)")
            elif any(b == "none" for _, _, b in rs):
                problems.append(f"{name}: a {w} run has no answer")
        if len(sides.get("base", [])) != len(sides.get("new", [])):
            problems.append(f"{name}: base and new have different run counts")
        if not sides.get("base") or not sides.get("new"):
            continue
        b = statistics.median(r for r, _, _ in sides["base"])
        n = statistics.median(r for r, _, _ in sides["new"])
        minutes = dur.get(track, 0) / 60.0
        answers = {x[2] for x in sides["base"]} | {x[2] for x in sides["new"]}
        same = len(answers) == 1 and "none" not in answers
        if not same:
            problems.append(f"{name}: the answers differ")
        saved = (b - n) / MB
        xs.append(minutes)
        ys.append(saved)
        if n > b + max(MB, 0.02 * b):
            problems.append(f"{name}: peak rose beyond max(1 MB, 2 %)")
        lines.append(f"| {name} | {minutes:.2f} | {b / MB:.1f} | {n / MB:.1f} | {saved:.1f} | {100 * (b - n) / b if b else 0:.1f} | {'yes' if same else 'NO'} |")
    out = ["# I-rss-scan\n", "\n".join(lines)]
    if xs:
        mx, my = statistics.fmean(xs), statistics.fmean(ys)
        sxx = sum((x - mx) ** 2 for x in xs)
        slope = sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / sxx if sxx else 0.0
        icpt = my - slope * mx
        out.append(f"\nSaving slope: {slope:.2f} MB per minute of audio (intercept {icpt:.1f} MB), {len(by)} tracks.")
        full = [t for t in by if by[t].get("base") and by[t].get("new")]
        if full:
            longest = max(full, key=lambda t: dur.get(t, 0))
            lb = statistics.median(r for r, _, _ in by[longest]["base"]) / MB
            ln = statistics.median(r for r, _, _ in by[longest]["new"]) / MB
            out.append(f"Longest track ({longest.rsplit('/', 1)[-1]}, {dur.get(longest, 0) / 60:.1f} min): {lb:.1f} MB -> {ln:.1f} MB ({lb - ln:.1f} MB, {100 * (lb - ln) / lb:.1f} %).")
    out.append(f"Problems: {problems if problems else 'none'}.")
    return "\n".join(out), problems


def self_check():
    g = 100 * MB

    def rows(base=(g, g), new=(g - 10 * MB, g - 10 * MB), bb=("a", "a"), nb=("a", "a")):
        r = []
        for i, (v, b) in enumerate(zip(base, bb)):
            r.append(("t1", "base", str(i), str(v), "1.0", b))
        for i, (v, b) in enumerate(zip(new, nb)):
            r.append(("t1", "new", str(i), str(v), "1.0", b))
        return r

    dur = {"t1": 120.0}
    cases = [
        ("good", rows(), True),
        ("a rise", rows(new=(g + 5 * MB, g + 5 * MB)), False),
        ("a failed process (zero RSS)", rows(new=(0, g)), False),
        ("a missing answer", rows(nb=("none", "a")), False),
        ("answers differ", rows(nb=("b", "b")), False),
        ("answers differ between runs", rows(bb=("a", "b"), nb=("a", "b")), False),
        ("missing new rows", [r for r in rows() if r[1] == "base"], False),
        ("uneven runs", rows(new=(g,)), False),
        ("no rows", [], False),
    ]
    bad = []
    for name, r, ok in cases:
        _, problems = summarise(r, dur)
        if (not problems) != ok:
            bad.append(name)
    if bad:
        print("self-check FAILED:", bad)
        return 1
    print(f"self-check ok: {len(cases)} cases")
    return 0


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-check"]:
        sys.exit(self_check())
    rows = [l.rstrip("\n").split("\t") for l in open(sys.argv[1]) if l.strip()]
    dur = json.load(open(sys.argv[2]))
    report, problems = summarise(rows, dur)
    print(report)
    sys.exit(1 if problems else 0)
