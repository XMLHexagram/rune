"""The track list of the live drum-onset fit of Wave C C2e (S11), `aux-dev` only.

- `groove`: the first `--groove-tracks` Groove MIDI tracks of `aux-dev` in the order of
  `sha256("wc-c2e-groove|" + key)` that have at least 8 kick or snare onsets in the window.
- `slakh`: the first `--slakh-tracks` Slakh tracks in the order of `sha256("wc-c2e-slakh|" + key)` with at
  least 20 drum onsets (kick, snare or hat) in the window; the truth is the drum stems' onsets and the audio
  is the full mix.
- `guitarset`: the first `--real-tracks` GuitarSet recordings of `aux-dev` (hash order). They have no
  drums: their truth is empty, and the hits the tracker makes on them are false alarms, the non-inferiority
  check on real recordings.

Truth: `drum_onsets` of the aux truth file by class (`kick`, `snare`, `hat`, and `union` of all classes
merged within 20 ms), the first `--max-seconds` seconds. No track of `test` or `aux-holdout` is read.

usage: python3 -I -B build_drum_tracks.py --aux-root DIR --aux-split F --aux-manifest F --out FILE
           [--groove-tracks 120] [--slakh-tracks 120] [--real-tracks 60] [--max-seconds 90]
       python3 -I -B build_drum_tracks.py --selftest
"""
import argparse
import hashlib
import json
import os
import sys

CLASSES = ("kick", "snare", "hat")


def fold_of(group):
    return int(hashlib.sha256(("wc-c2d-fold|" + group).encode()).hexdigest(), 16) % 5


def merge_close(times, gap):
    out, cluster = [], []
    for t in sorted(times):
        if cluster and t - cluster[-1] > gap:
            out.append(sum(cluster) / len(cluster))
            cluster = []
        cluster.append(t)
    if cluster:
        out.append(sum(cluster) / len(cluster))
    return out


def truth_of(drums, window):
    cut = lambda v: [round(t, 4) for t in v if t <= window]  # noqa: E731
    out = {c: cut(drums.get(c, [])) for c in CLASSES}
    everything = [t for v in drums.values() for t in v if t <= window]
    out["union"] = [round(t, 4) for t in merge_close(everything, 0.02)]
    return out


def order(key, tag):
    return hashlib.sha256((tag + key).encode()).hexdigest()


def main(argv):
    ap = argparse.ArgumentParser()
    ap.add_argument("--aux-root")
    ap.add_argument("--aux-split")
    ap.add_argument("--aux-manifest")
    ap.add_argument("--out")
    ap.add_argument("--groove-tracks", type=int, default=120)
    ap.add_argument("--slakh-tracks", type=int, default=120)
    ap.add_argument("--real-tracks", type=int, default=60)
    ap.add_argument("--max-seconds", type=float, default=90.0)
    ap.add_argument("--selftest", action="store_true")
    a = ap.parse_args(argv)
    if a.selftest:
        return selftest()
    split = json.load(open(a.aux_split, encoding="utf-8"))["assignments"]
    rows = {r["key"]: r for r in json.load(open(a.aux_manifest, encoding="utf-8"))["rows"]}
    out = []

    def add(dataset, tag, domain, limit, ok):
        keys = sorted(
            (k for k, v in split.items() if v == "aux-dev" and rows[k]["dataset"] == dataset),
            key=lambda k: order(k, tag),
        )
        taken = 0
        for key in keys:
            if taken >= limit:
                break
            r = rows[key]
            events = json.load(open(os.path.join(a.aux_root, r["truth"]["events"]), encoding="utf-8"))
            truth = truth_of(events.get("drum_onsets", {}), a.max_seconds)
            if not ok(truth):
                continue
            taken += 1
            out.append(
                {
                    "corpus": "aux",
                    "key": key,
                    "audio": os.path.join(a.aux_root, r["audio"]),
                    "domain": domain,
                    "group": r["group"],
                    "fold": fold_of(r["group"]),
                    "truth": truth,
                }
            )

    add("groove", "wc-c2e-groove|", "groove", a.groove_tracks,
        lambda t: len(t["kick"]) + len(t["snare"]) >= 8)
    add("slakh2100", "wc-c2e-slakh|", "slakh", a.slakh_tracks,
        lambda t: len(t["kick"]) + len(t["snare"]) + len(t["hat"]) >= 20)
    add("guitarset", "wc-c2e-real|", "guitarset", a.real_tracks, lambda t: True)
    for t in out:
        if t["domain"] == "guitarset":
            t["truth"] = {c: [] for c in (*CLASSES, "union")}
    with open(a.out, "w", encoding="utf-8") as f:
        json.dump(out, f)
    counts = {}
    for t in out:
        counts[t["domain"]] = counts.get(t["domain"], 0) + 1
    print(json.dumps({"tracks": counts}))
    return 0


def selftest():
    t = truth_of({"kick": [1.0, 100.0], "snare": [1.01, 2.0], "hat": [], "tom": [3.0]}, 90.0)
    assert t["kick"] == [1.0] and t["snare"] == [1.01, 2.0] and t["hat"] == []
    assert t["union"] == [1.005, 2.0, 3.0], t["union"]
    assert 0 <= fold_of("g") < 5
    print("selftest ok")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
