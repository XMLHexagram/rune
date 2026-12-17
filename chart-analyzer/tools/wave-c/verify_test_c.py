#!/usr/bin/env python3
"""Wave C, C3: the pre-registered checks on the one 888-test run (reproducible; fixed seed).

Extends `chart-analyzer/tools/wave-b/verify_test_b.py`. Reads the raw run files and writes
`verify_test.json` and `verify_test.md` into `$WC_C3_DIR` (the layout `adjudicate_l3.py` reads
when `P5F_DIR` is `$WC_C3_DIR`).

Lines (new - base):
  L1  Wave B None -> Wave C None      L2  Wave B Some -> Wave C Some      L3  Wave C None -> Wave C Some
  L1A Wave A None -> Wave C None      L2A Wave A Some -> Wave C Some      (the cumulative lines)

Wave C changes tempo, beat, meter and the notes on purpose (pre-registered), so there is no zero-change
check: the rows that differ are reported, and the rule is non-inferiority only. On the lines with a
tempo truth the R1 rule (`P5-PARAMS.md`, R1 of the Wave C design) is also held: the lower bound of acc1
and of acc2 above -0.01, and no more tracks going from right to wrong than from wrong to right.

Per line it computes
  * the 2000-draw group bootstrap (seed SEED) 95 % interval of the paired difference of beat_f,
    acc1 (tempo_acc1), acc2 (tempo_acc2), down_f, meter_acc, `onset_f_harmonic` (the 25 SMD test
    tracks, the one metric Wave B moves on purpose) and chart note F (note_eval chart f50, SMD);
    on L1 and L2 also live note F (mean of the 6 settings);
  * the frozen-prediction paired ECE difference (hi95) of the beat and the meter confidence;
  * on L1 and L2 the zero-change checks: the row fields that tempo, beat, meter and bpm are read
    from, and the `tempo`, `beats`, `meter` and `sections` of each dumped chart, must be equal on
    all 888 tracks; the live note rows of the 6 settings must be equal on all 25 SMD tracks (the `fold` label of a row left out).
Rules: a metric passes when lo95 > -0.01; an ECE difference passes when hi95 < +0.01. These are
non-inferiority checks only: nothing is selected or tuned from them.

L3 also gets the drum-tagged event-retention data that `adjudicate_l3.py` reads.

Cell balance and bootstrap follow `select.rs` and `verify_test.py` (gating cells with the two
pooled small cells, corpus rows left out, groups of split.json resampled within each cell).

Environment (no place is written here besides the two output files):
  WC_C3_DIR    the Wave C run files: none/ some/ (with eval/tracks.jsonl and eval/charts), note/
               (chart_none.json, chart_some.json, live.json); the output goes here too
  WC_B3_DIR    the Wave B 888-test run files, same layout
  WC_A4_DIR    the Wave A A4 888-test run files, same layout (note/chart_p5_{none,some}.json,
               note/live_p5.json)
  WC_P3B_DIR   the P3b (48bdf814a) test outputs (test/)
  WC_EVAL_DATA the evaluation data root (split.json)
"""
import json, os, random, sys


def need(name):
    v = os.environ.get(name)
    if not v:
        raise SystemExit(f'set {name} (see the head of this file)')
    return v.rstrip('/')


B = need('WC_C3_DIR')
WBD = need('WC_B3_DIR')
A = need('WC_A4_DIR')
E = need('WC_EVAL_DATA')
P3B = need('WC_P3B_DIR')
SEED = 5_150_000
REPS = 2000
MARGIN = 0.01
RUMBA = E + '/ballroom/BallroomData/Rumba-Misc/Media-103911.wav'
POOLED = {'ballroom/Rumba-American': 'ballroom/Rumba-Misc', 'corpus/rubato': 'corpus/built'}
RUNS = {
    'wa_none': f'{A}/none/eval/tracks.jsonl',
    'wa_some': f'{A}/some/eval/tracks.jsonl',
    'wb_none': f'{WBD}/none/eval/tracks.jsonl',
    'wb_some': f'{WBD}/some/eval/tracks.jsonl',
    'wc_none': f'{B}/none/eval/tracks.jsonl',
    'wc_some': f'{B}/some/eval/tracks.jsonl',
    'p3b_none': f'{P3B}/test/none/eval/tracks.jsonl',
    'p3b_some': f'{P3B}/test/some/eval/tracks.jsonl',
}
CHARTS = {'wa_none': f'{A}/none/eval/charts', 'wa_some': f'{A}/some/eval/charts',
          'wb_none': f'{WBD}/none/eval/charts', 'wb_some': f'{WBD}/some/eval/charts',
          'wc_none': f'{B}/none/eval/charts', 'wc_some': f'{B}/some/eval/charts'}
