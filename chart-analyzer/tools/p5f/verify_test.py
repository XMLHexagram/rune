#!/usr/bin/env python3
"""5f §7.2 pre-registered checks on the 888-test run (reproducible; fixed seed).

Reads the raw artifacts under p5f/ and writes verify_test.json and verify_test.md.

What it computes
- Per line (L1: P5 None vs P3b None, L2: P5 Some vs P3b Some, L3: P5 Some vs P5 None):
  * per-track zero-regression check of the row metrics (tracks.jsonl);
  * the cell-balanced, group-bootstrap (2000 draws, seed SEED) 95 % interval of the paired
    difference (new - base) for beat_f, acc1 (tempo_acc1), acc2 (tempo_acc2), down_f,
    meter_acc, chart note F (note_eval chart f50, SMD test) and, for the two lines against
    the f57974b46 drivers' baseline, live note F (note_eval live f50, mean of the 6 settings);
  * the frozen-prediction paired ECE difference (new - base) of the beat confidence (`ece_bins`
    of the rows, nothing refit) and of the meter confidence (`meter_ece_bins`), upper bound.
- The Line 3 drum-tagged event-retention rule (rate_low/mid/high of the rows), with the one
  disclosed Rumba exception.

Cell balance and bootstrap follow `select.rs` (gating cells with the two pooled small cells,
corpus rows left out, groups from split.json resampled within each cell).
"""
import json, math, os, random, sys

def need(name):
    v = os.environ.get(name)
    if not v:
        raise SystemExit(f'set {name} (see README.md)')
    return v.rstrip('/')



P = need('P5F_DIR')
E = need('EVAL_DATA')
SEED = 5_150_000
REPS = 2000
MARGIN = 0.01
RUMBA = E + '/ballroom/BallroomData/Rumba-Misc/Media-103911.wav'
POOLED = {'ballroom/Rumba-American': 'ballroom/Rumba-Misc', 'corpus/rubato': 'corpus/built'}
RUNS = {
    'p5_none': f'{P}/none/eval/tracks.jsonl',
    'p5_some': f'{P}/some/eval/tracks.jsonl',
    'p3b_none': need('P3B_DIR') + '/test/none/eval/tracks.jsonl',
    'p3b_some': need('P3B_DIR') + '/test/some/eval/tracks.jsonl',
}
split = json.load(open(f'{E}/split.json'))
GROUPS = split['groups']
TEST = {k for k, v in split['assignments'].items() if v == 'test'}


def rows_of(path):
    rows = [json.loads(l) for l in open(path) if l.strip()]
    got = [r['audio'] for r in rows]
    assert len(got) == len(set(got)) == 888 and set(got) == TEST, path
    assert all(r['split'] == 'test' for r in rows), path
    assert all('error' not in r for r in rows), path
    return {r['audio']: r for r in rows}


def is_corpus(r):
    return r.get('dataset') == 'corpus' or str(r.get('cell', '')).startswith('corpus/')


def expected_meter(cell):
    if not cell.startswith('ballroom/'):
        return None
    return 3 if cell[len('ballroom/'):] in ('Waltz', 'VienneseWaltz') else 4


def ece_of(bins):
    tot = sum(b[0] for b in bins)
    if tot <= 0:
        return None
    return sum(b[0] / tot * abs(b[2] / b[0] - b[1] / b[0]) for b in bins if b[0] > 0)


def sum_bins(items):
    out = [[0.0, 0.0, 0.0] for _ in range(10)]
    for b in items:
        for o, x in zip(out, b):
            for k in range(3):
                o[k] += x[k]
    return out


