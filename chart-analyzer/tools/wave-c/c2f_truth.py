"""Wave C C2f: the pre-registered constructed section and phrase truth of the Slakh2100 `aux-dev` tracks.

    c2f_truth.py --root AUX_ROOT --index DUMP/index.jsonl --out FILE.jsonl
    c2f_truth.py --selftest

The tracks are the rows of `DUMP/index.jsonl`, which `c2f_sections dump` wrote after opening the corpus
through `guard::open_aux` (aux-dev only): their `key` and `group` are taken from it, and the manifest is
only asked where the track's folder is. Nothing else is read.

THE DEFINITIONS (pre-registered in `P5-PARAMS.md#wc-c2f` before any grid was run; `PREREG` is hashed into
every output row's header). A bar is the span between two downbeats of the track's `.beats` (position 1),
the last one ending at the mix's end. A stem is *active* in a bar when one of its notes starts in the
bar (a drum stem included); `A(b)` is the set of active stems. This is a texture and repetition truth:
it is not what an ear calls verse and chorus (a `constructed proxy`).

- Stable run: a maximal run of bars with the same `A` that lasts at least `MIN_RUN_BARS` (4) bars.
- Section boundary: the start of a stable run whose `A` differs from the previous stable run's. The
  first stable run starts the song (no boundary), and a run shorter than four bars never makes a boundary
  (a stem that rests for a bar does not split a section).
- Section label: the sections between the boundaries (the first starts at 0, the last ends at the mix's
  end) get the same label when, bar by bar from their starts over the shorter one, at least `SAME_BARS`
  (0.75) of the bar pairs are the same bar. Two bars are the same when the Jaccard index of their note
  sets `{(stem, pitch, round(16 position in the bar))}` is at least `SAME_JACCARD` (0.9) (two empty bars
  are the same). A label is the transitive closure of that.
- Phrase boundary: the start of any bar (after the first) whose `A` differs from the previous bar's,
  whatever the run's length, plus the section boundaries (a subset).
- A track is *scored for boundaries* with at least `MIN_BOUNDARIES` (1) section boundary, for labels
  with at least two sections that share no label and one pair that shares one (both a pair that is the
  same and a pair that is not must exist), and for phrases with at least `MIN_PHRASES` (3) phrase
  boundaries; and every track needs at least `MIN_BARS` (8) bars.
"""

import argparse
import bisect
import hashlib
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import extract_slakh as ex  # noqa: E402
import wc_common as wc  # noqa: E402

MIN_RUN_BARS = 4
SAME_BARS = 0.75
SAME_JACCARD = 0.9
MIN_BOUNDARIES = 1
MIN_PHRASES = 3
MIN_BARS = 8
GRID16 = 16

PREREG = {
    "min_run_bars": MIN_RUN_BARS,
    "same_bars": SAME_BARS,
    "same_jaccard": SAME_JACCARD,
    "min_boundaries": MIN_BOUNDARIES,
    "min_phrases": MIN_PHRASES,
    "min_bars": MIN_BARS,
    "position_grid": GRID16,
}


def prereg_sha256():
    return hashlib.sha256(json.dumps(PREREG, sort_keys=True).encode()).hexdigest()


def bar_sets(bars, end, stems):
    """`(A, notes)` per bar: the set of active stems and the set of `(stem, pitch, position)` notes.
    `stems` is `{sid: [(onset_seconds, pitch)]}`."""
    edges = list(bars) + [end]
    n = len(bars)
    active = [set() for _ in range(n)]
    notes = [set() for _ in range(n)]
    for sid, ons in stems.items():
        for t, pitch in ons:
            b = bisect.bisect_right(edges, t) - 1
            if b < 0 or b >= n:
                continue
            width = edges[b + 1] - edges[b]
            pos = int(round(GRID16 * (t - edges[b]) / width)) if width > 0 else 0
            active[b].add(sid)
            notes[b].add((sid, pitch, pos))
    return [frozenset(a) for a in active], [frozenset(x) for x in notes]


def runs(values):
    """`[(start, length)]` of the maximal runs of equal values."""
    out, start = [], 0
    for i in range(1, len(values) + 1):
        if i == len(values) or values[i] != values[start]:
            out.append((start, i - start))
            start = i
    return out


def section_bars(active):
    """The bars at which a section starts (not 0)."""
    stable = [(s, n) for s, n in runs(active) if n >= MIN_RUN_BARS]
    out = []
    for k in range(1, len(stable)):
        if active[stable[k][0]] != active[stable[k - 1][0]]:
            out.append(stable[k][0])
    return out


def phrase_bars(active):
    return [b for b in range(1, len(active)) if active[b] != active[b - 1]]


def jaccard(a, b):
    if not a and not b:
        return 1.0
    return len(a & b) / len(a | b)


