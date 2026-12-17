"""The track list of the melody-note fit of Wave C C2d (S12): three domains, dev splits only.

- `guitarset`: the `_solo` recordings of `aux-dev`; the truth is the note onsets of the six strings
  (`truth/guitarset/<name>.json`), a chord (onsets within 30 ms) one onset.
- `slakh`: the first `--slakh-tracks` tracks of `aux-dev` (in the order of
  `sha256("wc-c2d-slakh|" + key)`) that have a melody stem under the pre-registered rule below.
- `smd`: the SMD tracks of `P5-FOLDS.json` (the 25 dev tracks), truth `Start` of the `onsets_csv` of
  the frozen manifest, merged within 30 ms as `eval` merges it.

The melody stem rule (`C (routing)`, pre-registered in `P5-PARAMS.md#wc-c2d`), over the first
`--max-seconds` seconds of a mix, among the rendered pitched stems of the track:
1. near-monophonic: at most 10 % of the stem's notes start while the note before is still sounding
   by more than 50 ms;
2. active: the notes of the stem cover at least 30 % of the window;
3. of those, the stem with the highest median pitch (ties: the longer active time, then the name).
A track without such a stem is left out (and counted).

No track of `test` or `aux-holdout` is read: the rows come from the aux split (`aux-dev`) and the
`P5-FOLDS.json` dev tracks, and `note_calib` checks both against the guards again.

usage: python3 -I -B build_melody_tracks.py --aux-root DIR --aux-split F --aux-manifest F
           --manifest F --folds F --out FILE [--slakh-tracks 120] [--max-seconds 90]
       python3 -I -B build_melody_tracks.py --selftest
"""
import argparse
import hashlib
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "..", "chart-analyzer", "tools", "wave-c"))
import extract_slakh as sl  # noqa: E402
import wc_common as wc  # noqa: E402

MERGE = 0.03
NEAR_MONO = 0.10
OVERLAP = 0.05
ACTIVE = 0.30


def merge_close(times, gap=MERGE):
    out, cluster = [], []
    for t in sorted(times):
        if cluster and t - cluster[-1] > gap:
            out.append(sum(cluster) / len(cluster))
            cluster = []
        cluster.append(t)
    if cluster:
        out.append(sum(cluster) / len(cluster))
    return out


def fold_of(group):
    return int(hashlib.sha256(("wc-c2d-fold|" + group).encode()).hexdigest(), 16) % 5


