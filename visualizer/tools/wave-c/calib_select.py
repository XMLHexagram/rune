"""The selection of Wave C C2d/C2e on the grids of `note_calib` (and the drum grids of C2e): a nested
5-fold, group-wise out-of-fold choice, with the gates of the pre-registration (`P5-PARAMS.md#wc-c2d`).

For one group of at most 3 fields and its grid (`note_calib grid ... --out G.json`):

1. The objective of a point on a set of tracks is the macro mean over the domains of the mean F of
   the tracks of the domain (each domain counts once, whatever its size). A domain with no truth at
   all (`n_truth` is 0 on every track: the real recordings of C2e have no drums) is left out of the
   objective and the bootstrap; it only counts in `n_est_ratio`, its false alarms.
2. `chosen`: the point of the highest objective on all tracks. `interior`: in none of the fields it
   is the least or the greatest value of the grid (an edge is `swept, unstable`).
3. For each outer fold k: the point of the highest objective on the tracks of the other folds, and
   the paired change of every track of fold k against the incumbent at that point. Together the
   tracks have one out-of-fold change each. `agree`: the number of folds whose point is `chosen`.
4. `response`: the share of tracks whose number of estimated notes at `chosen` is not the
   incumbent's (the counter in the branch).
5. The cluster bootstrap (the `group` of a row - a player, a song, a performer - resampled as one
   within each domain, B = 2000, seed fixed) of the
   out-of-fold macro change `delta` and of each domain's: `p` is the share of resamples with
   `delta <= MARGIN` (one-sided H0: delta <= 0.002), the lower bound of a domain is its 2.5th
   percentile.
6. Holm step-down over the groups of a sub-phase, at alpha = 0.025.

A group is `accepted` when: interior, agree >= 4, response >= 5 %, Holm passes, and the lower bound
of the GuitarSet and SMD domains is above -0.01. Nothing else is read; a group that fails keeps its
values and its reason.

usage: python3 -I -B calib_select.py select --grid G.json --fields A,B [--group NAME] --out R.json
       python3 -I -B calib_select.py holm R1.json R2.json ... --out H.json
       python3 -I -B calib_select.py compare --grid G.json --a LABEL --b LABEL [--out R.json]
       python3 -I -B calib_select.py --selftest
"""
import argparse
import json
import random
import sys

MARGIN = 0.002
ALPHA = 0.025
NONINF = -0.01
BOOT = 2000
SEED = 0x5EED_C2D
NONINF_DOMAINS = ("guitarset", "smd")


def load(path):
    doc = json.load(open(path, encoding="utf-8"))
    points = {}
    for p in doc["points"]:
        points[p["label"]] = {"sets": p["sets"], "rows": {r["key"]: r for r in p["rows"]}}
    return doc, points


def macro(values_by_domain):
    ms = [sum(v) / len(v) for v in values_by_domain.values() if v]
    return sum(ms) / len(ms) if ms else 0.0


def objective(point, keys, domain_of, metric="f50"):
    by = {}
    for k in keys:
        by.setdefault(domain_of[k], []).append(point["rows"][k][metric])
    return macro(by)


def scored_domains(rows):
    """The domains with any truth: a row without `n_truth` (a melody grid) counts as having it."""
    truth = {}
    for r in rows.values():
        truth[r["domain"]] = truth.get(r["domain"], 0) + r.get("n_truth", 1)
    return {d for d, n in truth.items() if n > 0}


def edges(points, fields):
    """`{field: (least, greatest)}` of the values a field takes on the grid."""
    out = {}
    for f in fields:
        vals = sorted({p["sets"].get(f) for p in points.values() if f in p["sets"]})
        out[f] = (vals[0], vals[-1]) if vals else (None, None)
    return out


def boot(delta, group_of, domain_of, rng):
    """Bootstrap of the macro change and of each domain's: groups resampled within each domain."""
    doms = {}
    for k, d in delta.items():
        doms.setdefault(domain_of[k], {}).setdefault(group_of[k], []).append(d)
    macros, per = [], {d: [] for d in doms}
    for _ in range(BOOT):
        means = []
        for d, groups in doms.items():
            names = sorted(groups)
            pick = [groups[names[rng.randrange(len(names))]] for _ in names]
            vals = [x for g in pick for x in g]
            m = sum(vals) / len(vals)
            per[d].append(m)
            means.append(m)
        macros.append(sum(means) / len(means))
    return macros, per