split = json.load(open(f'{E}/split.json'))
GROUPS = split['groups']
TEST = {k for k, v in split['assignments'].items() if v == 'test'}
SMD = sorted(a for a in TEST if '/smd/' in a)
# Row fields that tempo, beat, meter and bpm come from: reported, Wave C moves some on purpose.
SAME_FIELDS = ['beat_f', 'tempo_acc1', 'tempo_acc2', 'down_f', 'meter', 'meter_conf', 'bpm', 'n_beats',
               'tempo_conf', 'beats_conf_ge_half', 'ece_bins', 'meter_ece_bins', 'tempo_class']
# Row fields of the notes: reported only.
INFO_FIELDS = ['chart_fnv', 'bundle_fnv', 'rate_low', 'rate_mid', 'rate_high', 'rate_harmonic',
               'onset_f_harmonic', 'lead_switches_per_min']
CHART_KEYS = ['tempo', 'beats', 'meter', 'sections']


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


def side(row, metric):
    """One track's side of a metric: a float (a mean metric) or a bins list (an ECE metric)."""
    if metric == 'beat_f':
        return row.get('beat_f')
    if metric == 'acc1':
        return row.get('tempo_acc1')
    if metric == 'acc2':
        return row.get('tempo_acc2')
    if metric == 'down_f':
        return row.get('down_f')
    if metric == 'onset_f_harmonic':
        return row.get('onset_f_harmonic')
    if metric == 'meter_acc':
        w = expected_meter(row['cell'])
        if w is None or row.get('meter') is None:
            return None
        return float(row['meter'] == w)
    if metric == 'beat_ece':
        return row.get('ece_bins')
    if metric == 'meter_ece':
        # Rows of a run without --aux carry no meter_ece_bins: the same bins are made from the frozen
        # prediction (`meter_conf`, `meter`) as eval's --aux does, in the same 10 equal bins.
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
    """items: [(cell, group, side_base, side_new)] -> (base, new, diffs sorted, cells, groups)."""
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


def note_raw(path):
    # The `fold` label is only the id of the fold of the folds file (the P5 file has one fold, the file
    # of B3 has five); it is no result, so it is left out of the equality.
    return {k: {x: y for x, y in v.items() if x != 'fold'} for k, v in json.load(open(path))['rows'].items()}


def chart_changes(dnew, dold):
    """Count of the dumped charts whose tempo, beats, meter or sections differ (by key)."""
    fa, fb = sorted(os.listdir(dnew)), sorted(os.listdir(dold))
    assert fa == fb and len(fa) == 888, (dnew, dold, len(fa), len(fb))
    bad = {k: 0 for k in CHART_KEYS}
    for fn in fa:
        a, b = json.load(open(f'{dnew}/{fn}')), json.load(open(f'{dold}/{fn}'))
        for k in CHART_KEYS:
            if a[k] != b[k]:
                bad[k] += 1
    return bad


