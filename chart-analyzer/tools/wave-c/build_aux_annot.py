"""`aux-annot.json`: the annotation-only corpus of Wave C (S5 and S7 normalisations), 70/30 by group.

Sources (both licences are L1, design R4): the Beat This! annotations (MIT; `.beats` files of 16
datasets) and the SALAMI annotations (CC0; `DDMAL/salami-data-public`). Only annotations are used;
no audio is read or needed.

Leak guard (design 5.2): every annotation whose recording is a test track of the frozen split is
dropped. Both sides are put in one track key (`wc_common.track_key`: the file name without its
kind of extension, lower case, runs of other characters one `_`; the Beat This! names are first
stripped of their `<dataset>_` prefix). The generator counts the dropped annotations of each
dataset it shares with the frozen manifest and **asserts that the count is the number of test
tracks of that dataset** (a mapping that missed or matched too much fails the whole run). Only
integers are printed or written: no test track name leaves this program. The Rust guard
(`open_aux_annot`) repeats the comparison with its own count whenever the file is opened.

usage: python3 -I build_aux_annot.py --beat-this DIR --salami DIR --manifest FILE --split-file FILE --out FILE
       python3 -I build_aux_annot.py --selftest
"""
import csv
import json
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wc_common as wc  # noqa: E402

BEAT_THIS = "beat_this"
SALAMI = "salami"


def test_keys(manifest, split, manifest_sha, split_sha, pinned):
    """`{dataset: set(track_key)}` of the frozen test tracks, after the two files are checked
    against the pinned hashes. Nothing printed or returned names a track outside this set."""
    if (manifest_sha, split_sha) != pinned:
        wc.die("the manifest or the split file is not the pinned one")
    audio_dataset = {r["audio"]: r["dataset"] for r in manifest}
    out = {}
    for audio, s in split["assignments"].items():
        if s == "test" and audio in audio_dataset:
            out.setdefault(audio_dataset[audio], set()).add(wc.track_key(audio))
    return out


def read_beats(path):
    beats = []
    for line in open(path, encoding="utf-8"):
        parts = line.split()
        if not parts:
            continue
        pos = int(float(parts[1])) if len(parts) > 1 else None
        beats.append([round(float(parts[0]), 3), pos])
    return beats


def beat_this_entries(root):
    """`[(dataset, name, body)]` of every `.beats` file under `<root>/<dataset>/annotations/beats`."""
    out = []
    for ds in sorted(os.listdir(root)):
        d = os.path.join(root, ds, "annotations", "beats")
        if not os.path.isdir(d):
            continue
        info = {}
        ip = os.path.join(root, ds, "info.json")
        if os.path.isfile(ip):
            info = json.load(open(ip))
        for fn in sorted(os.listdir(d)):
            if not fn.endswith(".beats"):
                continue
            stem = fn[: -len(".beats")]
            name = stem[len(ds) + 1 :] if stem.startswith(ds + "_") else stem
            beats = read_beats(os.path.join(d, fn))
            out.append((ds, name, {"beats": beats, "has_downbeats": bool(info.get("has_downbeats", False))}))
    return out


def beat_this_group(ds, name):
    """The group of a Beat This! annotation: the recordings of one piece, drummer-session or player
    share one (ASAP performances of one piece; Groove MIDI drummer and session; GuitarSet player)."""
    if ds == "asap":
        return f"asap:{name.rsplit('_', 1)[0]}"
    if ds == "groove_midi":
        return "groove_midi:" + "_".join(name.split("_")[:2])
    if ds == "guitarset":
        return f"guitarset:{name[:2]}"
    return f"{ds}:{name}"


def read_segments(path):
    out = []
    if os.path.isfile(path):
        for line in open(path, encoding="utf-8"):
            parts = line.rstrip("\n").split("\t")
            if len(parts) >= 2:
                out.append([round(float(parts[0]), 3), parts[1]])
    return out


