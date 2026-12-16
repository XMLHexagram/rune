"""`aux-manifest.json`, `aux-split.json` and `aux-licenses.json` of the L1 aux corpus (design 5.2).

Reads the three datasets that are on disk under `AUX_ROOT` (Slakh2100 redux, Groove MIDI,
GuitarSet), makes their truth files (`extract_*.py`) and writes, in `AUX_ROOT`:

- `aux-manifest.json`: one row per track (`key` `dataset:name`, `dataset`, `audio`, `truth`,
  `group`, `license_tier` L1, `truth_kind`), `"corpus": "aux"`;
- `aux-split.json`: each dataset's groups 70/30 into `aux-dev` / `aux-holdout`, the holdout dealt over
  5 folds (`wc_common.split_groups`), `"corpus": "aux"`;
- `aux-licenses.json` (not pinned): where each dataset comes from, its licence and the SHA-256 of the
  licence text, the date.

A track whose key or audio file name is a track of the frozen manifest is refused here, as the
Rust guard refuses it again when it opens the files. Every tier is L1; there is no L2 row.

usage: python3 -I build_aux_manifest.py --root AUX_ROOT --manifest FRozen_MANIFEST [--no-slakh]
       python3 -I build_aux_manifest.py --selftest
"""
import json
import os
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import extract_groove  # noqa: E402
import extract_guitarset  # noqa: E402
import extract_slakh  # noqa: E402
import wc_common as wc  # noqa: E402

LICENSES = {
    "slakh2100": {
        "name": "Slakh2100 (redux)",
        "url": "https://zenodo.org/records/4599666",
        "doi": "10.5281/zenodo.4599666",
        "version": "slack2100-redux (flac)",
        "license": "CC BY 4.0",
        "license_text": "licenses/CC-BY-4.0.txt",
        "archive": "slakh2100_flac_redux.tar.gz",
        "archive_md5": "f4b71b6c45ac9b506f59788456b3f0c4",
        "note": "FLAC only, never decoded to WAV on disk; the `omitted` folder is not extracted.",
    },
    "groove": {
        "name": "Groove MIDI Dataset",
        "url": "https://magenta.tensorflow.org/datasets/groove",
        "doi": "",
        "version": "groove-v1.0.0",
        "license": "CC BY 4.0",
        "license_text": "licenses/groove-LICENSE.txt",
        "archive": "groove-v1.0.0.zip",
        "note": "the 1090 performances that have audio (the MIDI rendered); E-GMD (96.4 GB, Zenodo 4300943, CC BY 4.0) is not downloaded: more than the 80 GB budget of C0.",
    },
    "guitarset": {
        "name": "GuitarSet",
        "url": "https://zenodo.org/records/3371780",
        "doi": "10.5281/zenodo.3371780",
        "version": "1.1.0",
        "license": "CC BY 4.0",
        "license_text": "licenses/CC-BY-4.0.txt",
        "archive": "annotation.zip, audio_mono-pickup_mix.zip, audio_mono-mic.zip",
        "archive_md5": {
            "annotation.zip": "b39b78e63d3446f2e54ddb7a54df9b10",
            "audio_mono-pickup_mix.zip": "aecce79f425a44e2055e46f680e10f6a",
            "audio_mono-mic.zip": "275966d6610ac34999b58426beb119c3",
        },
        "note": "the pickup mix is the audio of a track; the hexaphonic recordings are not downloaded.",
    },
    "salami": {
        "name": "SALAMI annotations",
        "url": "https://github.com/DDMAL/salami-data-public",
        "version": "git 8e4f95d18a3ab628c53011fa5a43e9d3be27965d",
        "license": "CC0 1.0",
        "license_text": "licenses/CC0-1.0.txt",
        "note": "annotations only (aux-annot.json).",
    },
    "beat_this": {
        "name": "Beat This! annotations",
        "url": "https://github.com/CPJKU/beat_this_annotations",
        "version": "local copy",
        "license": "MIT",
        "license_text": "licenses/beat_this_annotations-MIT.txt",
        "note": "a compilation under MIT; the source annotations are cited by it. Annotations only (aux-annot.json).",
    },
}


def frozen_keys(manifest_path):
    return {wc.track_key(r["audio"]) for r in json.load(open(manifest_path))}


def assemble(rows, frozen):
    """The manifest and split documents of `rows` (each a dict as `extract_*.rows` makes it)."""
    keys = set()
    for r in rows:
        if r["key"] in keys:
            wc.die(f"{r['key']}: two rows")
        keys.add(r["key"])
        if r["license_tier"] != "L1":
            wc.die(f"{r['key']}: licence tier {r['license_tier']} (L1 only)")
        name = r["key"].split(":", 1)[1]
        if wc.track_key(name) in frozen or wc.track_key(r["audio"]) in frozen:
            wc.die(f"{r['key']}: a track of the frozen manifest")
    rows = sorted(rows, key=lambda r: r["key"])
    groups = {}
    for r in rows:
        groups.setdefault(r["dataset"], []).append(r["group"])
    split_of, fold_of = wc.split_groups(groups)
    manifest = {"corpus": "aux", "version": 1, "rows": rows}
    split = {
        "corpus": "aux",
        "version": 1,
        "rule": "per dataset, groups in the order of sha256('aux-split-v1|dataset|group'); the last 30 % (rounded) are aux-holdout; the holdout groups are dealt over 5 folds in that order",
        "assignments": {r["key"]: split_of[(r["dataset"], r["group"])] for r in rows},
        "folds": {r["key"]: fold_of[(r["dataset"], r["group"])] for r in rows if (r["dataset"], r["group"]) in fold_of},
        "groups": {r["key"]: r["group"] for r in rows},
    }
    return manifest, split


