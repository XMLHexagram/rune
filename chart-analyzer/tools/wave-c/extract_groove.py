"""Groove MIDI (Magenta, CC BY 4.0): the truth of each recording that has audio, from its MIDI file.

`groove/src/groove/info.csv` lists the 1150 performances; the 1090 that have a WAV (the MIDI
rendered to audio) are the tracks. For each, writes `<root>/truth/groove/<name>.beats` (the grid of
the file's tempo map and time signature, position 1 at the downbeat: the MIDI is tempo-aligned to the
click, time 0 is the first beat) and `<name>.json` (`drum_onsets` by class, `meter`, `tempo_bpm`).
The group of a track is `drummer:session` (10 drummers, 3 sessions each at most).

usage: python3 -I extract_groove.py --root AUX_ROOT
       python3 -I extract_groove.py --selftest
"""
import csv
import json
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wc_common as wc  # noqa: E402

DATASET = "groove"


def convert(midi_bytes):
    """`(drums, beats, meters, tempo)` of one MIDI file: the drum onsets by class, the beat grid,
    the beats per bar and the bpm of the first tempo."""
    smf = wc.parse_smf(midi_bytes)
    drums = wc.drum_onsets(smf)
    beats, meters = wc.beat_grid(smf)
    first = smf["tempo"][0][1] if smf["tempo"] else 500000
    return drums, beats, meters, round(60e6 / first, 3)


def _name(midi_filename):
    return os.path.splitext(midi_filename)[0].replace("/", "_")


def rows(root):
    base = os.path.join(root, DATASET, "src", "groove")
    out_dir = os.path.join(root, "truth", DATASET)
    os.makedirs(out_dir, exist_ok=True)
    result = []
    with open(os.path.join(base, "info.csv"), newline="", encoding="utf-8") as f:
        for r in csv.DictReader(f):
            if not r["audio_filename"]:
                continue
            name = _name(r["midi_filename"])
            with open(os.path.join(base, r["midi_filename"]), "rb") as m:
                drums, beats, meters, bpm = convert(m.read())
            wc.write_beats(os.path.join(out_dir, f"{name}.beats"), beats)
            wc.dump(
                {"drum_onsets": drums, "meter": meters[0], "meters": meters, "tempo_bpm": bpm,
                 "time_signature": r["time_signature"], "style": r["style"]},
                os.path.join(out_dir, f"{name}.json"),
            )
            result.append(
                {
                    "key": f"{DATASET}:{name}",
                    "dataset": DATASET,
                    "audio": f"{DATASET}/src/groove/{r['audio_filename']}",
                    "truth": {"beats": f"truth/{DATASET}/{name}.beats", "events": f"truth/{DATASET}/{name}.json"},
                    "group": f"{DATASET}:{r['session']}",
                    "license_tier": "L1",
                    "truth_kind": "exact-synth",
                }
            )
    return result


def selftest():
    mid = wc.make_smf(
        480,
        [(0, "on", 36), (100, "off", 36), (480, "on", 38), (580, "off", 38), (480, "on", 42), (580, "off", 42), (960, "on", 77), (1000, "off", 77)],
        tempo=[(0, 500000)],
        timesig=[(0, 4, 2)],
    )
    drums, beats, meters, bpm = convert(mid)
    assert drums["kick"] == [0.0] and drums["snare"] == [0.5] and drums["hat"] == [0.5] and drums["other"] == [1.0]
    assert meters == [4] and bpm == 120.0 and beats[0] == (0.0, 1)
    with tempfile.TemporaryDirectory() as root:
        base = os.path.join(root, DATASET, "src", "groove", "drummer1", "session1")
        os.makedirs(base)
        open(os.path.join(base, "1_funk_120_beat_4-4.mid"), "wb").write(mid)
        open(os.path.join(root, DATASET, "src", "groove", "info.csv"), "w").write(
            "drummer,session,id,style,bpm,beat_type,time_signature,midi_filename,audio_filename,duration,split\n"
            "drummer1,drummer1/session1,1,funk,120,beat,4-4,drummer1/session1/1_funk_120_beat_4-4.mid,drummer1/session1/1_funk_120_beat_4-4.wav,2.0,train\n"
            "drummer1,drummer1/session1,2,funk,120,beat,4-4,drummer1/session1/2_x.mid,,2.0,train\n"
        )
        r = rows(root)
        assert len(r) == 1 and r[0]["group"] == "groove:drummer1/session1" and r[0]["key"].startswith("groove:drummer1_session1_1_")
        assert json.load(open(os.path.join(root, "truth", DATASET, r[0]["key"][7:] + ".json")))["meter"] == 4
    print("extract_groove selftest ok")


def main(argv):
    if "--selftest" in argv:
        return selftest()
    if "--root" not in argv:
        wc.die("usage: extract_groove.py --root AUX_ROOT | --selftest")
    r = rows(argv[argv.index("--root") + 1])
    print(f"groove: {len(r)} tracks with audio, {len({x['group'] for x in r})} drummer-sessions")


if __name__ == "__main__":
    main(sys.argv[1:])