def salami_entries(root):
    meta = os.path.join(root, "metadata", "metadata.csv")
    out = []
    with open(meta, newline="", encoding="utf-8") as f:
        for r in csv.DictReader(f):
            if r["SONG_WAS_DISCARDED_FLAG"].strip().upper() == "TRUE":
                continue
            sid = r["SONG_ID"].strip()
            parsed = os.path.join(root, "annotations", sid, "parsed")
            if not os.path.isdir(parsed):
                continue
            body = {"source": r["SOURCE"], "class": r["CLASS"], "genre": r["GENRE"], "duration": float(r["SONG_DURATION"] or 0)}
            for n in ("1", "2"):
                for kind in ("uppercase", "lowercase", "functions"):
                    seg = read_segments(os.path.join(parsed, f"textfile{n}_{kind}.txt"))
                    if seg:
                        body[f"a{n}_{kind}"] = seg
            sil = []
            fun = body.get("a1_functions", [])
            for i, (t, label) in enumerate(fun):
                if label == "Silence" and i + 1 < len(fun):
                    sil.append([t, fun[i + 1][0]])
            body["silence"] = sil
            artist = r["ARTIST"].strip()
            out.append(("salami", sid, body, f"salami:{artist}" if artist else f"salami:song{sid}"))
    return out


def check_excluded(dropped, counts, datasets):
    """The assertion of the design: for each dataset the annotation sources share with the frozen
    manifest, the dropped annotations are as many as its test tracks. Integers only."""
    for ds in sorted(datasets):
        want = len(counts.get(ds, ()))
        if dropped.get(ds, 0) != want:
            wc.die(f"dataset {ds}: dropped {dropped.get(ds, 0)} annotations, the frozen split has {want} test tracks")


def build(beat_this_root, salami_root, manifest_path, split_path, pinned=None):
    manifest = json.load(open(manifest_path))
    split = json.load(open(split_path))
    pinned = pinned or (wc.guard_const("MANIFEST_SHA256"), wc.guard_const("SPLIT_SHA256"))
    tests = test_keys(manifest, split, wc.sha256_file(manifest_path), wc.sha256_file(split_path), pinned)
    frozen_datasets = {r["dataset"] for r in manifest}
    raw = [(ds, name, body, beat_this_group(ds, name), BEAT_THIS) for ds, name, body in beat_this_entries(beat_this_root)]
    raw += [(ds, name, body, group, SALAMI) for ds, name, body, group in salami_entries(salami_root)]
    dropped, kept = {}, []
    seen_ds = set()
    for ds, name, body, group, src in raw:
        seen_ds.add(ds)
        if wc.track_key(name) in tests.get(ds, ()):
            dropped[ds] = dropped.get(ds, 0) + 1
        else:
            kept.append((ds, name, body, group, src))
    check_excluded(dropped, tests, seen_ds & frozen_datasets)
    groups = {}
    for ds, _n, _b, g, _s in kept:
        groups.setdefault(ds, []).append(g)
    split_of, fold_of = wc.split_groups(groups)
    entries = []
    for ds, name, body, g, src in sorted(kept, key=lambda k: (k[0], k[1])):
        e = {"key": f"{ds}:{name}", "dataset": ds, "group": g, "split": split_of[(ds, g)], "source": src}
        if (ds, g) in fold_of:
            e["fold"] = fold_of[(ds, g)]
        e.update(body)
        entries.append(e)
    datasets = sorted(seen_ds)
    return {
        "corpus": "aux",
        "kind": "annot",
        "version": 1,
        "excluded_test": {ds: dropped.get(ds, 0) for ds in datasets},
        "sources": {
            BEAT_THIS: {"license": "MIT", "note": "a compilation: the source annotations are cited by Beat This!"},
            SALAMI: {"license": "CC0-1.0", "url": "https://github.com/DDMAL/salami-data-public"},
        },
        "entries": entries,
    }


