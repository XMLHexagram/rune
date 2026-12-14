import json, os, shutil, subprocess, hashlib
P = "/Volumes/SSD2T2/tmp/viz-arch/p5"
R = P + "/5c/G10"
fit = json.load(open(R + "/fit.json"))
folds = json.load(open("/Volumes/SSD2T2/rune-losse-cache/wt-viz-arch/chart-analyzer/P5-FOLDS.json"))["folds"]


def run(tag, w):
    out = f"{R}/{tag}"
    if os.path.exists(out + "/tracks.jsonl"):
        return out
    shutil.rmtree(out, ignore_errors=True)
    ws = ":".join(repr(x) for x in w)
    cmd = f"source {P}/common.sh; nice -n 5 {P}/bin/eval --out {out} $RUNFLAGS --set downbeat_weights={ws} > {out}.log 2>&1"
    subprocess.run(["bash", "-c", cmd], check=True)
    return out


for k, f in enumerate(fit["folds"]):
    run(f"w{k}", f["w"])
run("wall", fit["all"])
fold_of = {a: k for k, f in enumerate(folds) for a in f}
comp = R + "/oof"
shutil.rmtree(comp, ignore_errors=True)
os.makedirs(comp + "/charts")
rows = []
seen = set()
for k in range(5):
    for line in open(f"{R}/w{k}/tracks.jsonl"):
        r = json.loads(line)
        if fold_of.get(r["audio"]) == k:
            rows.append(line if line.endswith("\n") else line + "\n")
            seen.add(r["audio"])
for line in open(R + "/featrun/tracks.jsonl"):
    if json.loads(line)["audio"] not in seen:
        rows.append(line)
open(comp + "/tracks.jsonl", "w").writelines(rows)
print(len(rows), len(seen))
# charts: the base layout names are the same in every run; take fold k's file for its tracks
names = {}
for fn in os.listdir(R + "/featrun/charts"):
    names[fn] = None
cnt = 0
for fn in names:
    src = R + "/featrun/charts/" + fn
    best = src
    d = json.load(open(src))
    a = d.get("audio") or d.get("track", {}).get("audio") if isinstance(d, dict) else None
    if a in fold_of:
        best = f"{R}/w{fold_of[a]}/charts/{fn}"
        cnt += 1
    shutil.copy(best, comp + "/charts/" + fn)
print("charts from fold runs", cnt)
for fn in ("summary.json", "summary.md", "run_meta.json", "synthetic.jsonl", "tolerances.md"):
    shutil.copy(R + "/wall/" + fn, comp + "/" + fn)
