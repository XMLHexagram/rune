"""Shared helpers of the Wave C C0 corpus tools (standard library only, run as `python3 -I`).

Nothing here knows a machine path: every tool takes its roots from arguments. The pinned hashes are
read from `chart-analyzer/examples/support/guard.rs`, the one place that holds them.
"""
import hashlib
import json
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
GUARD_RS = os.path.join(REPO, "chart-analyzer", "examples", "support", "guard.rs")

AUX_DEV = "aux-dev"
AUX_HOLDOUT = "aux-holdout"
# The annotation-only datasets of the aux corpus and their SPDX licences (design R4: L1 only). A
# dataset that is not here is never read: its upstream licence is non-commercial, or not clear.
# (Filosax: the repository says CC0-1.0, the dataset's README says non-commercial research only: out.)
ANNOT_L1 = {
    "salami": "CC0-1.0",
    "harmonix": "MIT",
    "groove_midi": "CC-BY-4.0",
    "guitarset": "CC-BY-4.0",
}
HOLDOUT_SHARE = 0.3
FOLDS = 5

# Datasets that are allowed in the corpus: L1 only (design R4). Nothing here is L2.
L1_DATASETS = {
    "slakh2100": ("CC BY 4.0", "exact-synth"),
    "groove": ("CC BY 4.0", "exact-synth"),
    "guitarset": ("CC BY 4.0", "human"),
}


def die(msg):
    sys.stderr.write(f"error: {msg}\n")
    raise SystemExit(1)


def guard_const(name):
    """The value of a `pub const NAME: &str = "...";` of guard.rs (possibly on the next line)."""
    text = open(GUARD_RS, encoding="utf-8").read()
    m = re.search(r"pub const " + re.escape(name) + r": &str =\s*\"([^\"]*)\";", text)
    if not m:
        die(f"guard.rs has no const {name}")
    return m.group(1)


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def dump(obj, path):
    """Canonical JSON (sorted keys, no spaces, one newline): the same object, the same bytes."""
    with open(path, "w", encoding="utf-8") as f:
        f.write(json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False))
        f.write("\n")


def track_key(name):
    """Port of `guard::track_key`: the file name without a file-kind extension, lower case, every
    run of other characters one `_`."""
    base = re.split(r"[/\\]", name)[-1]
    exts = {"wav", "flac", "mp3", "ogg", "m4a", "aif", "aiff", "mid", "midi", "beats", "json", "txt", "jams", "csv"}
    if "." in base:
        stem, ext = base.rsplit(".", 1)
        if ext.lower() in exts:
            base = stem
    out = []
    for c in base:
        if c.isalnum():
            out.append(c.lower())
        elif not out or out[-1] != "_":
            out.append("_")
    return "".join(out).strip("_")


# ---- The deterministic 70/30 split by group, and the 5 folds inside the holdout ----


def _order(dataset, group):
    return sha256_bytes(f"aux-split-v1|{dataset}|{group}".encode())


def split_groups(groups_by_dataset):
    """`{dataset: [group, ...]}` to `({(dataset, group): split}, {(dataset, group): fold})`. Per
    dataset the groups are put in the order of a hash of their name; the last 30 % (rounded, at
    least one when there are two groups) are the holdout, and the holdout groups are dealt over the
    five folds in that order."""
    split, fold = {}, {}
    for dataset, groups in sorted(groups_by_dataset.items()):
        groups = sorted(set(groups), key=lambda g: (_order(dataset, g), g))
        n = len(groups)
        hold = min(max(1, round(HOLDOUT_SHARE * n)), n - 1) if n > 1 else 0
        for i, g in enumerate(groups):
            if i >= n - hold:
                split[(dataset, g)] = AUX_HOLDOUT
                fold[(dataset, g)] = (i - (n - hold)) % FOLDS
            else:
                split[(dataset, g)] = AUX_DEV
    return split, fold


# ---- A standard MIDI file reader (no dependencies) ----


def _vlq(b, i):
    v = 0
    while True:
        c = b[i]
        i += 1
        v = (v << 7) | (c & 0x7F)
        if not c & 0x80:
            return v, i


def collapse_ticks(events):
    """The events `(tick, ...)` sorted stably by tick, one per tick: of several at one tick the last
    in the order given (the file's order) is kept."""
    out = {}
    for e in sorted(events, key=lambda e: e[0]):
        out[e[0]] = e
    return list(out.values())


