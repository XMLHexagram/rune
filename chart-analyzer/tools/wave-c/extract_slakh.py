"""Slakh2100 redux (Zenodo 4599666, CC BY 4.0, FLAC): the truth of each mix from its MIDI, and the R3
spot check of that truth.

Layout under `<root>/slakh2100/slakh2100_flac_redux/{train,validation,test}/TrackNNNNN/`:
`mix.flac`, `all_src.mid` (the source multitrack MIDI: its hash groups tracks of one source),
`metadata.yaml` (per stem `is_drum`, `inst_class`, `program_num`), `MIDI/Sxx.mid` (what was rendered
into `stems/Sxx.flac`). The `omitted` folder (the authors' duplicates) is never read.

`rows(root)` writes, per mix, `<root>/truth/slakh2100/<TrackNNNNN>.beats` (the grid of the source
MIDI's tempo map and time signatures, up to the length of the mix) and `.json` (`drum_onsets` by
General MIDI class from the drum stems, `note_onsets` of the pitched stems, `meter`, `tempo_bpm`,
`stems`), and returns the manifest rows. Tracks with the same source MIDI hash are one group (they
land in one split) and only the first of them is kept. `spotcheck` is the R3 report.

usage: python3 -I extract_slakh.py --root AUX_ROOT [--report FILE]
       python3 -I extract_slakh.py --selftest
"""
import array
import collections
import hashlib
import json
import os
import struct
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wc_common as wc  # noqa: E402

DATASET = "slakh2100"
TOP = "slakh2100_flac_redux"
SPLITS = ("train", "validation", "test")


def flac_duration(path):
    """Seconds of a FLAC file, from its STREAMINFO block (sample rate and total samples)."""
    with open(path, "rb") as f:
        head = f.read(42)
    if head[:4] != b"fLaC" or (head[4] & 0x7F) != 0:
        raise ValueError("no STREAMINFO")
    rate = (head[18] << 12) | (head[19] << 4) | (head[20] >> 4)
    total = ((head[21] & 0x0F) << 32) | struct.unpack(">I", head[22:26])[0]
    return total / rate if rate else 0.0


def track_dirs(root):
    top = os.path.join(root, DATASET, TOP)
    for split in SPLITS:
        d = os.path.join(top, split)
        if os.path.isdir(d):
            for t in sorted(os.listdir(d)):
                if t.startswith("Track"):
                    yield split, t, os.path.join(d, t)


def read_stems(tdir):
    meta = wc.parse_yaml_map(open(os.path.join(tdir, "metadata.yaml"), encoding="utf-8").read())
    return meta.get("stems", {})