def stem_stats(notes, window):
    """`(overlap share, active share, median pitch)` of `[(on, off, pitch)]` seconds, in `[0, window]`."""
    notes = sorted((on, off, p) for on, off, p in notes if on < window)
    if not notes:
        return 1.0, 0.0, 0
    over, end = 0, -1.0
    for on, off, _p in notes:
        if on < end - OVERLAP:
            over += 1
        end = max(end, off)
    active, lo, hi = 0.0, None, None
    for on, off, _p in notes:
        off = min(off, window)
        if hi is None or on > hi:
            if hi is not None:
                active += hi - lo
            lo, hi = on, off
        else:
            hi = max(hi, off)
    active += hi - lo
    pitches = sorted(p for _on, _off, p in notes)
    return over / len(notes), active / window, pitches[len(pitches) // 2]


def melody_stem(stems, window):
    """`(stem id, onsets)` of the melody stem under the rule, from `{sid: [(on, off, pitch)]}`."""
    best = None
    for sid, notes in sorted(stems.items()):
        over, active, pitch = stem_stats(notes, window)
        if over > NEAR_MONO or active < ACTIVE:
            continue
        key = (pitch, active)
        if best is None or key > best[0]:
            best = (key, sid, notes)
    if best is None:
        return None
    _key, sid, notes = best
    return sid, merge_close([on for on, _off, _p in notes if on <= window])


def slakh_melody(tdir, window):
    src = wc.parse_smf(open(os.path.join(tdir, "all_src.mid"), "rb").read())
    stems, _unrendered = sl.rendered_stems(tdir)
    if not stems:
        return None
    if src["division"] not in {smf["division"] for _st, smf in stems.values()}:
        src = dict(src, tempo=[], timesig=[])
    try:
        clock_smf, _origin = sl.shared_clock(stems, src)
    except sl.ClockConflict:
        return None
    clock = wc.Clock(clock_smf["tempo"], clock_smf["division"])
    pitched = {}
    for sid, (st, smf) in stems.items():
        if st.get("is_drum"):
            continue
        pitched[sid] = [
            (clock(on), clock(off), pitch) for on, off, _ch, pitch, _vel in smf["notes"]
        ]
    return melody_stem(pitched, window)


def smd_rows(folds, manifest):
    doc = json.load(open(folds, encoding="utf-8"))
    truth = {e["audio"]: e["onsets_csv"] for e in json.load(open(manifest, encoding="utf-8")) if "onsets_csv" in e}
    out = []
    for fold in doc["folds"]:
        for path in fold:
            if "/smd/" not in path:
                continue
            starts = []
            for line in open(truth[path], encoding="utf-8").read().splitlines()[1:]:
                try:
                    starts.append(float(line.split(";")[0]))
                except ValueError:
                    pass
            out.append(
                {
                    "corpus": "smd",
                    "key": path,
                    "audio": path,
                    "domain": "smd",
                    "group": path,
                    "fold": fold_of(path),
                    "truth": [round(t, 4) for t in merge_close(starts)],
                }
            )
    return out


def main(argv):
    ap = argparse.ArgumentParser()
    ap.add_argument("--aux-root")
    ap.add_argument("--aux-split")
    ap.add_argument("--aux-manifest")
    ap.add_argument("--manifest")
    ap.add_argument("--folds")
    ap.add_argument("--out")
    ap.add_argument("--slakh-tracks", type=int, default=120)
    ap.add_argument("--max-seconds", type=float, default=90.0)
    ap.add_argument("--selftest", action="store_true")
    a = ap.parse_args(argv)
    if a.selftest:
        return selftest()
    split = json.load(open(a.aux_split, encoding="utf-8"))["assignments"]
    rows = {r["key"]: r for r in json.load(open(a.aux_manifest, encoding="utf-8"))["rows"]}
    out, left_out = [], 0
    for key in sorted(k for k, v in split.items() if v == "aux-dev"):
        r = rows[key]
        if r["dataset"] == "guitarset" and key.endswith("_solo"):
            events = json.load(open(os.path.join(a.aux_root, r["truth"]["events"]), encoding="utf-8"))
            out.append(
                {
                    "corpus": "aux",
                    "key": key,
                    "audio": os.path.join(a.aux_root, r["audio"]),
                    "domain": "guitarset",
                    "group": r["group"],
                    "fold": fold_of(r["group"]),
                    "truth": [round(t, 4) for t in merge_close(events["note_onsets"])],
                }
            )
    slakh = sorted(
        (k for k, v in split.items() if v == "aux-dev" and rows[k]["dataset"] == "slakh2100"),
        key=lambda k: hashlib.sha256(("wc-c2d-slakh|" + k).encode()).hexdigest(),
    )
    taken = 0
    for key in slakh:
        if taken >= a.slakh_tracks:
            break
        r = rows[key]
        tdir = os.path.dirname(os.path.join(a.aux_root, r["audio"]))
        found = slakh_melody(tdir, a.max_seconds)
        if found is None or len(found[1]) < 8:
            left_out += 1
            continue
        sid, onsets = found
        taken += 1
        out.append(
            {
                "corpus": "aux",
                "key": key,
                "audio": os.path.join(a.aux_root, r["audio"]),
                "domain": "slakh",
                "group": r["group"],
                "fold": fold_of(r["group"]),
                "truth": [round(t, 4) for t in onsets],
                "stem": sid,
            }
        )
    out.extend(smd_rows(a.folds, a.manifest))
    with open(a.out, "w", encoding="utf-8") as f:
        json.dump(out, f)
    counts = {}
    for t in out:
        counts[t["domain"]] = counts.get(t["domain"], 0) + 1
    print(json.dumps({"tracks": counts, "slakh_without_melody_stem": left_out}))
    return 0


def selftest():
    # A monophonic lead (pitch 72), a chord pad, a bass (pitch 40) and a sparse stem.
    lead = [(i * 0.5, i * 0.5 + 0.4, 72) for i in range(40)]
    pad = [(i * 2.0, i * 2.0 + 2.0, p) for i in range(10) for p in (60, 64, 67)]
    bass = [(i * 0.5, i * 0.5 + 0.45, 40) for i in range(40)]
    sparse = [(1.0, 1.2, 80), (50.0, 50.2, 80)]
    sid, onsets = melody_stem({"S0": lead, "S1": pad, "S2": bass, "S3": sparse}, 20.0)
    assert sid == "S0" and len(onsets) == 40, (sid, len(onsets))
    over, active, pitch = stem_stats(pad, 20.0)
    assert over > NEAR_MONO and active > 0.9 and pitch in (60, 64, 67)
    assert melody_stem({"S1": pad, "S3": sparse}, 20.0) is None
    assert merge_close([1.0, 1.02, 2.0]) == [1.01, 2.0]
    assert fold_of("a") == fold_of("a") and 0 <= fold_of("b") < 5
    print("selftest ok")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
