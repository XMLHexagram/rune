#!/usr/bin/env python3
"""Adjudication of Line 3 (P5 Some vs P5 None, the P3b dual gate) of the 888-test run, §7.2.

The raw `eval compare` output stays as it is (`eval-compare-L3.md`). This script reads it and
`verify_test.json` and decides: PASS only when the single FAIL line is the drum-cell retention line
that names exactly the one disclosed Rumba track, the low stream of that track keeps at least the
retention it had at P3b (`48bdf814a`), and no other drum-tagged track or stream is under 50 %.
Writes adjudication-L3.json and adjudication-L3.md.
"""
import json, os, re

def need(name):
    v = os.environ.get(name)
    if not v:
        raise SystemExit(f'set {name} (see README.md)')
    return v.rstrip('/')



P = need('P5F_DIR')
P3BD = need('P3B_DIR')
P3B = P3BD + '/test/eval-compare.md'
EVAL = need('EVAL_DATA')
RUMBA = EVAL + '/ballroom/BallroomData/Rumba-Misc/Media-103911.wav'


def fail_lines(text):
    return [l for l in text.splitlines() if l.startswith('FAIL')]


def result_line(text):
    r = [l for l in text.splitlines() if l.startswith('RESULT:')]
    assert len(r) == 1, r
    return r[0]


def rows(path):
    return {r['audio']: r for r in map(json.loads, open(path))}


def retention(none_row, some_row):
    """Kept share of the None events by the Some run: low, mid, high and the three together."""
    keys = ('rate_low', 'rate_mid', 'rate_high')
    k = [some_row[x] / none_row[x] for x in keys]
    return k + [sum(some_row[x] for x in keys) / sum(none_row[x] for x in keys)]


def main():
    raw = open(f'{P}/eval-compare-L3.md').read()
    p3b = open(P3B).read()
    ver = json.load(open(f'{P}/verify_test.json'))
    fails = fail_lines(raw)
    out = {
        'raw_result': result_line(raw),
        'raw_fail_lines': fails,
        'p3b_result': result_line(p3b),
        'p3b_fail_lines': fail_lines(p3b),
    }
    checks = {}
    checks['exactly one FAIL line'] = len(fails) == 1
    only = (len(fails) == 1 and fails[0].startswith('FAIL (drum cells): 1 drum-tagged tracks kept less than 50 %')
            and fails[0].rstrip().endswith(': ' + RUMBA))
    checks['that line names the single Rumba track and no other'] = only
    # Both runs read the same data root: compare the lines without it.
    def rel(x):
        return x.replace(EVAL + '/', '')

    checks['the FAIL lines are the ones P3b had'] = [rel(x) for x in fails] == [rel(x) for x in out['p3b_fail_lines']]
    r = ver['rumba_low_stream_retention']
    p5 = retention(rows(f'{P}/none/eval/tracks.jsonl')[RUMBA], rows(f'{P}/some/eval/tracks.jsonl')[RUMBA])
    p3 = retention(rows(P3BD + '/test/none/eval/tracks.jsonl')[RUMBA], rows(P3BD + '/test/some/eval/tracks.jsonl')[RUMBA])
    eps = 1e-12
    # The whole Rumba track is held to its streams: mid and high stay at 50 % or more, the low stream and
    # the total (the total falls only because of the same low stream) do not fall below what P3b had.
    # The total of 0.456 is the one 1/888 Media-103911.wav exception the owner accepted on 2026-12-13
    # (Phase 3b sign-off); it is not waived for the whole track.
    checks['rumba_mid_ge_50'] = p5[1] >= 0.5
    checks['rumba_high_ge_50'] = p5[2] >= 0.5
    checks['rumba_low_not_below_p3b'] = p5[0] >= p3[0] - eps
    checks['rumba_total_not_below_p3b'] = p5[3] >= p3[3] - eps
    checks['Rumba low stream keeps at least its P3b retention'] = bool(r['p5_not_below_p3b'])
    checks['no other drum-tagged track under 50 % (total or per stream)'] = ver['line3_other_drum_tracks_below_50'] == []
    out['rumba_retention'] = {'p3b': dict(zip(('low', 'mid', 'high', 'total'), p3)), 'p5': dict(zip(('low', 'mid', 'high', 'total'), p5))}
    out['rumba_low_stream_retention'] = r
    out['rumba_other_streams_below_50'] = ver['line3_rumba_other_streams_below_50']
    out['checks'] = checks
    out['verdict'] = 'PASS (one disclosed exception)' if all(checks.values()) else 'FAIL'
    json.dump(out, open(f'{P}/adjudication-L3.json', 'w'), indent=2, sort_keys=True)
    md = ['# Line 3 adjudication (P5 Some vs P5 None)\n', f"Raw `eval compare`: `{out['raw_result']}`.\n"]
    for k, v in checks.items():
        md.append(f"- {k}: {'yes' if v else 'NO'}")
    q3, q5 = out['rumba_retention']['p3b'], out['rumba_retention']['p5']
    md.append('\nRumba retention (P3b / P5): ' + ', '.join(f'{k} {q3[k]:.4f} / {q5[k]:.4f}' for k in q5) + '.')
    md.append('The total below 50 % is the same single-track exception the owner accepted on 2026-12-13 (Phase 3b); mid and high stay at 50 % or more.')
    md.append(f"\nRumba low-stream retention: P3b {r['p3b']:.4f}, P5 {r['p5']:.4f}.")
    md.append(f"\nAdjudicated verdict: **{out['verdict']}**.")
    open(f'{P}/adjudication-L3.md', 'w').write('\n'.join(md) + '\n')
    print('\n'.join(md))


if __name__ == '__main__':
    main()
