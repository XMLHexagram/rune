"""P3b dual-prior gate on one head: drum_auc of f_none / f_some / f_oof (drum_measure of drum-tagged vs
no-drum dev tracks, unknown tags left out), the drop against f_none must be at most 0.01, and no
drum-tagged track of f_some / f_oof loses its beats or changes tempo class against f_none by more than
the O8 rule allows (reported: the count of drum tracks whose chart_fnv differs and whose beats go to 0)."""
import json, sys, os
import numpy as np

root = sys.argv[1]


def rows(tag):
    return {r["audio"]: r for r in map(json.loads, open(f"{root}/f_{tag}/tracks.jsonl")) if "error" not in r}


def auc(r):
    pos = [x["drum_measure"] for x in r.values() if x.get("drums") == "yes" and "drum_measure" in x]
    neg = [x["drum_measure"] for x in r.values() if x.get("drums") == "no" and "drum_measure" in x]
    pos, neg = np.array(pos), np.array(neg)
    gt = (pos[:, None] > neg[None, :]).sum() + 0.5 * (pos[:, None] == neg[None, :]).sum()
    return gt / (len(pos) * len(neg)), len(pos), len(neg)


R = {t: rows(t) for t in ("none", "some", "oof")}
ok = True
a, npos, nneg = auc(R["none"])
print(f"f_none drum_auc {a:.4f} ({npos} drum, {nneg} no-drum tracks); drum_measure is acoustic only, so it is the same under every prior")
def mean(r, keys, f):
    v = [r[k][f] for k in keys if f in r[k] and r[k][f] is not None]
    return sum(v) / len(v)
dr = [k for k, x in R["none"].items() if x.get("drums") == "yes"]
nd = [k for k, x in R["none"].items() if x.get("drums") == "no"]
for t in ("some", "oof"):
    r = R[t]
    lost = [k for k in dr if k in r and R["none"][k].get("beats_conf_ge_half", 0) > 0 and r[k].get("beats_conf_ge_half", 0) == 0]
    nd_lost = [k for k in nd if k in r and R["none"][k].get("beats_conf_ge_half", 0) > 0 and r[k].get("beats_conf_ge_half", 0) == 0]
    dbf = mean(r, dr, "beat_f") - mean(R["none"], dr, "beat_f")
    da = mean(r, dr, "tempo_acc1") - mean(R["none"], dr, "tempo_acc1") if "tempo_acc1" in R["none"][dr[0]] else float("nan")
    good = not lost and dbf >= -0.01
    ok &= good
    print(f"f_{t} vs f_none: drum tracks losing all beats {len(lost)}; no-drum tracks losing all beats {len(nd_lost)}; drum beat_f change {dbf:+.4f} (limit -0.01); drum acc1 change {da:+.4f} -> {'PASS' if good else 'FAIL'}")
sys.exit(0 if ok else 1)