def selftest():
    with tempfile.TemporaryDirectory() as d:
        # A frozen manifest: gtzan (2 test, 1 dev) and ballroom (1 test).
        rows = [
            {"audio": "/d/gtzan/genres/blues/blues.00001.wav", "dataset": "gtzan"},
            {"audio": "/d/gtzan/genres/blues/blues.00002.wav", "dataset": "gtzan"},
            {"audio": "/d/gtzan/genres/jazz/jazz.00003.wav", "dataset": "gtzan"},
            {"audio": "/d/ballroom/Albums-Cafe_Paradiso-05.wav", "dataset": "ballroom"},
        ]
        asg = {rows[0]["audio"]: "test", rows[1]["audio"]: "test", rows[2]["audio"]: "dev", rows[3]["audio"]: "test"}
        mp, sp = os.path.join(d, "manifest.json"), os.path.join(d, "split.json")
        json.dump(rows, open(mp, "w"))
        json.dump({"assignments": asg}, open(sp, "w"))
        pinned = (wc.sha256_file(mp), wc.sha256_file(sp))
        bt = os.path.join(d, "bt")
        for ds, names in (("gtzan", ["gtzan_blues_00001", "gtzan_blues_00002", "gtzan_jazz_00003", "gtzan_jazz_00004"]),
                          ("ballroom", ["ballroom_Albums-Cafe_Paradiso-05", "ballroom_Albums-Other-01"]),
                          ("smc", ["smc_001"])):
            os.makedirs(os.path.join(bt, ds, "annotations", "beats"))
            json.dump({"has_downbeats": ds != "smc"}, open(os.path.join(bt, ds, "info.json"), "w"))
            for n in names:
                open(os.path.join(bt, ds, "annotations", "beats", n + ".beats"), "w").write("0.5\t1\n1.0\t2\n")
        sal = os.path.join(d, "sal")
        os.makedirs(os.path.join(sal, "metadata"))
        os.makedirs(os.path.join(sal, "annotations", "7", "parsed"))
        open(os.path.join(sal, "metadata", "metadata.csv"), "w").write(
            "SONG_ID,SOURCE,ARTIST,CLASS,GENRE,SONG_DURATION,SONG_WAS_DISCARDED_FLAG\n7,Codaich,Band,popular,Rock,200,FALSE\n8,Codaich,X,popular,Rock,100,TRUE\n"
        )
        open(os.path.join(sal, "annotations", "7", "parsed", "textfile1_functions.txt"), "w").write("0.0\tSilence\n2.5\tIntro\n40.0\tEnd\n")
        doc = build(bt, sal, mp, sp, pinned)
        keys = {e["key"] for e in doc["entries"]}
        assert "gtzan:blues_00001" not in keys and "gtzan:blues_00002" not in keys, "test annotations are dropped"
        assert keys == {"gtzan:jazz_00003", "gtzan:jazz_00004", "ballroom:Albums-Other-01", "smc:001", "salami:7"}, keys
        assert doc["excluded_test"] == {"ballroom": 1, "gtzan": 2, "salami": 0, "smc": 0}
        sal7 = next(e for e in doc["entries"] if e["key"] == "salami:7")
        assert sal7["silence"] == [[0.0, 2.5]] and sal7["group"] == "salami:Band"
        # A mapping that matches too much, or too little, fails the whole run, with integers only.
        open(os.path.join(bt, "gtzan", "annotations", "beats", "gtzan_blues_00005.beats"), "w").write("0.5\t1\n")
        rows2 = rows + [{"audio": "/d/gtzan/genres/blues/blues.00005.wav", "dataset": "gtzan"}]
        asg2 = dict(asg)
        asg2[rows2[-1]["audio"]] = "test"
        mp2, sp2 = os.path.join(d, "m2.json"), os.path.join(d, "s2.json")
        json.dump(rows2, open(mp2, "w"))
        json.dump({"assignments": asg2}, open(sp2, "w"))
        os.remove(os.path.join(bt, "gtzan", "annotations", "beats", "gtzan_blues_00005.beats"))
        try:
            build(bt, sal, mp2, sp2, (wc.sha256_file(mp2), wc.sha256_file(sp2)))
            raise AssertionError("a missing annotation must fail the run")
        except SystemExit as e:
            assert e.code == 1
        # A frozen file that is not the pinned one is refused.
        try:
            build(bt, sal, mp, sp, ("0", "0"))
            raise AssertionError("an unpinned file must fail the run")
        except SystemExit as e:
            assert e.code == 1
        # The split is deterministic.
        assert doc == build(bt, sal, mp, sp, pinned)
    print("build_aux_annot selftest ok")


def main(argv):
    if "--selftest" in argv:
        return selftest()
    args = dict(zip(argv[::2], argv[1::2]))
    need = ("--beat-this", "--salami", "--manifest", "--split-file", "--out")
    if any(k not in args for k in need):
        wc.die("usage: build_aux_annot.py " + " ".join(f"{k} X" for k in need) + " | --selftest")
    doc = build(args["--beat-this"], args["--salami"], args["--manifest"], args["--split-file"])
    wc.dump(doc, args["--out"])
    by = {}
    for e in doc["entries"]:
        by.setdefault(e["dataset"], {"aux-dev": 0, "aux-holdout": 0})[e["split"]] += 1
    print(f"aux-annot: {len(doc['entries'])} entries; dropped (frozen test tracks) per dataset: {doc['excluded_test']}")
    for ds, c in sorted(by.items()):
        print(f"  {ds}: dev {c['aux-dev']}, holdout {c['aux-holdout']}")
    print("sha256", wc.sha256_file(args["--out"]))


if __name__ == "__main__":
    main(sys.argv[1:])
