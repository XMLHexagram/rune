"""Checks heap-peak.txt (made by examples/heap_peak.rs): for every (track, mode) the exact peak
live heap of the new code (simd and scalar) is at most LIMIT bytes above the base commit's, and
each run is repeated with the same number.

usage: heap-check.py heap-peak.txt [LIMIT_BYTES=65536]
"""
import re
import sys

limit = int(sys.argv[2]) if len(sys.argv) > 2 else 65536
peaks = {}
for line in open(sys.argv[1]):
    m = re.match(r"(simd|scalar|base) (\S+) (chart|bundle) run\d+: peak_bytes=(\d+)", line)
    if m:
        peaks.setdefault((m[2], m[3]), {}).setdefault(m[1], []).append(int(m[4]))
bad = []
for key, sides in peaks.items():
    for side, v in sides.items():
        if len(set(v)) != 1:
            bad.append(f"{key} {side}: runs differ {v}")
    if "base" not in sides or "simd" not in sides or "scalar" not in sides:
        bad.append(f"{key}: a side is missing")
        continue
    for side in ("simd", "scalar"):
        d = sides[side][0] - sides["base"][0]
        print(f"{key[0]} {key[1]} {side}: {d:+d} bytes against base")
        if d > limit:
            bad.append(f"{key} {side}: +{d} bytes > {limit}")
if not peaks:
    bad.append("no rows")
print("problems:", bad if bad else "none")
sys.exit(1 if bad else 0)
