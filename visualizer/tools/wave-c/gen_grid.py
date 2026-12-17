"""The pre-registered grids of Wave C C2d for `note_calib grid` (`P5-PARAMS.md#wc-c2d`).

A grid is the incumbent (`inc`, no `sets`) and the product of the multipliers of each field of the
group. Each point is labelled by its values, the point with every multiplier 1 included.

usage: python3 -I -B gen_grid.py GROUP OUT.json          (GROUP: g1, g2, g3)
       python3 -I -B gen_grid.py --selftest
"""
import itertools
import json
import sys

INCUMBENT = {
    "CHART_NOTE_MIN": 0.3,
    "NOTE_GAP": 0.1,
    "NOTE_RISE": 0.35,
    "NOTE_SLOW": 0.6,
    "LEVEL_ATTACK": 0.03,
    "LEVEL_RELEASE": 0.15,
    "LEVEL_AVERAGE": 5.0,
    "LIVE_HIT_MIN": 0.5,
    "FLUX_AVERAGE_SECONDS": 3.0,
    "ONSET_DECAY_SECONDS": 0.06,
    "PEAK_DECAY_SECONDS": 5.0,
    "MIN_PEAK": 3.0,
    "BAND_KICK_HIGH": 160.0,
    "BAND_SNARE_HIGH": 4000.0,
    "BAND_HAT_LOW": 5000.0,
}
WIDE = [0.25, 0.35, 0.5, 0.7, 1.0, 1.4, 2.0]
LEVEL = [0.25, 0.5, 1.0, 2.0, 4.0]
BAND = [0.5, 0.7, 1.0, 1.4, 2.0]
FIVE = [0.25, 0.5, 1.0, 2.0, 4.0]
GROUPS = {
    # C2e (S11): the edges of the three bands of `rhythm.rs::BANDS`; the three constants of the
    # normalisation and the hit threshold; the two decays.
    "d1": (["BAND_KICK_HIGH", "BAND_SNARE_HIGH", "BAND_HAT_LOW"], BAND),
    "d2": (["FLUX_AVERAGE_SECONDS", "MIN_PEAK", "LIVE_HIT_MIN"], None),
    "d3": (["ONSET_DECAY_SECONDS", "PEAK_DECAY_SECONDS"], FIVE),
    "g1": (["CHART_NOTE_MIN", "NOTE_GAP"], WIDE),
    "g2": (["NOTE_RISE", "NOTE_SLOW"], WIDE),
    "g3": (["LEVEL_ATTACK", "LEVEL_RELEASE", "LEVEL_AVERAGE"], LEVEL),
}
# The IEC 61672-1 time weightings as the fallback of `LEVEL_ATTACK` and `LEVEL_RELEASE`: I rises in
# 35 ms, F in 125 ms; the long average stays.
IEC = [
    {"LEVEL_ATTACK": 0.035, "LEVEL_RELEASE": 0.125},
    {"LEVEL_ATTACK": 0.035},
    {"LEVEL_RELEASE": 0.125},
]


def value(v):
    return float(f"{v:.6g}")


# The values of d2 (the hit threshold stays under 1, the top of the onset's scale).
D2 = {
    "FLUX_AVERAGE_SECONDS": [0.75, 1.5, 3.0, 6.0, 12.0],
    "MIN_PEAK": [1.5, 2.1, 3.0, 4.2, 6.0],
    "LIVE_HIT_MIN": [0.25, 0.35, 0.5, 0.7, 0.9],
}


def grid(group):
    fields, mults = GROUPS[group]
    points = [{"label": "inc", "sets": {}}]
    if mults is None:
        combos = itertools.product(*(D2[f] for f in fields))
        values = [dict(zip(fields, c)) for c in combos]
    else:
        values = [
            {f: value(INCUMBENT[f] * m) for f, m in zip(fields, combo)}
            for combo in itertools.product(mults, repeat=len(fields))
        ]
    for sets in values:
        label = ",".join(f"{f}={v:g}" for f, v in sets.items())
        points.append({"label": label, "sets": sets})
    if group == "g3":
        for sets in IEC:
            full = {f: value(INCUMBENT[f]) for f in GROUPS["g3"][0]}
            full.update(sets)
            label = "iec:" + ",".join(f"{f}={v:g}" for f, v in sets.items())
            points.append({"label": label, "sets": full})
    return {"points": points}


def main(argv):
    if argv == ["--selftest"]:
        assert len(grid("g1")["points"]) == 1 + 49
        assert len(grid("g3")["points"]) == 1 + 125 + 3
        assert grid("g2")["points"][1]["sets"] == {"NOTE_RISE": 0.0875, "NOTE_SLOW": 0.15}
        print("selftest ok")
        return 0
    json.dump(grid(argv[0]), open(argv[1], "w", encoding="utf-8"))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
