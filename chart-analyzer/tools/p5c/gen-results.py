"""Writes the Results text of each group of P5-PARAMS.md from the select outputs (faithful excerpts)."""
import json, os, re, sys

R = "/Volumes/SSD2T2/tmp/viz-arch/p5/5c"
PRE = "ec9a9f1a4"

NOTES = json.load(open("/Volumes/SSD2T2/tmp/viz-arch/p5/g-notes.json"))
LABEL = json.load(open("/Volumes/SSD2T2/tmp/viz-arch/p5/g-labels.json"))  # group -> list of [param, label, note]


def cpu(path):
    try:
        return json.load(open(path + "/summary.json"))["run"]["analysis_cpu_seconds"]
    except Exception:
        return None


def point_dirs(g, factor):
    d = f"{R}/{g}/{factor}"
    out = []
    if not os.path.isdir(d):
        return d, out
    for x in sorted(os.listdir(d)):
        if os.path.isdir(f"{d}/{x}") and os.path.exists(f"{d}/{x}/tracks.jsonl"):
            out.append(x)
    return d, out


def factor_block(g, factor, objs):
    lines = [f"#### `{factor}`", ""]
    curcpu = cpu(f"{R}/{g}/cur")
    d, pts = point_dirs(g, factor)
    for obj in objs:
        txt = open(f"{R}/{g}/{factor}.{obj}.select.txt").read().splitlines()
        lines.append(f"Objective `{obj}`. Raw directory: `/Volumes/SSD2T2/tmp/viz-arch/p5/5c/{g}/` (runs in `{factor}/`, select output `{factor}.{obj}.select.txt`, tables in `tables/`).")
        lines.append("")
        rows = [l for l in txt if l.startswith("| ") and not l.startswith("| value") and not l.startswith("| ---")]
        lines.append("| value | objective | gain vs current [95 % interval] | step gate | cumulative gate | plan_eval | constraints |")
        lines.append("|---|---|---|---|---|---|---|")
        for l in rows:
            cells = [c.strip() for c in l.strip("|").split("|")]
            if len(cells) >= 7:
                lines.append("| " + " | ".join(cells[:7]) + " |")
        lines.append("")
        for key in ("DECISION:", "Nested selection", "Fold choices", "Response (", "TOST", "Outcome by the nested protocol:"):
            for l in txt:
                if l.startswith(key):
                    lines.append(("- " + l[:600]).replace("|", "\\|"))
        lines.append("")
    # cost
    parts = []
    for p in pts:
        c = cpu(f"{d}/{p}")
        if c and curcpu:
            parts.append(f"{p.split('=',1)[-1]}: x{c / curcpu:.3f}")
    if parts:
        lines.append("Back-end cost (analysis CPU seconds of the run over the current run, one run each, cached front, so only the back end moves; not a gate here, the cumulative `perf_gate` is in `#perf`): " + "; ".join(parts) + ".")
        lines.append("")
    return lines


def group_results(g, factors):
    out = ["Results (5c; pre-registration commit `" + PRE + "`; all runs on the 838 non-corpus dev tracks, nested 5-fold grouped OOF with `P5-FOLDS.json`).", ""]
    out.append(NOTES.get(g, ""))
    out.append("")
    for name, objs in factors:
        out += factor_block(g, name, objs)
    out.append("Verdicts:")
    out.append("")
    out.append("| param | label | why |")
    out.append("|---|---|---|")
    for p, lab, why in LABEL[g]:
        out.append(f"| `{p}` | {lab} | {why} |")
    out.append("")
    return "\n".join(out)


FACT = {
    "G1": [("local_seconds", ["beat_f"]), ("local_floor", ["beat_f"])],
    "G2": [("min_max_bpm", ["acc2", "acc1"])],
    "G3": [("prior_bpm", ["acc1"]), ("feel_fast", ["acc1"]), ("fast_below", ["acc1"])],
    "G4": [("tempo_win", ["acc1"]), ("tempo_step", ["acc1"]), ("tempo_lag_window", ["acc1"])],
    "G5": [(f, ["acc1"]) for f in ("tempo_change", "anchor_width", "multiples", "double_tolerance", "evidence_floor", "bpm_span", "multiple_search_half_width")],
    "G6": [("feel_win", ["acc1"]), ("feel_step", ["acc1"]), ("feel_band", ["acc1"])],
    "G7": [(f, ["beat_f"]) for f in ("beat_tightness", "skipped_beat", "half_beat_span", "half_beat_min", "near_frames", "beat_tail")],
    "G8": [("clarity_from_range", ["ece_oof5"]), ("clarity_peak_half_width", ["ece_oof5"])],
    "G9": [("pulse_percentile", ["youden_usable_grid"]), ("min_pulse", ["youden_usable_grid"])],
    "G10": [("meters", ["down_f", "meter_acc"]), ("meter_min_beats", ["down_f", "meter_acc"]), ("downbeat_weights", ["down_f", "meter_acc"])],
    "G11": [("meter_margin", ["meter_ece"])],
}

if __name__ == "__main__":
    res = {g: group_results(g, FACT[g]) for g in FACT}
    json.dump(res, open("/Volumes/SSD2T2/tmp/viz-arch/p5/g-results.json", "w"))
    print({g: len(v) for g, v in res.items()})