def parse_smf(data):
    """`{'division', 'tempo': [(tick, us_per_quarter)], 'timesig': [(tick, num, den)], 'notes':
    [(on_tick, off_tick, channel, pitch, velocity)], 'end': tick}`. Format 0 and 1; SMPTE division
    is refused (no file of the corpora has it)."""
    if data[:4] != b"MThd":
        raise ValueError("not a MIDI file")
    _fmt, ntrk, division = struct.unpack(">HHH", data[8:14])
    if division & 0x8000:
        raise ValueError("SMPTE time division")
    i = 8 + struct.unpack(">I", data[4:8])[0]
    tempo, timesig, notes, end = [], [], [], 0
    for _ in range(ntrk):
        if data[i : i + 4] != b"MTrk":
            raise ValueError("no track chunk")
        size = struct.unpack(">I", data[i + 4 : i + 8])[0]
        j, stop = i + 8, i + 8 + size
        tick, status = 0, 0
        open_notes = {}
        while j < stop:
            d, j = _vlq(data, j)
            tick += d
            b = data[j]
            if b == 0xFF:
                kind = data[j + 1]
                n, k = _vlq(data, j + 2)
                body = data[k : k + n]
                j = k + n
                if kind == 0x51 and n == 3:
                    tempo.append((tick, int.from_bytes(body, "big")))
                elif kind == 0x58 and n >= 2:
                    timesig.append((tick, body[0], 1 << body[1]))
                elif kind == 0x2F:
                    break
                continue
            if b in (0xF0, 0xF7):
                n, k = _vlq(data, j + 1)
                j = k + n
                continue
            if b & 0x80:
                status = b
                j += 1
            hi, ch = status & 0xF0, status & 0x0F
            if hi in (0xC0, 0xD0):
                j += 1
            else:
                a, v = data[j], data[j + 1]
                j += 2
                if hi == 0x90 and v > 0:
                    open_notes.setdefault((ch, a), []).append((tick, v))
                elif hi == 0x80 or (hi == 0x90 and v == 0):
                    q = open_notes.get((ch, a))
                    if q:
                        t0, v0 = q.pop(0)
                        notes.append((t0, tick, ch, a, v0))
        for (ch, a), q in open_notes.items():
            for t0, v0 in q:
                notes.append((t0, tick, ch, a, v0))
        end = max(end, tick)
        i = stop
    # In file order (a stable sort by tick only): two events at one tick are not ordered by their
    # values, and the later one in the file is the one that holds (`collapse_ticks`).
    tempo = collapse_ticks(tempo)
    timesig = collapse_ticks(timesig)
    notes.sort()
    return {"division": division, "tempo": tempo, "timesig": timesig, "notes": notes, "end": end}


class Clock:
    """Ticks to seconds under a tempo map (the first tempo of a file is 120 bpm when it has none)."""

    def __init__(self, tempo, division):
        self.division = division
        pts = [(0, 500000)]
        for t, us in tempo:
            if t == 0:
                pts[0] = (0, us)
            else:
                pts.append((t, us))
        pts.sort(key=lambda p: p[0])
        self.pts, self.secs = [], []
        s = 0.0
        for k, (t, us) in enumerate(pts):
            if k:
                pt, pus = pts[k - 1]
                s += (t - pt) * pus / (division * 1e6)
            self.pts.append((t, us))
            self.secs.append(s)

    def __call__(self, tick):
        lo, hi = 0, len(self.pts) - 1
        while lo < hi:
            mid = (lo + hi + 1) // 2
            if self.pts[mid][0] <= tick:
                lo = mid
            else:
                hi = mid - 1
        t0, us = self.pts[lo]
        return self.secs[lo] + (tick - t0) * us / (self.division * 1e6)


def beat_grid(smf, end_tick=None, until=None):
    """The beats of a file as the tempo map and the time signatures give them:
    `([(seconds, position)], meters)`, `position` counted from 1 at the downbeat, `meters` the
    distinct beats-per-bar in order. With `until` (seconds) no beat is made after that time. A time signature starts a bar. 6/8, 9/8 and 12/8 count
    dotted quarters."""
    div = smf["division"]
    clock = Clock(smf["tempo"], div)
    end_tick = smf["end"] if end_tick is None else end_tick
    sigs = smf["timesig"] or [(0, 4, 4)]
    if sigs[0][0] != 0:
        sigs = [(0, 4, 4)] + sigs
    beats, meters = [], []
    for k, (start, num, den) in enumerate(sigs):
        stop = sigs[k + 1][0] if k + 1 < len(sigs) else end_tick
        if den == 8 and num in (6, 9, 12):
            step, per = div * 3 // 2, num // 3
        else:
            step, per = div * 4 // den, num
        if per not in meters:
            meters.append(per)
        tick, pos = start, 1
        while tick < stop:
            if until is not None and clock(tick) > until:
                break
            beats.append((round(clock(tick), 4), pos))
            pos = pos % per + 1
            tick += step
    return beats, meters


# ---- General MIDI percussion ----