def midi_hash(tdir):
    with open(os.path.join(tdir, "all_src.mid"), "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


class ClockConflict(Exception):
    """The rendered stems of a track do not share one tempo map or one set of time signatures."""


def rendered_stems(tdir):
    """`({sid: parsed MIDI}, unrendered)`: the stems whose MIDI went into `stems/<sid>.flac`
    (`audio_rendered: true` in `metadata.yaml`), and how many stems have a MIDI file that did not.
    The mix is made of the first only."""
    out, unrendered = {}, 0
    for sid, st in sorted(read_stems(tdir).items()):
        path = os.path.join(tdir, "MIDI", f"{sid}.mid")
        if not os.path.isfile(path):
            continue
        if st.get("audio_rendered") is True:
            out[sid] = (st, wc.parse_smf(open(path, "rb").read()))
        else:
            unrendered += 1
    return out, unrendered


def shared_clock(stems, src):
    """The clock of the audio, as `(smf, origin)`: the tempo map and the time signatures the rendered
    stem files agree on (the renderer read those, not `all_src.mid`, whose duplicate events at one
    tick can differ). A stem file without a tempo (or time signature) event says nothing about it; if
    no stem has one, the source's is used (`origin` says which). Two stems that disagree raise
    `ClockConflict`."""
    division = {smf["division"] for _st, smf in stems.values()}
    if len(division) != 1:
        raise ClockConflict("ticks per quarter differ")
    clock = {"division": division.pop(), "end": 0}
    origin = {}
    for field in ("tempo", "timesig"):
        values = {tuple(smf[field]) for _st, smf in stems.values() if smf[field]}
        if len(values) > 1:
            raise ClockConflict(f"the {field} of the rendered stems differ")
        if values:
            clock[field], origin[field] = list(values.pop()), "stems"
        else:
            clock[field], origin[field] = src[field], "source"
    return clock, origin


def convert_track(tdir):
    """`(events, beats, meters)` of one track (`None` if its rendered stems disagree on the clock
    or none was rendered). The clock is the rendered stems' tempo map; only the stems that were
    rendered make the onsets."""
    src = wc.parse_smf(open(os.path.join(tdir, "all_src.mid"), "rb").read())
    stems, unrendered = rendered_stems(tdir)
    if not stems:
        return None
    if src["division"] not in {smf["division"] for _st, smf in stems.values()}:
        src = dict(src, tempo=[], timesig=[])
    try:
        clock_smf, origin = shared_clock(stems, src)
    except ClockConflict:
        return None
    drums = {c: [] for c in wc.DRUM_CLASSES}
    pitched, drum_stems, pitched_stems = [], [], []
    for sid, (st, smf) in stems.items():
        smf = dict(smf, tempo=clock_smf["tempo"])
        if st.get("is_drum"):
            drum_stems.append(sid)
            for c, v in wc.drum_onsets(smf).items():
                drums[c].extend(v)
        else:
            pitched_stems.append(sid)
            pitched.extend(wc.note_onsets(smf))
    dur = flac_duration(os.path.join(tdir, "mix.flac"))
    beats, meters = wc.beat_grid(clock_smf, end_tick=10**9, until=dur)
    events = {
        "drum_onsets": {c: sorted(set(v)) for c, v in drums.items()},
        "note_onsets": sorted(set(pitched)),
        "meter": meters[0],
        "meters": meters,
        "tempo_bpm": wc.tempo_bpm(beats),
        "duration": round(dur, 3),
        "stems": {"drum": drum_stems, "pitched": pitched_stems, "not_rendered": unrendered},
        "clock_from": origin,
    }
    return events, beats, meters


def rows(root):
    """`(rows, stats)`: the manifest rows and how many tracks were left out (`dup_source`: a source
    MIDI seen before; `clock_conflict`: the rendered stems disagree on the clock, or none rendered)."""
    out_dir = os.path.join(root, "truth", DATASET)
    os.makedirs(out_dir, exist_ok=True)
    seen, result = {}, []
    stats = {"dup_source": 0, "clock_conflict": 0}
    for split, name, tdir in track_dirs(root):
        if not os.path.isfile(os.path.join(tdir, "all_src.mid")):
            continue
        h = midi_hash(tdir)
        if h in seen:
            stats["dup_source"] += 1
            continue
        converted = convert_track(tdir)
        if converted is None:
            stats["clock_conflict"] += 1
            continue
        seen[h] = name
        events, beats, _ = converted
        wc.write_beats(os.path.join(out_dir, f"{name}.beats"), beats)
        events["source_split"] = split
        wc.dump(events, os.path.join(out_dir, f"{name}.json"))
        result.append(
            {
                "key": f"{DATASET}:{name}",
                "dataset": DATASET,
                "audio": f"{DATASET}/{TOP}/{split}/{name}/mix.flac",
                "truth": {"beats": f"truth/{DATASET}/{name}.beats", "events": f"truth/{DATASET}/{name}.json"},
                "group": f"{DATASET}:{h[:16]}",
                "license_tier": "L1",
                "truth_kind": "exact-synth",
            }
        )
    return result, stats


# ---- R3: the General MIDI drum map and the tempo map, checked against the audio ----

SR = 22050
HOP = 110  # 5 ms


def decode_f32(path, rate=SR):
    """Mono float samples at `rate` of an audio file, through ffmpeg."""
    p = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", path, "-ac", "1", "-ar", str(rate), "-f", "f32le", "-"],
        capture_output=True,
        check=True,
    )
    a = array.array("f")
    a.frombytes(p.stdout)
    return a


def band_flux(x, kind):
    """The positive change of the energy per 5 ms hop in a band: `low` (below 150 Hz), `mid` (above
    1.5 kHz) or `high` (above 6 kHz), with one-pole filters."""
    import math

    def a_of(fc):
        return 1.0 - math.exp(-2.0 * math.pi * fc / SR)

    if kind == "low":
        lows = [a_of(150.0)]
    elif kind == "mid":
        lows = [a_of(1500.0)]
    else:
        lows = [a_of(6000.0)]
    a = lows[0]
    y, env = 0.0, []
    acc, n = 0.0, 0
    for v in x:
        y += a * (v - y)
        z = y if kind == "low" else v - y
        acc += z * z
        n += 1
        if n == HOP:
            env.append(acc / HOP)
            acc, n = 0.0, 0
    flux = [0.0] + [max(0.0, env[i] - env[i - 1]) for i in range(1, len(env))]
    return flux