# A "side" of a track is a float (a mean metric) or a bins list (an ECE metric).
def side(row, metric):
    if metric == 'beat_f':
        return row.get('beat_f')
    if metric == 'acc1':
        return row.get('tempo_acc1')
    if metric == 'acc2':
        return row.get('tempo_acc2')
    if metric == 'down_f':
        return row.get('down_f')
    if metric == 'meter_acc':
        w = expected_meter(row['cell'])
        if w is None or row.get('meter') is None:
            return None
        return float(row['meter'] == w)
    if metric == 'beat_ece':
        return row.get('ece_bins')
    if metric == 'meter_ece':
        # The rows of a run without --aux carry no meter_ece_bins: the same bins are made from the
        # frozen prediction (`meter_conf`, `meter`) as eval's --aux does (confidence read as
        # P(the Ballroom style's meter)), in the same 10 equal bins.
        w = expected_meter(row['cell'])
        if w is None or row.get('meter_conf') is None or row.get('meter') is None:
            return None
        c = row['meter_conf']
        k = min(int(max(0.0, min(1.0, c)) * 10), 9)
        bins = [[0.0, 0.0, 0.0] for _ in range(10)]
        bins[k] = [1.0, c, float(row['meter'] == w)]
        return bins
    raise KeyError(metric)


def stat(sides):
    sides = [s for s in sides if s is not None]
    if not sides:
        return None
    if isinstance(sides[0], list):
        return ece_of(sum_bins(sides))
    return sum(sides) / len(sides)


def paired(items, reps, rng):
    """items: [(cell, group, side_base, side_new)] -> (base, new, diffs sorted)."""
    cells = {}
    for cell, group, a, b in items:
        cells.setdefault(cell, {}).setdefault(group, []).append((a, b))
    def balanced(sel):
        vals = []
        for gs in cells.values():
            s = stat([x[sel] for g in gs.values() for x in g])
            if s is not None:
                vals.append(s)
        return sum(vals) / len(vals) if vals else None
    base, new = balanced(0), balanced(1)
    if base is None or new is None:
        return None
    cell_groups = [list(gs.values()) for gs in cells.values()]
    diffs = []
    for _ in range(reps):
        ba, nb = [], []
        for groups in cell_groups:
            sa, sb = [], []
            for _ in range(len(groups)):
                for a, b in groups[rng.randrange(len(groups))]:
                    sa.append(a)
                    sb.append(b)
            x, y = stat(sa), stat(sb)
            if x is not None and y is not None:
                ba.append(x)
                nb.append(y)
        if ba:
            diffs.append(sum(nb) / len(nb) - sum(ba) / len(ba))
    diffs.sort()
    return base, new, diffs, len(cells), sum(len(c) for c in cell_groups)


def pick(d, q):
    return d[min(len(d) - 1, round(q * (len(d) - 1)))]


def interval(items, key):
    rng = random.Random(f'{SEED}/{key}')
    r = paired(items, REPS, rng)
    if r is None:
        return None
    base, new, diffs, ncell, ngroups = r
    return {'base': base, 'new': new, 'point': new - base, 'lo95': pick(diffs, 0.025),
            'hi95': pick(diffs, 0.975), 'cells': ncell, 'groups': ngroups, 'tracks': len(items)}


def gcell(cell):
    return POOLED.get(cell, cell)


def note_rows(path, suffix):
    """note_eval rows -> {audio: f50 (mean over the matching keys)}"""
    doc = json.load(open(path))
    acc = {}
    for k, v in doc['rows'].items():
        audio, _, tag = k.rpartition('|')
        if suffix is None or tag == suffix or (suffix == 'live' and tag != 'chart'):
            acc.setdefault(audio, []).append(v['f50'])
    return {a: sum(x) / len(x) for a, x in acc.items()}


