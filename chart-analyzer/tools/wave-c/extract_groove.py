"""Groove MIDI (Magenta, CC BY 4.0): the truth of each recording that has audio, from its MIDI file.

`groove/src/groove/info.csv` lists the 1150 performances; the 1090 that have a WAV (the MIDI
rendered to audio) are the tracks. For each, writes `<root>/truth/groove/<name>.beats` (the grid of
the file's tempo map and time signature, position 1 at the downbeat: the MIDI is tempo-aligned to the
click, time 0 is the first beat) and `<name>.json` (`drum_onsets` by class, with the Roland TD-11
pitches of the Groove README, `meter`, `tempo_bpm`, `beat_type` (`beat` or `fill`) and `style`).
The group of a track is `drummer:session` (10 drummers, 3 sessions each at most).

usage: python3 -I extract_groove.py --root AUX_ROOT [--report FILE   (appends the pitch section of the R3 report)]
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
    drums = wc.drum_onsets(smf, extra=wc.TD11_EXTRA)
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
                 "time_signature": r["time_signature"], "style": r["style"], "beat_type": r["beat_type"]},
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


# Every pitch the Groove MIDI README ("Drum mapping") lists for the Roland TD-11, with its class.
TD11_TABLE = {
    36: "kick", 38: "snare", 40: "snare", 37: "snare",
    48: "tom", 50: "tom", 45: "tom", 47: "tom", 43: "tom", 58: "tom",
    46: "hat", 26: "hat", 42: "hat", 22: "hat", 44: "hat",
    49: "cymbal", 55: "cymbal", 57: "cymbal", 52: "cymbal", 51: "cymbal", 59: "cymbal", 53: "cymbal",
}


def pitch_report(root, report):
    """Appends to the R3 report the pitches Groove's performances use: the class each is given, the
    share the map leaves in `other`, and any pitch outside the TD-11 table."""
    import collections

    base = os.path.join(root, DATASET, "src", "groove")
    hist = collections.Counter()
    with open(os.path.join(base, "info.csv"), newline="", encoding="utf-8") as f:
        for r in csv.DictReader(f):
            if r["audio_filename"]:
                with open(os.path.join(base, r["midi_filename"]), "rb") as m:
                    for _on, _off, _ch, pitch, _v in wc.parse_smf(m.read())["notes"]:
                        hist[pitch] += 1
    table = {**wc.GM_DRUM_CLASS, **wc.TD11_EXTRA}
    total = sum(hist.values()) or 1
    by = collections.Counter()
    for p, c in hist.items():
        by[table.get(p, "other")] += c
    outside = {p: c for p, c in hist.items() if p not in TD11_TABLE}
    wrong = {p: (table.get(p, "other"), TD11_TABLE[p]) for p in hist if p in TD11_TABLE and table.get(p, "other") != TD11_TABLE[p]}
    lines = [
        "",
        "## Groove MIDI: the Roland TD-11 pitches (README \"Drum mapping\")",
        "",
        "Groove's performances are played on a Roland TD-11; the README maps its pitches. General MIDI has no drum at 22, 26 and 58, so `wc_common.TD11_EXTRA` adds them for Groove files only (22 and 26 are the hi-hat edge, 58 the third tom's rim).",
        "",
        f"- notes (the {len([1 for _ in hist])} pitches used): {total}; by class: { {k: round(v / total, 4) for k, v in by.most_common()} }",
        f"- pitches used, by count: {hist.most_common(25)}",
        f"- pitches the class table of this tool gives another class than the README: {wrong or 'none'}",
        f"- pitches outside the README table (class `other`): {sorted(outside.items()) or 'none'} = {round(sum(outside.values()) / total, 5)} of the notes",
        "",
    ]
    with open(report, "a", encoding="utf-8") as f:
        f.write("\n".join(lines))
    return by["other"] / total


def selftest():
    mid = wc.make_smf(
        480,
        [(0, "on", 36), (100, "off", 36), (480, "on", 38), (580, "off", 38), (480, "on", 42), (580, "off", 42), (960, "on", 77), (1000, "off", 77),
         (1440, "on", 26), (1450, "off", 26), (1920, "on", 58), (1930, "off", 58)],
        tempo=[(0, 500000)],
        timesig=[(0, 4, 2)],
    )
    drums, beats, meters, bpm = convert(mid)
    assert drums["kick"] == [0.0] and drums["snare"] == [0.5] and drums["other"] == [1.0]
    assert drums["hat"] == [0.5, 1.5] and drums["tom"] == [2.0], "the TD-11 hat edge (26) and tom rim (58)"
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
        truth = json.load(open(os.path.join(root, "truth", DATASET, r[0]["key"][7:] + ".json")))
        assert truth["meter"] == 4 and truth["beat_type"] == "beat"
    print("extract_groove selftest ok")


def main(argv):
    if "--selftest" in argv:
        return selftest()
    if "--root" not in argv:
        wc.die("usage: extract_groove.py --root AUX_ROOT | --selftest")
    root = argv[argv.index("--root") + 1]
    if "--report" in argv:
        print("groove other share:", pitch_report(root, argv[argv.index("--report") + 1]))
        return
    r = rows(root)
    print(f"groove: {len(r)} tracks with audio, {len({x['group'] for x in r})} drummer-sessions")


if __name__ == "__main__":
    main(sys.argv[1:])
