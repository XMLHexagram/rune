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
P3B = need('P3B_DIR') + '/test/eval-compare.md'
RUMBA = need('EVAL_DATA') + '/ballroom/BallroomData/Rumba-Misc/Media-103911.wav'


def fail_lines(text):
    return [l for l in text.splitlines() if l.startswith('FAIL')]


def result_line(text):
    r = [l for l in text.splitlines() if l.startswith('RESULT:')]
    assert len(r) == 1, r
    return r[0]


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
    checks['the FAIL lines are the ones P3b had'] = [re.sub(r'/Volumes\S*/', '', x) for x in fails] == \
        [re.sub(r'/Volumes\S*/', '', x) for x in out['p3b_fail_lines']]
    r = ver['rumba_low_stream_retention']
    checks['Rumba low stream keeps at least its P3b retention'] = bool(r['p5_not_below_p3b'])
    checks['no other drum-tagged track under 50 % (total or per stream)'] = ver['line3_other_drum_tracks_below_50'] == []
    out['rumba_low_stream_retention'] = r
    out['rumba_other_streams_below_50'] = ver['line3_rumba_other_streams_below_50']
    out['checks'] = checks
    out['verdict'] = 'PASS (one disclosed exception)' if all(checks.values()) else 'FAIL'
    json.dump(out, open(f'{P}/adjudication-L3.json', 'w'), indent=2, sort_keys=True)
    md = ['# Line 3 adjudication (P5 Some vs P5 None)\n', f"Raw `eval compare`: `{out['raw_result']}`.\n"]
    for k, v in checks.items():
        md.append(f"- {k}: {'yes' if v else 'NO'}")
    md.append(f"\nRumba low-stream retention: P3b {r['p3b']:.4f}, P5 {r['p5']:.4f}.")
    md.append(f"\nAdjudicated verdict: **{out['verdict']}**.")
    open(f'{P}/adjudication-L3.md', 'w').write('\n'.join(md) + '\n')
    print('\n'.join(md))


if __name__ == '__main__':
    main()