def main():
    runs = {k: rows_of(v) for k, v in RUNS.items()}
    note_files = {'chart_wa_none': f'{A}/note/chart_p5_none.json', 'chart_wa_some': f'{A}/note/chart_p5_some.json',
                  'chart_wb_none': f'{WBD}/note/chart_none.json', 'chart_wb_some': f'{WBD}/note/chart_some.json',
                  'chart_wc_none': f'{B}/note/chart_none.json', 'chart_wc_some': f'{B}/note/chart_some.json',
                  'live_wa': f'{A}/note/live_p5.json', 'live_wb': f'{WBD}/note/live.json', 'live_wc': f'{B}/note/live.json'}
    nc = {k: note_rows(f, 'chart') for k, f in note_files.items() if k.startswith('chart')}
    nl = {k: note_rows(f, 'live') for k, f in note_files.items() if k.startswith('live')}
    out = {'seed': SEED, 'reps': REPS, 'margin': MARGIN, 'lines': {}}
    # name: (base run, new run, base chart note key, new chart note key, base live key or None, new live key, cumulative)
    lines = {
        'L1 Wave C None vs Wave B None': ('wb_none', 'wc_none', 'chart_wb_none', 'chart_wc_none', 'live_wb', 'live_wc', True),
        'L2 Wave C Some vs Wave B Some': ('wb_some', 'wc_some', 'chart_wb_some', 'chart_wc_some', 'live_wb', 'live_wc', True),
        'L3 Wave C Some vs Wave C None': ('wc_none', 'wc_some', 'chart_wc_none', 'chart_wc_some', None, None, True),
        'L1A Wave C None vs Wave A None': ('wa_none', 'wc_none', 'chart_wa_none', 'chart_wc_none', 'live_wa', 'live_wc', True),
        'L2A Wave C Some vs Wave A Some': ('wa_some', 'wc_some', 'chart_wa_some', 'chart_wc_some', 'live_wa', 'live_wc', True),
    }
    all_ok = True
    for name, (b, n, cb_key, cn_key, lb_key, ln_key, _cum) in lines.items():
        base, new = runs[b], runs[n]
        res = {}
        res['same_fields_rows_differing'] = {f: len([a for a in TEST if base[a].get(f) != new[a].get(f)]) for f in SAME_FIELDS}
        res['info_fields_rows_differing'] = {f: len([a for a in TEST if base[a].get(f) != new[a].get(f)]) for f in INFO_FIELDS}
        res['charts_differing_by_key'] = chart_changes(CHARTS[n], CHARTS[b])
        # R1: tracks that go from right to wrong against those that go from wrong to right (acc1, acc2).
        flips = {}
        for f in ('tempo_acc1', 'tempo_acc2'):
            both = [a for a in TEST if base[a].get(f) is not None and new[a].get(f) is not None and not is_corpus(base[a])]
            flips[f] = {'right_to_wrong': len([a for a in both if base[a][f] >= 0.5 > new[a][f]]),
                        'wrong_to_right': len([a for a in both if new[a][f] >= 0.5 > base[a][f]]), 'tracks': len(both)}
        res['tempo_flips'] = flips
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
        items = [('smd', GROUPS.get(a, a), side(base[a], 'onset_f_harmonic'), side(new[a], 'onset_f_harmonic')) for a in SMD]
        assert len(items) == 25 and all(x[2] is not None and x[3] is not None for x in items), 'onset_f_harmonic: 25 SMD rows'
        metrics['onset_f_harmonic'] = interval(items, f'{name}/onset_f_harmonic')
        items = [('smd', GROUPS.get(a, a), nc[cb_key][a], nc[cn_key][a]) for a in SMD]
        metrics['chart_note_f'] = interval(items, f'{name}/chart_note_f')
        if lb_key:
            items = [('smd', GROUPS.get(a, a), nl[lb_key][a], nl[ln_key][a]) for a in SMD]
            metrics['live_note_f'] = interval(items, f'{name}/live_note_f')
            ra, rb_ = note_raw(note_files[lb_key]), note_raw(note_files[ln_key])
            res['live_note_rows'] = len(ra)
            res['live_note_rows_differing'] = len([k for k in set(ra) | set(rb_) if ra.get(k) != rb_.get(k)])
            all_ok &= len(ra) == len(rb_) == 150
        for m, v in metrics.items():
            if v is not None:
                v['pass'] = (v['hi95'] < MARGIN) if m.endswith('_ece') else (v['lo95'] > -MARGIN)
                all_ok &= bool(v['pass'])
            else:
                all_ok = False
        if name.split()[0] in ('L1', 'L2', 'L1A', 'L2A'):
            for f, v in flips.items():
                v['pass'] = v['right_to_wrong'] <= v['wrong_to_right']
                if name.split()[0] in ('L1', 'L2'):
                    all_ok &= v['pass']
        else:
            for v in flips.values():
                v['pass'] = True
        res['metrics'] = metrics
        out['lines'][name] = res
    # Line 3 retention check, the data adjudicate_l3.py reads.
    r3 = {}
    non, som = runs['wc_none'], runs['wc_some']
    for a in sorted(TEST):
        bn = [non[a].get(k) for k in ('rate_low', 'rate_mid', 'rate_high')]
        sn = [som[a].get(k) for k in ('rate_low', 'rate_mid', 'rate_high')]
        tot_b, tot_n = sum(bn), sum(sn)
        keep = [None if x == 0 else s / x for x, s in zip(bn, sn)]
        keep_tot = None if tot_b == 0 else tot_n / tot_b
        r3[a] = (non[a].get('drums'), keep_tot, keep)
    below = {a: v for a, v in r3.items()
             if v[0] == 'yes' and ((v[1] is not None and v[1] < 0.5) or any(k is not None and k < 0.5 for k in v[2]))}
    out['line3_drum_tracks_below_50'] = {a: {'total': v[1], 'low_mid_high': v[2]} for a, v in below.items()}
    p3_low = runs['p3b_some'][RUMBA]['rate_low'] / runs['p3b_none'][RUMBA]['rate_low']
    p5_low = som[RUMBA]['rate_low'] / non[RUMBA]['rate_low']
    out['rumba_low_stream_retention'] = {'p3b': p3_low, 'p5': p5_low, 'p5_not_below_p3b': p5_low >= p3_low - 1e-12}
    others = [a for a in below if a != RUMBA]
    out['line3_other_drum_tracks_below_50'] = others
    ro = below.get(RUMBA)
    out['line3_rumba_other_streams_below_50'] = (
        None if ro is None else
        [['low', 'mid', 'high'][i] for i, k in enumerate(ro[2]) if k is not None and k < 0.5 and i != 0]
        + ([] if ro[1] is None or ro[1] >= 0.5 else ['total']))
    out['all_checks_pass'] = bool(all_ok)
    json.dump(out, open(f'{B}/verify_test.json', 'w'), indent=2, sort_keys=True)
    md = ['# Wave C 888-test non-inferiority and ECE checks (design section 5.5)\n',
          f'Seed `{SEED}`, {REPS} group-bootstrap draws within each gating cell (small cells pooled, corpus rows left out); margin {MARGIN}.\n',
          'Differences are new - base. A metric needs lo95 > -0.01; an ECE difference needs hi95 < +0.01. `onset_f_harmonic` is scored on the 25 SMD test tracks.\n']
    for name, res in out['lines'].items():
        md.append(f'\n## {name}\n')
        md.append('Rows differing in the fields that tempo, beat, meter and bpm come from (of 888): ' +
                  ', '.join(f'{k} {v}' for k, v in res['same_fields_rows_differing'].items()) + '.\n')
        md.append('Rows differing in the note fields (of 888, reported only): ' +
                  ', '.join(f'{k} {v}' for k, v in res['info_fields_rows_differing'].items()) + '.\n')
        md.append('Dumped charts that differ (of 888, reported): ' + ', '.join(f'{k} {v}' for k, v in res['charts_differing_by_key'].items()) +
                  (f". Live note rows that differ (of {res['live_note_rows']}, reported): {res['live_note_rows_differing']}.\n" if 'live_note_rows' in res else '.\n'))
        md.append('Tempo flips (R1: right to wrong must not exceed wrong to right): ' + '; '.join(
            f"{f} {v['right_to_wrong']} right-to-wrong, {v['wrong_to_right']} wrong-to-right of {v['tracks']} ({'PASS' if v['pass'] else 'FAIL'})" for f, v in res['tempo_flips'].items()) + '.\n')
        md.append('| metric | base | new | point | lo95 | hi95 | cells | groups | tracks | pass |\n|---|---|---|---|---|---|---|---|---|---|')
        for m, v in res['metrics'].items():
            if v is None:
                md.append(f'| {m} | n/a | | | | | | | | |')
                continue
            md.append(f"| {m} | {v['base']:.4f} | {v['new']:.4f} | {v['point']:+.4f} | {v['lo95']:+.4f} | {v['hi95']:+.4f} | {v['cells']} | {v['groups']} | {v['tracks']} | {'PASS' if v['pass'] else 'FAIL'} |")
    md.append('\n## Line 3 event retention (drum-tagged tracks, Wave C Some / Wave C None)\n')
    md.append(f'Drum-tagged tracks below 50 % in total or in one stream: {len(below)}.')
    for a, v in below.items():
        md.append(f'- `{os.path.basename(a)}`: total {v[1]:.3f}, low/mid/high {v[2]}')
    md.append(f"\nRumba low-stream retention: P3b {p3_low:.4f}, Wave C {p5_low:.4f}; not below P3b: {out['rumba_low_stream_retention']['p5_not_below_p3b']}.")
    md.append(f'Other drum-tagged tracks below 50 %: {len(others)}.')
    md.append(f"\nAll metric, ECE and tempo-flip checks pass (L1A and L2A flips are reported): **{out['all_checks_pass']}**.")
    open(f'{B}/verify_test.md', 'w').write('\n'.join(md) + '\n')
    print('\n'.join(md))
    return bool(out['all_checks_pass'])


if __name__ == '__main__':
    sys.exit(0 if main() else 1)