def pct(sorted_vals, q):
    return sorted_vals[min(len(sorted_vals) - 1, max(0, int(q * len(sorted_vals))))]


def select(doc, points, fields, group_name, incumbent="inc"):
    inc = points[incumbent]
    all_keys = sorted(inc["rows"])
    rows0 = inc["rows"]
    domain_of = {k: rows0[k]["domain"] for k in all_keys}
    scored = scored_domains(rows0)
    keys = [k for k in all_keys if domain_of[k] in scored]
    fold_of = {k: rows0[k]["fold"] for k in keys}
    group_of = {k: rows0[k].get("group", k) for k in keys}
    labels = [l for l in points if l != incumbent and not l.startswith("iec:")]
    best = lambda ks: max(labels, key=lambda l: (objective(points[l], ks, domain_of), l))  # noqa: E731
    chosen = best(keys)
    ed = edges({l: points[l] for l in labels}, fields)
    interior = all(
        points[chosen]["sets"].get(f) not in ed[f] for f in fields if f in points[chosen]["sets"]
    )
    folds = sorted({fold_of[k] for k in keys})
    fold_choice, delta = {}, {}
    for f in folds:
        train = [k for k in keys if fold_of[k] != f]
        test = [k for k in keys if fold_of[k] == f]
        if not train or not test:
            continue
        pick = best(train)
        fold_choice[f] = pick
        for k in test:
            delta[k] = points[pick]["rows"][k]["f50"] - inc["rows"][k]["f50"]
    agree = sum(1 for l in fold_choice.values() if l == chosen)
    changed = sum(
        1 for k in all_keys if points[chosen]["rows"][k]["n_est"] != inc["rows"][k]["n_est"]
    )
    response = changed / len(all_keys)
    rng = random.Random(SEED)
    macros, per = boot(delta, group_of, domain_of, rng)
    macros.sort()
    by = {}
    for k, d in delta.items():
        by.setdefault(domain_of[k], []).append(d)
    est = macro(by)
    p = (1 + sum(1 for m in macros if m <= MARGIN)) / (BOOT + 1)
    domains = {}
    for d, vals in per.items():
        vals.sort()
        domains[d] = {
            "delta": sum(by[d]) / len(by[d]),
            "lower": pct(vals, 0.025),
            "upper": pct(vals, 0.975),
            "n": len(by[d]),
        }
    # The change at `chosen` on all tracks (in-sample), for the table.
    insample = {}
    for k in keys:
        insample.setdefault(domain_of[k], []).append(
            points[chosen]["rows"][k]["f50"] - inc["rows"][k]["f50"]
        )
    table = sorted(
        (
            {
                "label": l,
                "sets": points[l]["sets"],
                "J": objective(points[l], keys, domain_of),
                "n_est": sum(points[l]["rows"][k]["n_est"] for k in all_keys),
            }
            for l in labels
        ),
        key=lambda r: -r["J"],
    )
    # The counter of each field alone: the largest share of tracks whose number of estimates moves
    # when only that field is off its own value (the other fields of the point at the incumbent's).
    inc_vals = {}
    for l in labels:
        for f in fields:
            if f in points[l]["sets"]:
                inc_vals.setdefault(f, set()).add(points[l]["sets"][f])
    field_response = {}
    for f in fields:
        # The incumbent value of f is the one of the grid point whose rows equal the incumbent's in
        # every track when the rest are at theirs; read it as the most common value over the points.
        slices = {}
        for l in labels:
            sets = points[l]["sets"]
            others = tuple(sorted((g, v) for g, v in sets.items() if g != f))
            slices.setdefault(others, []).append(l)
        best_share = 0.0
        for group in slices.values():
            ref = next((l for l in group if all(
                points[l]["rows"][k]["n_est"] == inc["rows"][k]["n_est"] for k in all_keys)), None)
            if ref is None:
                continue
            for l in group:
                share = sum(1 for k in all_keys if points[l]["rows"][k]["n_est"] != inc["rows"][k]["n_est"]) / len(all_keys)
                best_share = max(best_share, share)
        field_response[f] = best_share
    # The estimates at `chosen` against the incumbent's, by domain: a domain with no truth (the real
    # recordings of C2e have no drums) reads this as its false alarms.
    n_ratio = {}
    for d in sorted(set(domain_of.values())):
        a = sum(inc["rows"][k]["n_est"] for k in all_keys if domain_of[k] == d)
        b = sum(points[chosen]["rows"][k]["n_est"] for k in all_keys if domain_of[k] == d)
        n_ratio[d] = (b / a) if a else None
    return {
        "n_est_ratio": n_ratio,
        "mode": doc.get("mode"),
        "field_response": field_response,
        "group": group_name,
        "fields": fields,
        "incumbent_J": objective(inc, keys, domain_of),
        "incumbent_n_est": sum(inc["rows"][k]["n_est"] for k in all_keys),
        "scored_domains": sorted(scored),
        "chosen": chosen,
        "chosen_sets": points[chosen]["sets"],
        "chosen_J": objective(points[chosen], keys, domain_of),
        "insample_delta": {d: sum(v) / len(v) for d, v in insample.items()},
        "edges": ed,
        "interior": interior,
        "fold_choice": {str(f): l for f, l in fold_choice.items()},
        "agree": agree,
        "folds": len(fold_choice),
        "response": response,
        "oof_delta": est,
        "oof_ci": [pct(macros, 0.025), pct(macros, 0.975)],
        "p_one_sided": p,
        "domains": domains,
        "top": table[:8],
        "points": len(labels),
    }


