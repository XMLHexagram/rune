"""Pins the SHA-256 of `aux-manifest.json`, `aux-split.json`, `aux-annot.json` and `aux-licenses.json` into `guard.rs`
(`AUX_MANIFEST_SHA256`, `AUX_SPLIT_SHA256`, `AUX_ANNOT_SHA256`, `AUX_LICENSES_SHA256`), or checks that they are pinned.

usage: python3 -I pin_aux_hashes.py --root AUX_ROOT [--check]
       python3 -I pin_aux_hashes.py --selftest
"""
import os
import re
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wc_common as wc  # noqa: E402

FILES = {
    "AUX_MANIFEST_SHA256": "aux-manifest.json",
    "AUX_SPLIT_SHA256": "aux-split.json",
    "AUX_ANNOT_SHA256": "aux-annot.json",
    "AUX_LICENSES_SHA256": "aux-licenses.json",
}


def pin(guard_text, hashes):
    for name, h in hashes.items():
        pat = re.compile(r"(pub const " + name + r": &str =)\s*\"[^\"]*\";")
        if not pat.search(guard_text):
            wc.die(f"guard.rs has no const {name}")
        guard_text = pat.sub(lambda m: f'{m.group(1)}\n    "{h}";', guard_text, count=1)
    return guard_text


def selftest():
    text = 'pub const AUX_MANIFEST_SHA256: &str = "x";\npub const AUX_SPLIT_SHA256: &str =\n    "y";\npub const AUX_ANNOT_SHA256: &str = "z";\npub const AUX_LICENSES_SHA256: &str = "w";\n'
    out = pin(text, {"AUX_MANIFEST_SHA256": "a" * 64, "AUX_SPLIT_SHA256": "b" * 64, "AUX_ANNOT_SHA256": "c" * 64, "AUX_LICENSES_SHA256": "d" * 64})
    assert out.count("a" * 64) == 1 and out.count("c" * 64) == 1 and out.count("d" * 64) == 1 and out.endswith(";\n")
    assert pin(out, {"AUX_MANIFEST_SHA256": "a" * 64}) == out
    print("pin_aux_hashes selftest ok")


def main(argv):
    if "--selftest" in argv:
        return selftest()
    if "--root" not in argv:
        wc.die("usage: pin_aux_hashes.py --root AUX_ROOT [--check] | --selftest")
    root = argv[argv.index("--root") + 1]
    hashes = {k: wc.sha256_file(os.path.join(root, f)) for k, f in FILES.items()}
    text = open(wc.GUARD_RS, encoding="utf-8").read()
    new = pin(text, hashes)
    if "--check" in argv:
        if new != text:
            wc.die("the hashes in guard.rs are not those of the files")
        print("pinned: ok")
        return
    with tempfile.NamedTemporaryFile("w", delete=False, dir=os.path.dirname(wc.GUARD_RS), encoding="utf-8") as t:
        t.write(new)
    os.replace(t.name, wc.GUARD_RS)
    for k, h in hashes.items():
        print(k, h)


if __name__ == "__main__":
    main(sys.argv[1:])