def labels_of(bounds, notes):
    """One label per section, for the bar boundaries `bounds` (section starts after 0) over `notes`."""
    edges = [0] + list(bounds) + [len(notes)]
    segs = [notes[edges[i] : edges[i + 1]] for i in range(len(edges) - 1)]
    parent = list(range(len(segs)))

    def find(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i in range(len(segs)):
        for j in range(i):
            n = min(len(segs[i]), len(segs[j]))
            if n == 0:
                continue
            same = sum(jaccard(segs[i][k], segs[j][k]) >= SAME_JACCARD for k in range(n))
            if same / n >= SAME_BARS:
                parent[find(i)] = find(j)
    names, out = {}, []
    for i in range(len(segs)):
        out.append(names.setdefault(find(i), len(names)))
    return out


def truth_of(bars, end, stems):
    """The truth row of one track, or `None` when it has fewer than `MIN_BARS` bars."""
    if len(bars) < MIN_BARS:
        return None
    active, notes = bar_sets(bars, end, stems)
    sb = section_bars(active)
    pb = sorted(set(phrase_bars(active)) | set(sb))
    labels = labels_of(sb, notes)
    edges = [0] + sb
    times = [bars[b] for b in edges] + [end]
    same_pair = len(set(labels)) < len(labels)
    diff_pair = len(set(labels)) > 1
    return {
        "bars": len(bars),
        "boundaries": [bars[b] for b in sb],
        "phrases": [bars[b] for b in pb],
        "segments": [[times[i], times[i + 1], labels[i]] for i in range(len(labels))],
        "scored_boundaries": len(sb) >= MIN_BOUNDARIES,
        "scored_labels": bool(sb) and same_pair and diff_pair,
        "scored_phrases": len(pb) >= MIN_PHRASES,
    }


def read_downbeats(path):
    out = []
    for line in open(path, encoding="utf-8"):
        t, pos = line.split()[:2]
        if int(pos) == 1:
            out.append(float(t))
    return out


def track_truth(root, row):
    tdir = os.path.join(root, os.path.dirname(row["audio"]))
    stems, _ = ex.rendered_stems(tdir)
    clock_of = {}
    onsets = {}
    for sid, (_st, smf) in stems.items():
        clock = clock_of.setdefault(id(smf), wc.Clock(smf["tempo"], smf["division"]))
        onsets[sid] = sorted((clock(on), pitch) for on, _off, _ch, pitch, _v in smf["notes"])
    bars = read_downbeats(os.path.join(root, row["truth"]["beats"]))
    end = ex.flac_duration(os.path.join(root, row["audio"]))
    return truth_of(bars, end, onsets)


def run(root, index, out):
    keys = {}
    for line in open(index, encoding="utf-8"):
        r = json.loads(line)
        keys[r["key"]] = r["group"]
    manifest = json.load(open(os.path.join(root, "aux-manifest.json"), encoding="utf-8"))
    rows = [r for r in manifest["rows"] if r["key"] in keys]
    if len(rows) != len(keys):
        wc.die("the index has a key the manifest does not")
    n = 0
    with open(out, "w", encoding="utf-8") as f:
        f.write(json.dumps({"prereg": PREREG, "prereg_sha256": prereg_sha256()}) + "\n")
        for r in sorted(rows, key=lambda r: r["key"]):
            if r["group"] != keys[r["key"]]:
                wc.die(f"{r['key']}: the group of the index is not the manifest's")
            t = track_truth(root, r)
            if t is None:
                continue
            t.update(key=r["key"], group=r["group"])
            f.write(json.dumps(t) + "\n")
            n += 1
    print(f"{n} tracks")


def selftest():
    # Bars of 2 s: A is stems 0 (all), 1 from bar 4, drops 1 for one bar at bar 9, 2 from bar 12.
    bars = [2.0 * i for i in range(20)]
    end = 40.0
    stems = {0: [], 1: [], 2: []}
    for b in range(20):
        stems[0].append((bars[b] + 0.1, 60 + b % 2))
        if 4 <= b < 20 and b != 9:
            stems[1].append((bars[b] + 0.5, 48))
        if b >= 12:
            stems[2].append((bars[b] + 1.0, 72))
    t = truth_of(bars, end, stems)
    # A: {0} x4, {0,1} x5 (4..8), {0} at 9 (a one-bar rest), {0,1} 10..11, {0,1,2} 12..19.
    # Stable runs: [0,4) {0}; [4,9) {0,1}; [12,20) {0,1,2}; the runs at 9 and 10..11 are shorter than 4.
    assert t["boundaries"] == [bars[4], bars[12]], t["boundaries"]
    # The rest at bar 9 and the return at 10 are phrase boundaries, not section ones.
    assert t["phrases"] == [bars[b] for b in (4, 9, 10, 12)], t["phrases"]
    assert [s[2] for s in t["segments"]] == [0, 1, 2]
    assert t["scored_boundaries"] and t["scored_phrases"] and not t["scored_labels"]
    # Too short.
    assert truth_of(bars[:4], 8.0, stems) is None
    # The same notes again make the label come back: a song A B A.
    bars = [2.0 * i for i in range(24)]
    stems = {0: [], 1: []}
    for b in range(24):
        if b < 8 or b >= 16:
            stems[0].append((bars[b] + 0.1, 60))
        else:
            stems[1].append((bars[b] + 0.1, 70))
    t = truth_of(bars, 48.0, stems)
    assert t["boundaries"] == [bars[8], bars[16]] and [s[2] for s in t["segments"]] == [0, 1, 0], t
    assert t["scored_labels"]
    # A jaccard of 0.9 or more is the same bar; less is not.
    assert jaccard(frozenset(range(10)), frozenset(range(9))) == 0.9
    assert jaccard(frozenset(), frozenset()) == 1.0
    assert runs([1, 1, 2, 2, 2, 1]) == [(0, 2), (2, 3), (5, 1)]
    assert len(prereg_sha256()) == 64
    print("selftest ok")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--selftest", action="store_true")
    ap.add_argument("--root")
    ap.add_argument("--index")
    ap.add_argument("--out")
    a = ap.parse_args()
    if a.selftest:
        return selftest()
    if not (a.root and a.index and a.out):
        wc.die("--root, --index and --out are needed")
    run(a.root, a.index, a.out)


if __name__ == "__main__":
    main()