def holm(results):
    order = sorted(range(len(results)), key=lambda i: results[i]["p_one_sided"])
    m = len(results)
    out = [None] * m
    stop = False
    for rank, i in enumerate(order):
        threshold = ALPHA / (m - rank)
        ok = (not stop) and results[i]["p_one_sided"] <= threshold
        if not ok:
            stop = True
        out[i] = {"holm_threshold": threshold, "holm_pass": ok}
    return out


def verdict(r, h):
    why = []
    if not r["interior"]:
        why.append("the optimum is at an edge of the grid")
    if r["agree"] < 4:
        why.append(f"only {r['agree']} of {r['folds']} folds choose it")
    if r["response"] < 0.05:
        why.append(f"response {r['response']:.1%} under 5 %")
    if not h["holm_pass"]:
        why.append(f"Holm: p {r['p_one_sided']:.4f} over {h['holm_threshold']:.4f}")
    for d in NONINF_DOMAINS:
        if d in r["domains"] and r["domains"][d]["lower"] <= NONINF:
            why.append(f"{d} lower bound {r['domains'][d]['lower']:.4f} not above {NONINF}")
    # C2e: the hits on the real recordings (no drums in them) are false alarms; they may not grow by
    # more than a tenth.
    if r.get("mode") == "drums":
        ratio = r["n_est_ratio"].get("guitarset")
        if ratio is not None and ratio > 1.10:
            why.append(f"false alarms on the real recordings x{ratio:.2f}, over x1.10")
    if r["oof_delta"] <= MARGIN:
        why.append(f"out-of-fold change {r['oof_delta']:.4f} not above {MARGIN}")
    return (not why), why


def compare(points, a, b, incumbent="inc"):
    """Non-inferiority of point `b` against point `a` (no fit): the paired change per domain and its
    bootstrap interval."""
    scored = scored_domains(points[a]["rows"])
    keys = sorted(k for k, r in points[a]["rows"].items() if r["domain"] in scored)
    domain_of = {k: points[a]["rows"][k]["domain"] for k in keys}
    delta = {k: points[b]["rows"][k]["f50"] - points[a]["rows"][k]["f50"] for k in keys}
    macros, per = boot(
        delta, {k: points[a]["rows"][k].get("group", k) for k in keys}, domain_of, random.Random(SEED)
    )
    macros.sort()
    by = {}
    for k, d in delta.items():
        by.setdefault(domain_of[k], []).append(d)
    out = {"a": a, "b": b, "delta": macro(by), "ci": [pct(macros, 0.025), pct(macros, 0.975)]}
    out["domains"] = {}
    for d, vals in per.items():
        vals.sort()
        out["domains"][d] = {"delta": sum(by[d]) / len(by[d]), "lower": pct(vals, 0.025)}
    out["noninferior"] = all(
        out["domains"][d]["lower"] > NONINF for d in NONINF_DOMAINS if d in out["domains"]
    )
    out["n_est"] = [
        sum(points[a]["rows"][k]["n_est"] for k in keys),
        sum(points[b]["rows"][k]["n_est"] for k in keys),
    ]
    return out