GM_DRUM_CLASS = {}
for _p in (35, 36):
    GM_DRUM_CLASS[_p] = "kick"
for _p in (37, 38, 40):
    GM_DRUM_CLASS[_p] = "snare"  # 37 is the side stick
for _p in (42, 44, 46):
    GM_DRUM_CLASS[_p] = "hat"
for _p in (41, 43, 45, 47, 48, 50):
    GM_DRUM_CLASS[_p] = "tom"
for _p in (49, 51, 52, 53, 55, 57, 59):
    GM_DRUM_CLASS[_p] = "cymbal"
DRUM_CLASSES = ("kick", "snare", "hat", "tom", "cymbal", "other")
# The Roland TD-11 pitches that General MIDI has no drum for (Groove MIDI README, "Drum mapping"):
# 22 and 26 are the hi-hat edge (closed and open), 58 is the third tom's rim. The other TD-11
# pitches (36, 37, 38, 40, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 55, 57, 59) are General
# MIDI's. Only a Groove file is read with these (58 is the vibraslap in General MIDI).
TD11_EXTRA = {22: "hat", 26: "hat", 58: "tom"}


def drum_onsets(smf, notes=None, extra=None):
    """`{class: [seconds]}` of the percussion notes (any channel) of a parsed file; `extra` is a
    dataset's own pitches on top of General MIDI's (`TD11_EXTRA`)."""
    clock = Clock(smf["tempo"], smf["division"])
    table = {**GM_DRUM_CLASS, **(extra or {})}
    out = {c: [] for c in DRUM_CLASSES}
    for on, _off, _ch, pitch, _vel in smf["notes"] if notes is None else notes:
        out[table.get(pitch, "other")].append(round(clock(on), 4))
    return {c: sorted(set(v)) for c, v in out.items()}


def note_onsets(smf, notes=None):
    clock = Clock(smf["tempo"], smf["division"])
    return sorted({round(clock(on), 4) for on, *_ in (smf["notes"] if notes is None else notes)})


def write_beats(path, beats):
    """The `.beats` format the runners read: `time<TAB>position`."""
    with open(path, "w", encoding="utf-8") as f:
        for t, p in beats:
            f.write(f"{t:.4f}\t{p}\n")


