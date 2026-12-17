"""`aux-annot.json`: the annotation-only corpus of Wave C (S5 and S7 normalisations).

Only the datasets of `wc_common.ANNOT_L1` are read, each with its own SPDX licence (design R4: L1
only, no non-commercial or unclear licence):

- SALAMI (CC0-1.0, `DDMAL/salami-data-public`) and Harmonix Set (MIT, `urinieto/harmonixset`):
  their own 70/30 split by group;
- Groove MIDI and GuitarSet (CC-BY-4.0): the annotation of a recording that is also an audio track
  of the aux manifest takes **that track's group and split** (no recording is `aux-dev` here and
  `aux-holdout` there); the annotations that match no aux track are dropped, counted.

The Beat This! annotations (MIT compilation) are the source of the Beat This! datasets above;
every other dataset in them (Filosax: non-commercial research only in its README; RWC, ASAP, Ballroom, Beatles, GTZAN, Hainsworth, HJDB, SIMAC, SMC,
TapCorrect, JAAH, Candombe) is left out whole. Only annotations are used; no audio is read.

Every entry says `license_tier: "L1"` and its SPDX `license`. The frozen test split: the entries
that remain are checked against it; the generator counts, per dataset, the entries whose track key
is a frozen test track and **asserts the count is the number of test tracks the dataset has in the
frozen manifest** (0 for every dataset kept here), and that no kept entry of any dataset has the
track key of a frozen test track. Only integers are printed or written: no test track name leaves
this program. The Rust guard (`open_aux_annot`) repeats the comparison whenever the file is opened.

usage: python3 -I build_aux_annot.py --beat-this DIR --salami DIR --manifest FILE --split-file FILE
           --aux-manifest FILE --aux-split FILE --out FILE
       python3 -I build_aux_annot.py --check-consistency --annot FILE --aux-manifest FILE --aux-split FILE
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


# The aux manifest dataset and the key of the recording an annotation of these datasets belongs to.
AUDIO_DATASET = {"groove_midi": "groove", "guitarset": "guitarset"}


def audio_key_of(ds, name):
    """The aux manifest key of the recording an annotation is of (`None` for a dataset without
    audio in the aux corpus). GuitarSet annotations are of the mix: `<track>_mix`."""
    if ds not in AUDIO_DATASET:
        return None
    base = name[: -len("_mix")] if ds == "guitarset" and name.endswith("_mix") else name
    return f"{AUDIO_DATASET[ds]}:{base}"


def load_aux(aux_manifest_path, aux_split_path):
    """`({key: group}, {key: split}, {key: fold})` of the aux corpus."""
    manifest = json.load(open(aux_manifest_path))
    split = json.load(open(aux_split_path))
    for doc, what in ((manifest, "aux manifest"), (split, "aux split")):
        if doc.get("corpus") != "aux":
            wc.die(f"the {what} is not corpus aux")
    groups = {r["key"]: r["group"] for r in manifest["rows"]}
    return groups, split["assignments"], split.get("folds", {})


def build(beat_this_root, salami_root, manifest_path, split_path, aux_manifest_path, aux_split_path, pinned=None):
    manifest = json.load(open(manifest_path))
    split = json.load(open(split_path))
    pinned = pinned or (wc.guard_const("MANIFEST_SHA256"), wc.guard_const("SPLIT_SHA256"))
    tests = test_keys(manifest, split, wc.sha256_file(manifest_path), wc.sha256_file(split_path), pinned)
    frozen_datasets = {r["dataset"] for r in manifest}
    aux_group, aux_split, aux_fold = load_aux(aux_manifest_path, aux_split_path)
    raw = [(ds, name, body, beat_this_group(ds, name), BEAT_THIS) for ds, name, body in beat_this_entries(beat_this_root)]
    raw += [(ds, name, body, group, SALAMI) for ds, name, body, group in salami_entries(salami_root)]
    # R4: only the L1 datasets; the others are counted by dataset and never looked at again.
    excluded_license, unmatched, dropped, kept = {}, {}, {}, []
    seen_ds = set()
    for ds, name, body, group, src in raw:
        if ds not in wc.ANNOT_L1:
            excluded_license[ds] = excluded_license.get(ds, 0) + 1
            continue
        seen_ds.add(ds)
        if wc.track_key(name) in tests.get(ds, ()):
            dropped[ds] = dropped.get(ds, 0) + 1
            continue
        akey = audio_key_of(ds, name)
        if akey is not None:
            if akey not in aux_group:
                unmatched[ds] = unmatched.get(ds, 0) + 1
                continue
            body = dict(body, audio_key=akey)
            group = aux_group[akey]
        kept.append((ds, name, body, group, src))
    check_excluded(dropped, tests, seen_ds & frozen_datasets)
    # No kept entry, of any dataset, has the track key of a frozen test track (a count, never a name).
    all_test = set().union(*tests.values()) if tests else set()
    leaked = sum(1 for ds, name, *_ in kept if wc.track_key(name) in all_test)
    if leaked:
        wc.die(f"{leaked} kept annotations have the track key of a frozen test track")
    groups = {}
    for ds, _n, body, g, _s in kept:
        if "audio_key" not in body:
            groups.setdefault(ds, []).append(g)
    split_of, fold_of = wc.split_groups(groups)
    entries = []
    for ds, name, body, g, src in sorted(kept, key=lambda k: (k[0], k[1])):
        akey = body.get("audio_key")
        if akey is not None:
            sp, fold = aux_split[akey], aux_fold.get(akey)
        else:
            sp, fold = split_of[(ds, g)], fold_of.get((ds, g))
        e = {"key": f"{ds}:{name}", "dataset": ds, "group": g, "split": sp, "source": src,
             "license_tier": "L1", "license": wc.ANNOT_L1[ds]}
        if fold is not None:
            e["fold"] = fold
        e.update(body)
        entries.append(e)
    datasets = sorted(seen_ds)
    return {
        "corpus": "aux",
        "kind": "annot",
        "version": 2,
        "excluded_test": {ds: dropped.get(ds, 0) for ds in datasets},
        "excluded_license": dict(sorted(excluded_license.items())),
        "unmatched_audio": dict(sorted(unmatched.items())),
        "sources": {
            BEAT_THIS: {"license": "MIT", "datasets": sorted(d for d in wc.ANNOT_L1 if d != SALAMI and d in seen_ds), "note": "a compilation: the source annotations are cited by Beat This!"},
            SALAMI: {"license": "CC0-1.0", "url": "https://github.com/DDMAL/salami-data-public"},
        },
        "entries": entries,
    }


def check_consistency(doc, aux_group, aux_split):
    """Every annotation of a recording that is a track of the aux manifest is in the split and the
    group of that track: no recording is aux-dev in one file and aux-holdout in the other. Returns
    how many annotations were compared (a count, 0 conflicts or the run dies)."""
    seen, bad = 0, 0
    for e in doc["entries"]:
        akey = e.get("audio_key")
        if akey is None:
            if e["dataset"] in AUDIO_DATASET:
                bad += 1
            continue
        seen += 1
        if aux_split.get(akey) != e["split"] or aux_group.get(akey) != e["group"]:
            bad += 1
    if bad:
        wc.die(f"{bad} annotations disagree with the aux manifest and split")
    return seen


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
        # The aux corpus: two Groove tracks (one dev, one holdout) and one GuitarSet track.
        arows = [
            {"key": "groove:d1_s1_a", "group": "groove:d1/s1"},
            {"key": "groove:d2_s1_b", "group": "groove:d2/s1"},
            {"key": "guitarset:00_BN1", "group": "guitarset:player00"},
        ]
        amp, asp = os.path.join(d, "aux-manifest.json"), os.path.join(d, "aux-split.json")
        json.dump({"corpus": "aux", "rows": arows}, open(amp, "w"))
        json.dump({"corpus": "aux", "assignments": {"groove:d1_s1_a": "aux-dev", "groove:d2_s1_b": "aux-holdout", "guitarset:00_BN1": "aux-dev"}, "folds": {"groove:d2_s1_b": 3}}, open(asp, "w"))
        bt = os.path.join(d, "bt")
        for ds, names in (("gtzan", ["gtzan_blues_00001", "gtzan_jazz_00004"]),
                          ("ballroom", ["ballroom_Albums-Cafe_Paradiso-05"]),
                          ("rwc", ["rwc_001"]),
                          ("harmonix", ["harmonix_0001_a", "harmonix_0002_b"]),
                          ("filosax", ["filosax_x"]),  # NC in its README: left out
                          ("groove_midi", ["d1_s1_a", "d2_s1_b", "d9_s9_z"]),
                          ("guitarset", ["00_BN1_mix", "01_unknown_mix"]),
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
        doc = build(bt, sal, mp, sp, amp, asp, pinned)
        keys = {e["key"] for e in doc["entries"]}
        # R4: gtzan, ballroom, rwc and smc are not L1 and are not here at all.
        assert keys == {"harmonix:0001_a", "harmonix:0002_b", "groove_midi:d1_s1_a", "groove_midi:d2_s1_b", "guitarset:00_BN1_mix", "salami:7"}, keys
        assert doc["excluded_license"] == {"ballroom": 1, "filosax": 1, "gtzan": 2, "rwc": 1, "smc": 1}, doc["excluded_license"]
        assert doc["unmatched_audio"] == {"groove_midi": 1, "guitarset": 1}
        assert doc["excluded_test"] == {ds: 0 for ds in ("groove_midi", "guitarset", "harmonix", "salami")}
        assert all(e["license_tier"] == "L1" and e["license"] == wc.ANNOT_L1[e["dataset"]] for e in doc["entries"])
        # The recordings of the aux manifest keep their split and group, whatever a group split would say.
        by = {e["key"]: e for e in doc["entries"]}
        assert by["groove_midi:d1_s1_a"]["split"] == "aux-dev" and by["groove_midi:d2_s1_b"]["split"] == "aux-holdout"
        assert by["groove_midi:d2_s1_b"]["group"] == "groove:d2/s1" and by["groove_midi:d2_s1_b"]["fold"] == 3
        assert by["guitarset:00_BN1_mix"]["audio_key"] == "guitarset:00_BN1" and by["guitarset:00_BN1_mix"]["split"] == "aux-dev"
        sal7 = by["salami:7"]
        assert sal7["silence"] == [[0.0, 2.5]] and sal7["group"] == "salami:Band"
        ag, asplit, _f = load_aux(amp, asp)
        assert check_consistency(doc, ag, asplit) == 3
        # A conflict between the two files fails the check, by count.
        bad = json.loads(json.dumps(doc))
        next(e for e in bad["entries"] if e.get("audio_key") == "groove:d1_s1_a")["split"] = "aux-holdout"
        try:
            check_consistency(bad, ag, asplit)
            raise AssertionError("a split conflict must fail")
        except SystemExit as e:
            assert e.code == 1
        # A kept annotation that is a frozen test track (a dataset of the L1 list given a test track)
        # fails the run: here Harmonix gets a test track of the same key.
        rows2 = rows + [{"audio": "/d/harmonix/0001_a.wav", "dataset": "harmonix"}]
        asg2 = dict(asg)
        asg2[rows2[-1]["audio"]] = "test"
        mp2, sp2 = os.path.join(d, "m2.json"), os.path.join(d, "s2.json")
        json.dump(rows2, open(mp2, "w"))
        json.dump({"assignments": asg2}, open(sp2, "w"))
        doc2 = build(bt, sal, mp2, sp2, amp, asp, (wc.sha256_file(mp2), wc.sha256_file(sp2)))
        assert "harmonix:0001_a" not in {e["key"] for e in doc2["entries"]} and doc2["excluded_test"]["harmonix"] == 1
        # A frozen file that is not the pinned one is refused.
        try:
            build(bt, sal, mp, sp, amp, asp, ("0", "0"))
            raise AssertionError("an unpinned file must fail the run")
        except SystemExit as e:
            assert e.code == 1
        # An aux file of another corpus is refused.
        json.dump({"corpus": "frozen", "rows": []}, open(amp, "w"))
        try:
            build(bt, sal, mp, sp, amp, asp, pinned)
            raise AssertionError("another corpus must fail the run")
        except SystemExit as e:
            assert e.code == 1
        json.dump({"corpus": "aux", "rows": arows}, open(amp, "w"))
        # The split is deterministic.
        assert doc == build(bt, sal, mp, sp, amp, asp, pinned)
    print("build_aux_annot selftest ok")


def main(argv):
    if "--selftest" in argv:
        return selftest()
    args = dict(zip(argv[::2], argv[1::2]))
    if "--check-consistency" in argv:
        args = dict(zip([a for a in argv if a != "--check-consistency"][::2], [a for a in argv if a != "--check-consistency"][1::2]))
        for k in ("--annot", "--aux-manifest", "--aux-split"):
            if k not in args:
                wc.die("usage: build_aux_annot.py --check-consistency --annot FILE --aux-manifest FILE --aux-split FILE")
        groups, split, _f = load_aux(args["--aux-manifest"], args["--aux-split"])
        n = check_consistency(json.load(open(args["--annot"])), groups, split)
        print(f"consistent: {n} annotations of aux recordings agree with the aux split")
        return
    need = ("--beat-this", "--salami", "--manifest", "--split-file", "--aux-manifest", "--aux-split", "--out")
    if any(k not in args for k in need):
        wc.die("usage: build_aux_annot.py " + " ".join(f"{k} X" for k in need) + " | --check-consistency ... | --selftest")
    doc = build(args["--beat-this"], args["--salami"], args["--manifest"], args["--split-file"], args["--aux-manifest"], args["--aux-split"])
    wc.dump(doc, args["--out"])
    by = {}
    for e in doc["entries"]:
        by.setdefault(e["dataset"], {"aux-dev": 0, "aux-holdout": 0})[e["split"]] += 1
    print(f"aux-annot: {len(doc['entries'])} entries; dropped (frozen test tracks) per dataset: {doc['excluded_test']}")
    print(f"left out for licence (L2 or unclear), per dataset: {doc['excluded_license']}; no aux recording: {doc['unmatched_audio']}")
    for ds, c in sorted(by.items()):
        print(f"  {ds}: dev {c['aux-dev']}, holdout {c['aux-holdout']}")
    print("sha256", wc.sha256_file(args["--out"]))


if __name__ == "__main__":
    main(sys.argv[1:])