def stats(manifest, split):
    out = {}
    for r in manifest["rows"]:
        d = out.setdefault(r["dataset"], {"aux-dev": 0, "aux-holdout": 0, "groups-dev": set(), "groups-holdout": set()})
        s = split["assignments"][r["key"]]
        d[s] += 1
        d["groups-" + s[4:]].add(r["group"])
    return {k: {a: (len(b) if isinstance(b, set) else b) for a, b in v.items()} for k, v in out.items()}


def licenses_doc(root, datasets):
    doc = {}
    for ds in datasets + ["salami", "beat_this"]:
        e = dict(LICENSES[ds])
        text = os.path.join(root, e["license_text"])
        e["license_text_sha256"] = wc.sha256_file(text) if os.path.isfile(text) else None
        e["downloaded"] = time.strftime("%Y-%m-%d")
        e["tier"] = "L1"
        doc[ds] = e
    return {"approved_l2": [], "datasets": doc}


def main(argv):
    if "--selftest" in argv:
        return selftest()
    args = dict(zip(argv[::2], argv[1::2]))
    if "--root" not in args or "--manifest" not in args:
        wc.die("usage: build_aux_manifest.py --root AUX_ROOT --manifest FROZEN_MANIFEST [--no-slakh] | --selftest")
    root, frozen = args["--root"], frozen_keys(args["--manifest"])
    rows = extract_guitarset.rows(root) + extract_groove.rows(root)
    datasets = ["guitarset", "groove"]
    if "--no-slakh" not in argv:
        s, dropped = extract_slakh.rows(root)
        rows += s
        datasets.append("slakh2100")
        print(f"slakh2100: {len(s)} tracks, {dropped} dropped as the source MIDI of one seen before")
    manifest, split = assemble(rows, frozen)
    wc.dump(manifest, os.path.join(root, "aux-manifest.json"))
    wc.dump(split, os.path.join(root, "aux-split.json"))
    json.dump(licenses_doc(root, datasets), open(os.path.join(root, "aux-licenses.json"), "w"), indent=1, sort_keys=True)
    for ds, c in sorted(stats(manifest, split).items()):
        print(f"{ds}: dev {c['aux-dev']} tracks / {c['groups-dev']} groups, holdout {c['aux-holdout']} tracks / {c['groups-holdout']} groups")
    for name in ("aux-manifest.json", "aux-split.json"):
        print(name, "sha256", wc.sha256_file(os.path.join(root, name)))


def selftest():
    def row(ds, name, group):
        return {"key": f"{ds}:{name}", "dataset": ds, "audio": f"{ds}/{name}.wav", "truth": {}, "group": f"{ds}:{group}", "license_tier": "L1", "truth_kind": "human"}

    rows = [row("guitarset", f"t{i}", f"p{i % 6}") for i in range(12)] + [row("groove", f"g{i}", f"s{i % 4}") for i in range(8)]
    m, s = assemble(rows, {"genre_00001"})
    assert m["corpus"] == "aux" and s["corpus"] == "aux" and len(m["rows"]) == 20
    st = stats(m, s)
    assert st["guitarset"]["groups-holdout"] == 2 and st["guitarset"]["groups-dev"] == 4 and st["groove"]["groups-holdout"] == 1
    assert set(s["assignments"].values()) == {"aux-dev", "aux-holdout"}
    assert all(s["assignments"][k] == "aux-holdout" for k in s["folds"])
    # A group is never split between dev and holdout.
    seen = {}
    for k, g in s["groups"].items():
        assert seen.setdefault(g, s["assignments"][k]) == s["assignments"][k]
    # Same rows in another order: the same documents.
    m2, s2 = assemble(list(reversed(rows)), {"genre_00001"})
    assert (m, s) == (m2, s2)
    for bad, why in (
        (dict(row("slakh2100", "x", "g"), license_tier="L2"), "an L2 row"),
        (row("slakh2100", "Genre.00001", "g"), "a frozen track"),
        (dict(row("slakh2100", "y", "g"), audio="elsewhere/genre_00001.flac"), "a frozen audio name"),
    ):
        try:
            assemble(rows + [bad], {"genre_00001"})
            raise AssertionError(why)
        except SystemExit as e:
            assert e.code == 1, why
    try:
        assemble(rows + [rows[0]], set())
        raise AssertionError("two rows")
    except SystemExit:
        pass
    with tempfile.TemporaryDirectory() as d:
        os.makedirs(os.path.join(d, "licenses"))
        open(os.path.join(d, "licenses", "CC-BY-4.0.txt"), "w").write("x")
        doc = licenses_doc(d, ["guitarset"])
        assert doc["approved_l2"] == [] and doc["datasets"]["guitarset"]["license_text_sha256"] == wc.sha256_bytes(b"x")
        assert all(v["tier"] == "L1" for v in doc["datasets"].values())
    print("build_aux_manifest selftest ok")


if __name__ == "__main__":
    main(sys.argv[1:])