def selftest():
    # Three domains, a point "x" better by 0.05 in every track, an edge point better still.
    rng = random.Random(1)
    keys = [(d, i) for d in ("guitarset", "slakh", "smd") for i in range(40)]

    def point(sets, gain, n):
        rows = []
        for d, i in keys:
            base = 0.4 + 0.1 * (i % 3) / 3
            rows.append(
                {"key": f"{d}{i}", "domain": d, "fold": i % 5, "f50": base + gain,
                 "n_est": n + (i % 2)}
            )
        return {"label": sets["label"], "sets": {"F": sets["F"]}, "rows": rows}

    pts = [
        point({"label": "inc", "F": 1.0}, 0.0, 10),
        point({"label": "a", "F": 0.5}, 0.05, 14),
        point({"label": "b", "F": 0.25}, 0.06, 18),
    ]
    doc = {"points": pts}
    json.dump(doc, open("/dev/null", "w"))
    points = {p["label"]: {"sets": p["sets"], "rows": {r["key"]: r for r in p["rows"]}} for p in pts}
    r = select(doc, points, ["F"], "t")
    assert r["chosen"] == "b" and not r["interior"], r["chosen"]
    ok, why = verdict(r, holm([r])[0])
    assert not ok and any("edge" in w for w in why)
    # Drop the edge point: "a" is the least value of the grid, so it is an edge too.
    del points["b"]
    r = select(doc, points, ["F"], "t")
    assert r["chosen"] == "a" and not r["interior"]
    # With three values the middle one is interior.
    points["d"] = {"sets": {"F": 1.0}, "rows": points["inc"]["rows"]}
    points["c"] = {"sets": {"F": 0.25}, "rows": {k: dict(v, f50=v["f50"] - 0.1) for k, v in points["inc"]["rows"].items()}}
    r = select(doc, points, ["F"], "t")
    assert r["chosen"] == "a" and r["interior"] and r["agree"] == 5 and r["response"] == 1.0
    ok, why = verdict(r, holm([r])[0])
    assert ok, why
    c = compare(points, "inc", "a")
    assert c["noninferior"] and abs(c["delta"] - 0.05) < 1e-9
    # The cluster bootstrap resamples a group as one: tracks of one group move together, so the
    # interval of 40 tracks in 2 groups is wider than that of 40 tracks in 40 groups.
    delta = {f"t{i}": (0.1 if i < 20 else -0.1) for i in range(40)}
    dom = {k: "d" for k in delta}
    wide, _ = boot(delta, {k: ("a" if int(k[1:]) < 20 else "b") for k in delta}, dom, random.Random(2))
    narrow, _ = boot(delta, {k: k for k in delta}, dom, random.Random(2))
    assert max(wide) - min(wide) > 1.5 * (max(narrow) - min(narrow))
    # A domain with no truth is not scored (only its false alarms count).
    rows = {"x": {"domain": "real", "n_truth": 0}, "y": {"domain": "music", "n_truth": 5},
            "z": {"domain": "mel"}}
    assert scored_domains(rows) == {"music", "mel"}
    print("selftest ok")
    return 0


def main(argv):
    if "--selftest" in argv:
        return selftest()
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("select")
    s.add_argument("--grid", required=True)
    s.add_argument("--fields", required=True)
    s.add_argument("--group", default="group")
    s.add_argument("--out", required=True)
    h = sub.add_parser("holm")
    h.add_argument("results", nargs="+")
    h.add_argument("--out", required=True)
    c = sub.add_parser("compare")
    c.add_argument("--grid", required=True)
    c.add_argument("--a", required=True)
    c.add_argument("--b", required=True)
    c.add_argument("--out")
    a = ap.parse_args(argv)
    if a.cmd == "select":
        doc, points = load(a.grid)
        r = select(doc, points, a.fields.split(","), a.group)
        json.dump(r, open(a.out, "w", encoding="utf-8"), indent=1)
        print(json.dumps({k: r[k] for k in ("group", "chosen", "interior", "agree", "response",
                                             "oof_delta", "p_one_sided")}))
    elif a.cmd == "holm":
        results = [json.load(open(p, encoding="utf-8")) for p in a.results]
        hs = holm(results)
        out = []
        for r, h in zip(results, hs):
            ok, why = verdict(r, h)
            out.append({"group": r["group"], "chosen": r["chosen"], "accepted": ok, "why": why, **h,
                        "p": r["p_one_sided"], "oof_delta": r["oof_delta"]})
        json.dump(out, open(a.out, "w", encoding="utf-8"), indent=1)
        print(json.dumps(out, indent=1))
    else:
        doc, points = load(a.grid)
        r = compare(points, a.a, a.b)
        if a.out:
            json.dump(r, open(a.out, "w", encoding="utf-8"), indent=1)
        print(json.dumps(r, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