def align(flux, onsets, span=0.1):
    """How the onsets sit on a flux: `(best_lag_s, ratio, hit)`, the lag in `[-span, span]` where
    the mean flux under the onsets is the largest, that mean over the mean flux of the whole file,
    and the share of onsets (at that lag) whose flux is over 3 times that mean."""
    if not onsets or not flux:
        return None
    mean_all = sum(flux) / len(flux) or 1e-30
    best = None
    steps = int(round(span / (HOP / SR)))
    for k in range(-steps, steps + 1):
        lag = k * HOP / SR
        vals = []
        for t in onsets:
            h = int(round((t + lag) * SR / HOP))
            if 0 <= h < len(flux):
                vals.append(max(flux[max(h - 1, 0) : h + 2]))
        if vals:
            m = sum(vals) / len(vals)
            if best is None or m > best[1]:
                best = (lag, m, sum(1 for v in vals if v > 3 * mean_all) / len(vals))
    if best is None:
        return None
    return best[0], best[1] / mean_all, best[2]


def spotcheck(root, report, n_tracks=24, n_scan=300):
    tracks = [t for t in track_dirs(root) if os.path.isfile(os.path.join(t[2], "all_src.mid"))]
    L = [f"# Wave C C0 R3 spot check: Slakh2100 redux ({len(tracks)} non-omitted tracks found)", ""]
    # 1. The tempo map and the time signatures of the source MIDI over a scan of tracks.
    step = max(1, len(tracks) // n_scan)
    scan = tracks[::step]
    tempo_counts, ts_counts, const_tempo, stem_has_tempo, stem_tempo_equal, stem_total = [], collections.Counter(), 0, 0, 0, 0
    div_counts = collections.Counter()
    for _split, _name, tdir in scan:
        src = wc.parse_smf(open(os.path.join(tdir, "all_src.mid"), "rb").read())
        tempo_counts.append(len(src["tempo"]))
        div_counts[src["division"]] += 1
        if len({us for _, us in src["tempo"]}) <= 1:
            const_tempo += 1
        for _t, num, den in src["timesig"] or [(0, 4, 4)]:
            ts_counts[f"{num}/{den}"] += 1
        for sid in sorted(read_stems(tdir))[:3]:
            p = os.path.join(tdir, "MIDI", f"{sid}.mid")
            if os.path.isfile(p):
                smf = wc.parse_smf(open(p, "rb").read())
                stem_total += 1
                if smf["tempo"]:
                    stem_has_tempo += 1
                    if smf["tempo"] == src["tempo"] and smf["division"] == src["division"]:
                        stem_tempo_equal += 1
    # The clock the audio was rendered with, over every track: the rendered stems' tempo map and time
    # signatures against `all_src.mid`'s, and the stems that were not rendered.
    n_diff_tempo = n_diff_sig = n_conflict = n_unrendered = n_all = n_dup_tick = 0
    probe = {}
    for _split, name, tdir in tracks:
        src = wc.parse_smf(open(os.path.join(tdir, "all_src.mid"), "rb").read())
        stems, unrendered = rendered_stems(tdir)
        n_all += 1
        n_unrendered += unrendered > 0
        if not stems:
            n_conflict += 1
            continue
        try:
            clock_smf, origin = shared_clock(stems, src)
        except ClockConflict:
            n_conflict += 1
            continue
        if origin["tempo"] == "stems" and clock_smf["tempo"] != src["tempo"]:
            n_diff_tempo += 1
        if origin["timesig"] == "stems" and clock_smf["timesig"] != src["timesig"]:
            n_diff_sig += 1
        if name in ("Track01972", "Track00649", "Track01930"):
            probe[name] = (
                [round(60e6 / us, 2) for _t, us in src["tempo"]][:3],
                [round(60e6 / us, 2) for _t, us in clock_smf["tempo"]][:3],
                src["timesig"][:3],
                clock_smf["timesig"][:3],
                unrendered,
            )
    L += [
        "## The clock of the audio: rendered stems against `all_src.mid` (every track)",
        "",
        f"- tracks: {n_all}; with a stem whose MIDI was not rendered (`audio_rendered: false`, its notes are left out): {n_unrendered}",
        f"- tracks whose rendered stems give a tempo map other than `all_src.mid`'s: {n_diff_tempo}; another time-signature set: {n_diff_sig}",
        f"- tracks whose rendered stems disagree with each other (or none rendered): {n_conflict} (left out of the corpus)",
        "- the tempo map and the time signatures are those of the rendered stems. Events at one tick keep the file order (the later one holds); sorting them by value, as an earlier version did, gave Track01972 120 bpm where the stems and the audio have 137. A stem whose MIDI was not rendered (Track01930 S14) adds no onsets.",
    ]
    for name, (st_src, st_clock, sg_src, sg_clock, un) in sorted(probe.items()):
        L.append(f"- {name}: `all_src.mid` tempo {st_src} bpm, stems {st_clock} bpm; `all_src.mid` time signatures {sg_src}, stems {sg_clock}; not rendered: {un}")
    L += [""]
    L += [
        f"## MIDI tempo map (scan of {len(scan)} tracks, every {step}th)",
        "",
        f"- tempo events per `all_src.mid`: min {min(tempo_counts)}, median {wc.median(tempo_counts)}, max {max(tempo_counts)}",
        f"- tracks with at most one distinct tempo: {const_tempo} of {len(scan)}",
        f"- time signature events by signature: {dict(ts_counts.most_common(8))}",
        f"- ticks per quarter: {dict(div_counts)}",
        f"- stem files read: {stem_total}; with a tempo map of their own: {stem_has_tempo}; equal to the source's: {stem_tempo_equal}",
        "",
    ]
    # 2. The General MIDI drum map: every pitch the drum stems use, over the scan.
    hist = collections.Counter()
    for _split, _name, tdir in scan:
        for sid, st in read_stems(tdir).items():
            p = os.path.join(tdir, "MIDI", f"{sid}.mid")
            if st.get("is_drum") and os.path.isfile(p):
                for _on, _off, _ch, pitch, _v in wc.parse_smf(open(p, "rb").read())["notes"]:
                    hist[pitch] += 1
    total = sum(hist.values()) or 1
    unmapped = {p: c for p, c in hist.items() if p not in wc.GM_DRUM_CLASS}
    by_class = collections.Counter()
    for p, c in hist.items():
        by_class[wc.GM_DRUM_CLASS.get(p, "other")] += c
    L += [
        "## General MIDI drum pitches used by the drum stems (scan above)",
        "",
        f"- notes: {total}; by class: { {k: round(v / total, 4) for k, v in by_class.most_common()} }",
        f"- most used pitches: {hist.most_common(12)}",
        f"- pitches outside the map (class `other`): {sorted(unmapped.items())} = {round(sum(unmapped.values()) / total, 5)} of the notes",
        "",
    ]
    # 3. The map and the clock against the audio of the drum stems.
    L += [
        "## MIDI against the audio of the drum stems",
        "",
        "For each class the mean energy-flux of its band under the MIDI onsets, as a multiple of the file mean, and the lag where it peaks (within +-100 ms), under the clock of the rendered stems (`shared_clock`). kick: below 150 Hz; snare: above 1.5 kHz; hat: above 6 kHz. `hit` is the share of onsets over 3 times the mean.",
        "",
        "| track | class | onsets | best lag (ms) | flux ratio | hit |",
        "|---|---|---|---|---|---|",
    ]
    pick = tracks[:: max(1, len(tracks) // n_tracks)][:n_tracks]
    summary = collections.defaultdict(list)
    first_offsets = []
    for _split, name, tdir in pick:
        stems, _unrendered = rendered_stems(tdir)
        drums = [s for s, (st, _smf) in stems.items() if st.get("is_drum")]
        if not drums:
            continue
        src = wc.parse_smf(open(os.path.join(tdir, "all_src.mid"), "rb").read())
        try:
            clock_smf, _o = shared_clock(stems, src)
        except ClockConflict:
            continue
        ons = wc.drum_onsets(dict(stems[drums[0]][1], tempo=clock_smf["tempo"]))
        x = decode_f32(os.path.join(tdir, "stems", f"{drums[0]}.flac"))
        for cls, band in (("kick", "low"), ("snare", "mid"), ("hat", "high")):
            r = align(band_flux(x, band), ons[cls])
            if r:
                lag, ratio, hit = r
                summary[cls].append((lag, ratio, hit))
                L.append(f"| {name} | {cls} | {len(ons[cls])} | {lag * 1000:+.0f} | {ratio:.1f} | {hit:.2f} |")
        allons = sorted(t for c in wc.DRUM_CLASSES for t in ons[c])
        if allons:
            flux = band_flux(x, "mid")
            floor = max(flux) * 0.1 if flux else 0.0
            audio_first = next((i * HOP / SR for i, v in enumerate(flux) if v > floor), None)
            if audio_first is not None:
                first_offsets.append(audio_first - allons[0])
    L += ["", "## Summary of the alignment", ""]
    for cls in ("kick", "snare", "hat"):
        v = summary.get(cls, [])
        if v:
            lags = [a for a, _, _ in v]
            L.append(
                f"- {cls}: {len(v)} drum stems; median best lag {wc.median(lags) * 1000:+.0f} ms, lag range [{min(lags) * 1000:+.0f}, {max(lags) * 1000:+.0f}] ms; median flux ratio {wc.median([b for _, b, _ in v]):.1f}; median hit {wc.median([c for _, _, c in v]):.2f}"
            )
    if first_offsets:
        L.append(f"- first audible drum hit minus first MIDI drum note (s): median {wc.median(first_offsets):+.3f}, range [{min(first_offsets):+.3f}, {max(first_offsets):+.3f}]")
    aligned = all(
        summary.get(c) and abs(wc.median([a for a, _, _ in summary[c]])) <= 0.02 and wc.median([b for _, b, _ in summary[c]]) >= 3
        for c in ("kick", "snare")
    )
    L += [
        "",
        "## Verdict",
        "",
        "- General MIDI drum map: " + ("the pitches the stems use are in the map (see the share outside it)" if not unmapped or sum(unmapped.values()) / total < 0.01 else "pitches outside the map carry more than 1 % of the notes: the class `other` is reported, not scored as a drum class"),
        "- clock: " + ("the rendered stems' tempo map puts kick and snare onsets on the audio within 20 ms (median) with a flux over 3 times the mean" if aligned else "NOT confirmed: the kick or snare alignment is outside 20 ms or weak; see the table"),
        "",
    ]
    os.makedirs(os.path.dirname(report), exist_ok=True)
    open(report, "w", encoding="utf-8").write("\n".join(L) + "\n")
    return aligned


# ---- selftest ----


def selftest():
    # STREAMINFO: 44100 Hz, 441000 samples = 10 s.
    rate, total = 44100, 441000
    packed = (rate << 44) | (1 << 41) | (15 << 36) | total
    info = b"\x00" * 10 + packed.to_bytes(8, "big") + b"\x00" * 16
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, "a.flac")
        open(p, "wb").write(b"fLaC" + b"\x00\x00\x00\x22" + info)
        assert abs(flac_duration(p) - 10.0) < 1e-9
        # A track: a source MIDI (120 bpm, 4/4), a drum stem and a pitched stem.
        tdir = os.path.join(d, DATASET, TOP, "train", "Track00001")
        os.makedirs(os.path.join(tdir, "MIDI"))
        src = wc.make_smf(480, [(0, "on", 60), (10, "off", 60)], tempo=[(0, 500000)], timesig=[(0, 4, 2)])
        open(os.path.join(tdir, "all_src.mid"), "wb").write(src)
        open(os.path.join(tdir, "MIDI", "S00.mid"), "wb").write(wc.make_smf(480, [(0, "on", 36), (10, "off", 36), (480, "on", 38), (490, "off", 38)]))
        open(os.path.join(tdir, "MIDI", "S01.mid"), "wb").write(wc.make_smf(480, [(960, "on", 60), (1000, "off", 60)]))
        # A stem whose MIDI was not rendered (`audio_rendered: false`) adds no onsets; the source MIDI
        # has two tempos at tick 0 (137 and 120 bpm) where the rendered stem files have one.
        open(os.path.join(tdir, "MIDI", "S02.mid"), "wb").write(wc.make_smf(480, [(1440, "on", 62), (1450, "off", 62)]))
        open(os.path.join(tdir, "all_src.mid"), "wb").write(wc.make_smf(480, [(0, "on", 60), (10, "off", 60)], tempo=[(0, 437956), (0, 500000)], timesig=[(0, 4, 2)]))
        for sid in ("S00", "S01"):
            path = os.path.join(tdir, "MIDI", f"{sid}.mid")
            smf = wc.parse_smf(open(path, "rb").read())
            ev = [(a, "on", p) for a, _b, _c, p, _v in smf["notes"]] + [(b, "off", p) for _a, b, _c, p, _v in smf["notes"]]
            open(path, "wb").write(wc.make_smf(480, sorted(ev), tempo=[(0, 437956)], timesig=[(0, 4, 2)]))
        open(os.path.join(tdir, "metadata.yaml"), "w").write(
            "stems:\n  S00:\n    is_drum: true\n    audio_rendered: true\n  S01:\n    is_drum: false\n    audio_rendered: true\n  S02:\n    is_drum: false\n    audio_rendered: false\n"
        )
        open(os.path.join(tdir, "mix.flac"), "wb").write(b"fLaC" + b"\x00\x00\x00\x22" + info)
        # The same source in another track, and the omitted folder, which is never read.
        t2 = os.path.join(d, DATASET, TOP, "validation", "Track00002")
        os.makedirs(os.path.join(t2, "MIDI"))
        for f in ("all_src.mid", "metadata.yaml", "mix.flac"):
            open(os.path.join(t2, f), "wb").write(open(os.path.join(tdir, f), "rb").read())
        om = os.path.join(d, DATASET, TOP, "omitted", "Track00003")
        os.makedirs(om)
        # The source MIDI of the second track is the same file (the metadata is copied below).
        open(os.path.join(t2, "all_src.mid"), "wb").write(open(os.path.join(tdir, "all_src.mid"), "rb").read())
        r, stats = rows(d)
        assert len(r) == 1 and stats == {"dup_source": 1, "clock_conflict": 0} and r[0]["key"] == "slakh2100:Track00001"
        assert r[0]["group"].startswith("slakh2100:") and len(r[0]["group"]) == len("slakh2100:") + 16
        ev = json.load(open(os.path.join(d, "truth", DATASET, "Track00001.json")))
        assert ev["drum_onsets"]["kick"] == [0.0] and ev["drum_onsets"]["snare"] == [round(0.437956, 4)]
        # 437956 us per quarter is 137 bpm: the rendered stems' tempo, not the source's last event.
        assert ev["meter"] == 4 and abs(ev["tempo_bpm"] - 137.0) < 0.1, ev["tempo_bpm"]
        assert ev["note_onsets"] == [round(960 * 437956 / 480e6, 4)], "the un-rendered stem has no onsets"
        assert ev["stems"]["not_rendered"] == 1 and ev["clock_from"] == {"tempo": "stems", "timesig": "stems"}
        beats = open(os.path.join(d, "truth", DATASET, "Track00001.beats")).read().split("\n")
        assert beats[0] == "0.0000\t1" and beats[1] == f"{437956 / 1e6:.4f}\t2"
        # Two rendered stems that disagree on the tempo: the track is left out and counted.
        t4 = os.path.join(d, DATASET, TOP, "test", "Track00004")
        os.makedirs(os.path.join(t4, "MIDI"))
        open(os.path.join(t4, "all_src.mid"), "wb").write(wc.make_smf(480, [(0, "on", 61), (10, "off", 61)], tempo=[(0, 500000)]))
        open(os.path.join(t4, "mix.flac"), "wb").write(b"fLaC" + b"\x00\x00\x00\x22" + info)
        for sid, us in (("S00", 500000), ("S01", 400000)):
            open(os.path.join(t4, "MIDI", f"{sid}.mid"), "wb").write(wc.make_smf(480, [(0, "on", 36), (10, "off", 36)], tempo=[(0, us)]))
        open(os.path.join(t4, "metadata.yaml"), "w").write("stems:\n  S00:\n    is_drum: true\n    audio_rendered: true\n  S01:\n    is_drum: false\n    audio_rendered: true\n")
        r, stats = rows(d)
        assert len(r) == 1 and stats["clock_conflict"] == 1
    # The alignment score finds a lag and a ratio on a synthetic flux.
    flux = [0.0] * 2000
    on = [1.0, 2.0, 3.0, 4.0]
    for t in on:
        flux[int(round((t + 0.02) * SR / HOP))] = 1.0
    lag, ratio, hit = align(flux, on)
    assert abs(lag - 0.02) <= 2 * HOP / SR and ratio > 50 and hit == 1.0
    print("extract_slakh selftest ok")


def main(argv):
    if "--selftest" in argv:
        return selftest()
    if "--root" not in argv:
        wc.die("usage: extract_slakh.py --root AUX_ROOT [--report FILE] | --selftest")
    root = argv[argv.index("--root") + 1]
    if "--report" in argv:
        ok = spotcheck(root, argv[argv.index("--report") + 1])
        print("spot check:", "aligned" if ok else "NOT aligned")
        return
    r, stats = rows(root)
    print(f"slakh2100: {len(r)} tracks kept, {stats}, {len({x['group'] for x in r})} groups")


if __name__ == "__main__":
    main(sys.argv[1:])
