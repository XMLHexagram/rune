"""GuitarSet (Zenodo 3371780, CC BY 4.0): the truth of each recording, from its JAMS file.

For each `<name>.jams` that has a `<name>_mix.wav` beside it (the hexaphonic pickups mixed to mono),
writes `<root>/truth/guitarset/<name>.beats` (`time<TAB>position`, 1 at the downbeat) and
`<name>.json` (`note_onsets`, `meter`, `tempo_bpm`), and returns the manifest rows. The group of a
recording is its player (the two digits that start the name: 6 players).

usage: python3 -I extract_guitarset.py --root AUX_ROOT      (writes the truth, prints the counts)
       python3 -I extract_guitarset.py --selftest
"""
import json
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wc_common as wc  # noqa: E402

DATASET = "guitarset"


def convert_jams(doc):
    """`(beats, notes, meter, tempo)` of a parsed JAMS file: `beats` `[(t, position)]`, `notes` the
    sorted note onsets of the six strings, `meter` the beats per bar of the first bar, `tempo` the
    annotated bpm."""
    beats, notes, meter, tempo = [], [], None, None
    for a in doc["annotations"]:
        ns = a["namespace"]
        if ns == "beat_position":
            for d in a["data"]:
                beats.append((round(d["time"], 4), int(d["value"]["position"])))
                if meter is None:
                    meter = int(d["value"]["num_beats"])
        elif ns == "tempo" and a["data"]:
            tempo = float(a["data"][0]["value"])
        elif ns == "note_midi":
            notes.extend(round(d["time"], 4) for d in a["data"])
    beats.sort()
    return beats, sorted(set(notes)), meter, tempo


def rows(root):
    src = os.path.join(root, DATASET, "src")
    out_dir = os.path.join(root, "truth", DATASET)
    os.makedirs(out_dir, exist_ok=True)
    result = []
    for fn in sorted(os.listdir(src)):
        if not fn.endswith(".jams"):
            continue
        name = fn[: -len(".jams")]
        audio = os.path.join(src, f"{name}_mix.wav")
        if not os.path.isfile(audio):
            continue
        with open(os.path.join(src, fn), encoding="utf-8") as f:
            beats, notes, meter, tempo = convert_jams(json.load(f))
        wc.write_beats(os.path.join(out_dir, f"{name}.beats"), beats)
        events = {"note_onsets": notes, "meter": meter, "tempo_bpm": tempo or wc.tempo_bpm(beats)}
        wc.dump(events, os.path.join(out_dir, f"{name}.json"))
        result.append(
            {
                "key": f"{DATASET}:{name}",
                "dataset": DATASET,
                "audio": f"{DATASET}/src/{name}_mix.wav",
                "truth": {"beats": f"truth/{DATASET}/{name}.beats", "events": f"truth/{DATASET}/{name}.json"},
                "group": f"{DATASET}:player{name[:2]}",
                "license_tier": "L1",
                "truth_kind": "human",
            }
        )
    return result


def selftest():
    doc = {
        "annotations": [
            {"namespace": "beat_position", "data": [
                {"time": 0.0, "value": {"position": 1, "num_beats": 4}},
                {"time": 0.5, "value": {"position": 2, "num_beats": 4}},
            ]},
            {"namespace": "tempo", "data": [{"time": 0.0, "value": 120.0}]},
            {"namespace": "note_midi", "data": [{"time": 1.0, "value": 40.1}, {"time": 0.5, "value": 41.0}]},
            {"namespace": "note_midi", "data": [{"time": 1.0, "value": 52.0}]},
            {"namespace": "chord", "data": [{"time": 0.0, "value": "x"}]},
        ]
    }
    beats, notes, meter, tempo = convert_jams(doc)
    assert beats == [(0.0, 1), (0.5, 2)] and notes == [0.5, 1.0] and meter == 4 and tempo == 120.0
    with tempfile.TemporaryDirectory() as root:
        src = os.path.join(root, DATASET, "src")
        os.makedirs(src)
        json.dump(doc, open(os.path.join(src, "03_BN1-100-C_comp.jams"), "w"))
        open(os.path.join(src, "03_BN1-100-C_comp_mix.wav"), "wb").close()
        json.dump(doc, open(os.path.join(src, "04_SS1-100-C_solo.jams"), "w"))  # no audio: left out
        r = rows(root)
        assert len(r) == 1 and r[0]["key"] == "guitarset:03_BN1-100-C_comp" and r[0]["group"] == "guitarset:player03"
        text = open(os.path.join(root, "truth", DATASET, "03_BN1-100-C_comp.beats")).read()
        assert text == "0.0000\t1\n0.5000\t2\n"
        ev = json.load(open(os.path.join(root, "truth", DATASET, "03_BN1-100-C_comp.json")))
        assert ev["note_onsets"] == [0.5, 1.0] and ev["meter"] == 4
    print("extract_guitarset selftest ok")


def main(argv):
    if "--selftest" in argv:
        return selftest()
    if "--root" not in argv:
        wc.die("usage: extract_guitarset.py --root AUX_ROOT | --selftest")
    r = rows(argv[argv.index("--root") + 1])
    players = sorted({x["group"] for x in r})
    print(f"guitarset: {len(r)} recordings, {len(players)} players")


if __name__ == "__main__":
    main(sys.argv[1:])