def median(v):
    v = sorted(v)
    n = len(v)
    if not n:
        return None
    return v[n // 2] if n % 2 else 0.5 * (v[n // 2 - 1] + v[n // 2])


def tempo_bpm(beats):
    """60 over the median inter-beat interval of `[(t, pos)]`."""
    iv = [b[0] - a[0] for a, b in zip(beats, beats[1:]) if b[0] > a[0]]
    m = median(iv)
    return round(60.0 / m, 3) if m else None


# ---- A minimal YAML reader for the Slakh `metadata.yaml` (nested maps of scalars) ----


def parse_yaml_map(text):
    root = {}
    stack = [(-1, root)]
    for raw in text.splitlines():
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        indent = len(raw) - len(raw.lstrip())
        line = raw.strip()
        if ":" not in line:
            continue
        key, _, val = line.partition(":")
        key, val = key.strip().strip("'\""), val.strip()
        while stack and stack[-1][0] >= indent:
            stack.pop()
        parent = stack[-1][1]
        if val == "":
            child = {}
            parent[key] = child
            stack.append((indent, child))
        else:
            if val.lower() in ("true", "false"):
                v = val.lower() == "true"
            else:
                try:
                    v = int(val)
                except ValueError:
                    try:
                        v = float(val)
                    except ValueError:
                        v = val.strip("'\"")
            parent[key] = v
    return root


# ---- A synthetic MIDI file for the selftests ----


def make_smf(division, events, tempo=(), timesig=()):
    """Bytes of a one-track format 0 file. `events` are `(tick, 'on'|'off', pitch)` on channel 9;
    `tempo` is `(tick, us)`, `timesig` is `(tick, num, den_power_of_two)`."""
    items = []
    for t, us in tempo:
        items.append((t, 0, b"\xff\x51\x03" + us.to_bytes(3, "big")))
    for t, n, d in timesig:
        items.append((t, 0, b"\xff\x58\x04" + bytes([n, d, 24, 8])))
    for t, kind, p in events:
        items.append((t, 1, bytes([0x99 if kind == "on" else 0x89, p, 100 if kind == "on" else 0])))
    items.sort(key=lambda x: (x[0], x[1]))
    body, last = b"", 0
    for t, _, raw in items:
        d, out = t - last, []
        out.append(d & 0x7F)
        d >>= 7
        while d:
            out.append((d & 0x7F) | 0x80)
            d >>= 7
        body += bytes(reversed(out)) + raw
        last = t
    body += b"\x00\xff\x2f\x00"
    return b"MThd" + struct.pack(">IHHH", 6, 0, 1, division) + b"MTrk" + struct.pack(">I", len(body)) + body


def selftest():
    # track_key: the same recording under its spellings.
    assert track_key("/x/Genre.00012.wav") == "genre_00012"
    assert track_key("blues_00029") == "blues_00029" and track_key("blues.00029.wav") == "blues_00029"
    assert track_key("Albums-Latin-02") == "albums_latin_02"
    # The split: deterministic, 70/30 over groups, the holdout dealt over 5 folds.
    groups = {"a": [f"g{i}" for i in range(10)], "b": ["x", "y"], "c": ["only"]}
    s1, f1 = split_groups(groups)
    s2, f2 = split_groups({k: list(reversed(v)) for k, v in groups.items()})
    assert s1 == s2 and f1 == f2
    assert sum(1 for (d, _), v in s1.items() if d == "a" and v == AUX_HOLDOUT) == 3
    assert sorted(v for (d, _), v in s1.items() if d == "b") == [AUX_DEV, AUX_HOLDOUT]
    assert s1[("c", "only")] == AUX_DEV
    assert set(f1.values()) <= set(range(FOLDS)) and len(f1) == 4
    # MIDI: a tempo map with a change, a 4/4 then 3/4, and a drum track.
    smf_bytes = make_smf(
        480,
        [(0, "on", 36), (240, "off", 36), (480, "on", 38), (720, "off", 38), (2400, "on", 42), (2640, "off", 42)],
        tempo=[(0, 500000), (960, 250000)],
        timesig=[(0, 4, 2), (1920, 3, 2)],
    )
    smf = parse_smf(smf_bytes)
    assert smf["division"] == 480 and len(smf["notes"]) == 3
    clock = Clock(smf["tempo"], 480)
    # 960 ticks at 120 bpm = 1.0 s; then 480 ticks per 0.25 s.
    assert abs(clock(960) - 1.0) < 1e-9 and abs(clock(1440) - 1.25) < 1e-9
    d = drum_onsets(smf)
    assert d["kick"] == [0.0] and d["snare"] == [0.5] and d["hat"] == [round(1.0 + (2400 - 960) / 480 * 0.25, 4)]
    beats, meters = beat_grid(smf, end_tick=3360)
    assert meters == [4, 3]
    assert [p for _, p in beats[:6]] == [1, 2, 3, 4, 1, 2]
    assert beats[0][0] == 0.0 and abs(beats[1][0] - 0.5) < 1e-9 and abs(beats[2][0] - 1.0) < 1e-9
    assert abs(beats[3][0] - 1.25) < 1e-9
    # 6/8 counts dotted quarters: two beats in a bar.
    six = parse_smf(make_smf(480, [(0, "on", 36), (10, "off", 36)], timesig=[(0, 6, 3)]))
    bs, ms = beat_grid(six, end_tick=2880)
    assert ms == [2] and [p for _, p in bs] == [1, 2, 1, 2]
    assert tempo_bpm([(0.0, 1), (0.5, 2), (1.0, 3)]) == 120.0
    cut, _ = beat_grid(smf, end_tick=3360, until=1.1)
    assert [t for t, _ in cut] == [0.0, 0.5, 1.0]
    # Two events at one tick: the later in the file holds, not the one with the smaller value.
    dup = parse_smf(make_smf(480, [(0, "on", 36), (10, "off", 36)], tempo=[(0, 500000), (0, 437956)], timesig=[(0, 2, 2), (0, 4, 2)]))
    assert dup["tempo"] == [(0, 437956)] and dup["timesig"] == [(0, 4, 4)], dup
    assert Clock(dup["tempo"], 480)(480) == 437956 / 1e6
    assert beat_grid(dup, end_tick=1920)[1] == [4]
    # The TD-11 pitches are Groove's only.
    td = parse_smf(make_smf(480, [(0, "on", 22), (10, "off", 22), (480, "on", 58), (490, "off", 58)]))
    assert drum_onsets(td, extra=TD11_EXTRA)["hat"] == [0.0] and drum_onsets(td, extra=TD11_EXTRA)["tom"] == [0.5]
    assert drum_onsets(td)["other"] == [0.0, 0.5]
    # The Slakh metadata reader.
    y = parse_yaml_map("UUID: abc\naudio_dir: stems\nstems:\n  S00:\n    inst_class: Piano\n    is_drum: false\n    program_num: 0\n  S01:\n    is_drum: true\n")
    assert y["stems"]["S01"]["is_drum"] is True and y["stems"]["S00"]["program_num"] == 0
    print("wc_common selftest ok")


if __name__ == "__main__":
    selftest()
