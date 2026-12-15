"""Summarise rss-scan.tsv: the median peak RSS of each track before and after, the saving, the
slope of the saving against the track's length (MB per minute), and the checks of the gate:
no track's peak rises by more than max(1 MB, 2 %), and the answer of every run is the same.

usage: rss-summary.py rss-scan.tsv durations.json
"""
import json
import statistics
import sys

MB = 1024 * 1024
rows = [l.rstrip("\n").split("\t") for l in open(sys.argv[1]) if l.strip()]
dur = json.load(open(sys.argv[2]))
by = {}
for track, which, run, rss, wall, bits in rows:
    by.setdefault(track, {}).setdefault(which, []).append((int(rss), float(wall), bits))

lines = ["| track | minutes | base MB | new MB | saved MB | saved % | same answer |", "|---|---|---|---|---|---|---|"]
xs, ys = [], []
bad = []
for track, sides in by.items():
    b = statistics.median(r for r, _, _ in sides.get("base", [(0, 0, "")]))
    n = statistics.median(r for r, _, _ in sides.get("new", [(0, 0, "")]))
    minutes = dur.get(track, 0) / 60.0
    same = {x[2] for x in sides.get("base", [])} == {x[2] for x in sides.get("new", [])} and len({x[2] for x in sides.get("base", [])}) == 1
    saved = (b - n) / MB
    xs.append(minutes)
    ys.append(saved)
    if n > b + max(MB, 0.02 * b):
        bad.append(track)
    name = track.rsplit("/", 1)[-1]
    lines.append(f"| {name} | {minutes:.2f} | {b / MB:.1f} | {n / MB:.1f} | {saved:.1f} | {100 * (b - n) / b if b else 0:.1f} | {'yes' if same else 'NO'} |")

mx, my = statistics.fmean(xs), statistics.fmean(ys)
sxx = sum((x - mx) ** 2 for x in xs)
slope = sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / sxx if sxx else 0.0
icpt = my - slope * mx
longest = max(by, key=lambda t: dur.get(t, 0))
lb = statistics.median(r for r, _, _ in by[longest]["base"]) / MB
ln = statistics.median(r for r, _, _ in by[longest]["new"]) / MB
print("# I-rss-scan\n")
print("\n".join(lines))
print(f"\nSaving slope: {slope:.2f} MB per minute of audio (intercept {icpt:.1f} MB), {len(by)} tracks.")
print(f"Longest track ({longest.rsplit('/', 1)[-1]}, {dur.get(longest, 0) / 60:.1f} min): {lb:.1f} MB -> {ln:.1f} MB ({lb - ln:.1f} MB, {100 * (lb - ln) / lb:.1f} %).")
print(f"Tracks whose peak rose beyond max(1 MB, 2 %): {bad if bad else 'none'}.")
sys.exit(1 if bad else 0)