def main():
    runs = {k: rows_of(v) for k, v in RUNS.items()}
    out = {'seed': SEED, 'reps': REPS, 'margin': MARGIN, 'lines': {}}
    lines = {
        'L1 P5 None vs P3b None': ('p3b_none', 'p5_none'),
        'L2 P5 Some vs P3b Some': ('p3b_some', 'p5_some'),
        'L3 P5 Some vs P5 None': ('p5_none', 'p5_some'),
    }
    # zero-regression: per-track equality of the row metrics against the base
    fields = ['beat_f', 'tempo_acc1', 'tempo_acc2', 'down_f', 'meter', 'meter_conf', 'bpm', 'n_beats',
              'chart_fnv', 'ece_bins', 'meter_ece_bins', 'rate_low', 'rate_mid', 'rate_high']
    rows_md = []
    notes = {
        'L1 P5 None vs P3b None': ('chart', 'p5_none', 'f57974b46_none'),
        'L2 P5 Some vs P3b Some': ('chart', 'p5_some', 'f57974b46_some'),
        'L3 P5 Some vs P5 None': ('chart', 'p5_some', 'p5_none'),
    }
    note_files = {k: f'{P}/note/{k}.json' for k in
                  ['chart_p5_none', 'chart_p5_some', 'chart_base_none', 'chart_base_some',
                   'live_p5', 'live_base']}
    have_notes = all(os.path.exists(f) for f in note_files.values())
    if have_notes:
        nc = {k: note_rows(f, 'chart') for k, f in note_files.items() if k.startswith('chart')}
        nl = {k: note_rows(f, 'live') for k, f in note_files.items() if k.startswith('live')}
    for name, (b, n) in lines.items():
        base, new = runs[b], runs[n]
        res = {}
        diff_tracks = {}
        for f in fields:
            d = [a for a in TEST if base[a].get(f) != new[a].get(f)]
            diff_tracks[f] = len(d)
        res['rows_differing_per_field'] = diff_tracks
        res['tracks_with_any_difference'] = len([a for a in TEST if any(base[a].get(f) != new[a].get(f) for f in fields)])
        metrics = {}
        for m in ['beat_f', 'acc1', 'acc2', 'down_f', 'meter_acc', 'beat_ece', 'meter_ece']:
            items = []
            for a in sorted(TEST):
                rb = base[a]
                if is_corpus(rb):
                    continue
                sb, sn = side(rb, m), side(new[a], m)
                if sb is None or sn is None:
                    continue
                items.append((gcell(rb['cell']), GROUPS.get(a, a), sb, sn))
            metrics[m] = interval(items, f'{name}/{m}')
        if have_notes:
            smd = sorted(a for a in TEST if '/smd/' in a)
            if name.startswith('L1'):
                cb, cn = nc['chart_base_none'], nc['chart_p5_none']
            elif name.startswith('L2'):
                cb, cn = nc['chart_base_some'], nc['chart_p5_some']
            else:
                cb, cn = nc['chart_p5_none'], nc['chart_p5_some']
            items = [('smd', GROUPS.get(a, a), cb[a], cn[a]) for a in smd]
            metrics['chart_note_f'] = interval(items, f'{name}/chart_note_f')
            if not name.startswith('L3'):
                items = [('smd', GROUPS.get(a, a), nl['live_base'][a], nl['live_p5'][a]) for a in smd]
                metrics['live_note_f'] = interval(items, f'{name}/live_note_f')
        for m, v in metrics.items():
            if v is None:
                v_ok = None
            elif m.endswith('_ece'):
                v_ok = v['hi95'] < MARGIN
            else:
                v_ok = v['lo95'] > -MARGIN
            if v is not None:
                v['pass'] = v_ok
        res['metrics'] = metrics
        out['lines'][name] = res
    # Line 3 retention check
    r3 = {}
    non, som = runs['p5_none'], runs['p5_some']
    for a in sorted(TEST):
        bn = [non[a].get(k) for k in ('rate_low', 'rate_mid', 'rate_high')]
        sn = [som[a].get(k) for k in ('rate_low', 'rate_mid', 'rate_high')]
        tot_b, tot_n = sum(bn), sum(sn)
        keep = [None if b == 0 else s / b for b, s in zip(bn, sn)]
        keep_tot = None if tot_b == 0 else tot_n / tot_b
        r3[a] = (non[a].get('drums'), keep_tot, keep)
    below = {a: v for a, v in r3.items()
             if v[0] == 'yes' and ((v[1] is not None and v[1] < 0.5) or any(k is not None and k < 0.5 for k in v[2]))}
    out['line3_drum_tracks_below_50'] = {a: {'total': v[1], 'low_mid_high': v[2]} for a, v in below.items()}
    p3n, p3s = runs['p3b_none'][RUMBA], runs['p3b_some'][RUMBA]
    p3_low = p3s['rate_low'] / p3n['rate_low']
    p5_low = som[RUMBA]['rate_low'] / non[RUMBA]['rate_low']
    out['rumba_low_stream_retention'] = {'p3b': p3_low, 'p5': p5_low, 'p5_not_below_p3b': p5_low >= p3_low - 1e-12}
    others = [a for a in below if a != RUMBA]
    out['line3_other_drum_tracks_below_50'] = others
    rumba_other = below.get(RUMBA)
    # streams other than low (index 0) and the total that are under 50 % on the Rumba track
    out['line3_rumba_other_streams_below_50'] = (
        None if rumba_other is None else
        [['low', 'mid', 'high'][i] for i, k in enumerate(rumba_other[2]) if k is not None and k < 0.5 and i != 0]
        + ([] if rumba_other[1] is None or rumba_other[1] >= 0.5 else ['total']))
    json.dump(out, open(f'{P}/verify_test.json', 'w'), indent=2, sort_keys=True)
    # Markdown
    md = ['# 888-test non-inferiority and ECE checks (§7.2)\n',
          f'Seed `{SEED}`, {REPS} group-bootstrap draws within each gating cell (small cells pooled, corpus rows left out); margin {MARGIN}.\n',
          'Differences are new - base. Metrics must have lo95 > -0.01; ECE differences must have hi95 < +0.01.\n']
    allpass = True
    for name, res in out['lines'].items():
        md.append(f'\n## {name}\n')
        md.append(f"Tracks with any difference in the compared row fields: {res['tracks_with_any_difference']} of 888. Per field: " +
                  ', '.join(f'{k} {v}' for k, v in res['rows_differing_per_field'].items()) + '\n')
        md.append('| metric | base | new | point | lo95 | hi95 | cells | groups | tracks | pass |\n|---|---|---|---|---|---|---|---|---|---|')
        for m, v in res['metrics'].items():
            if v is None:
                md.append(f'| {m} | n/a | | | | | | | | |')
                continue
            allpass &= bool(v['pass'])
            md.append(f"| {m} | {v['base']:.4f} | {v['new']:.4f} | {v['point']:+.4f} | {v['lo95']:+.4f} | {v['hi95']:+.4f} | {v['cells']} | {v['groups']} | {v['tracks']} | {'PASS' if v['pass'] else 'FAIL'} |")
    md.append('\n## Line 3 event retention (drum-tagged tracks, P5 Some / P5 None)\n')
    md.append(f"Drum-tagged tracks below 50 % in total or in one stream: {len(below)}.")
    for a, v in below.items():
        md.append(f"- `{a}`: total {v[1]:.3f}, low/mid/high {v[2]}")
    md.append(f"\nRumba low-stream retention: P3b {p3_low:.4f}, P5 {p5_low:.4f}; not below P3b: {out['rumba_low_stream_retention']['p5_not_below_p3b']}.")
    md.append(f"Other drum-tagged tracks below 50 %: {others}.")
    out['all_metric_checks_pass'] = allpass
    md.append(f"\nAll metric and ECE checks pass: **{allpass}**.")
    json.dump(out, open(f'{P}/verify_test.json', 'w'), indent=2, sort_keys=True)
    open(f'{P}/verify_test.md', 'w').write('\n'.join(md) + '\n')
    print('\n'.join(md))


if __name__ == '__main__':
    main()
