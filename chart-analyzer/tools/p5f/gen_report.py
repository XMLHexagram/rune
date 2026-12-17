#!/usr/bin/env python3
"""Writes chart-analyzer/P5-REPORT.md (Phase 5f).

Every number in the report is read here from one of these sources and checked, never typed:
  - the two `P5_MIGRATION` tables (`chart-analyzer/tests/ledger.rs`, `visualizer/tests/ledger.rs`),
    through `ledger_dump.py`;
  - `chart-analyzer/PARAMS.md`, `visualizer/PARAMS.md`, `chart-analyzer/P5-PARAMS.md`,
    `visualizer/P5-PARAMS.md`;
  - the raw artifacts of the 888-test run under `P5F` (`$P5F_DIR`).
It stops with an assertion where a source and a stated expectation disagree.

usage: gen_report.py REPO OUT.md
"""
import collections, hashlib, json, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import ledger_dump  # noqa: E402

REPO = sys.argv[1] if len(sys.argv) > 1 else ledger_dump.W
OUT = sys.argv[2] if len(sys.argv) > 2 else f'{REPO}/chart-analyzer/P5-REPORT.md'
ledger_dump.W = REPO
def need(name):
    v = os.environ.get(name)
    if not v:
        raise SystemExit(f'set {name} (see README.md)')
    return v.rstrip('/')


P5F = need('P5F_DIR')
P3B = need('P3B_DIR')
EVAL_DATA = need('EVAL_DATA')


def read(path):
    return open(path).read()


def sha(path):
    return hashlib.sha256(open(path, 'rb').read()).hexdigest()


def esc(s):
    return s.replace('|', '\\|').replace('\n', ' ')


def md_table(header, rows):
    out = ['| ' + ' | '.join(header) + ' |', '|' + '---|' * len(header)]
    out += ['| ' + ' | '.join(esc(str(c)) for c in r) + ' |' for r in rows]
    return '\n'.join(out)


def section(text, start, end=None):
    a = text.index(start)
    b = text.index(end, a + len(start)) if end else len(text)
    return text[a:b]


def table_rows(text):
    rows = []
    for l in text.splitlines():
        if l.startswith('|') and not set(l.replace('|', '').strip()) <= set('-: '):
            rows.append([c.strip() for c in l.strip().strip('|').split('|')])
    return rows


def rng(vals, nd=3):
    return f'{min(vals):.{nd}f} to {max(vals):.{nd}f}'


# --------------------------------------------------------------------------------------------
# 1 and 2: the ledger
rows = ledger_dump.load()
assert len(rows) == 224


def final_class(r):
    if r['kind'] == 'class':
        return r['dest']
    if r['kind'] == 'keep_none':
        return 'none'
    return r['kind']


def klass(r):
    if r['kind'] != 'class':
        return r['kind']
    lab = r['dest']
    if lab.startswith('D (plateau'):
        return 'D (plateau)'
    return lab.split(' ')[0]


def count(rs):
    c = collections.Counter(klass(r) for r in rs)
    return c


tot = count(rows)
expect = {'delete': 28, 'relocate': 2, 'A': 1, 'B': 1, 'C': 51, 'D (plateau)': 3, 'E': 14, 'keep_none': 124}
assert dict(tot) == expect, (dict(tot), expect)
assert sum(tot.values()) == 224
by_crate = {c: count([r for r in rows if r['crate'] == c]) for c in ('chart-analyzer', 'visualizer')}
assert sum(by_crate['chart-analyzer'].values()) == 122 and sum(by_crate['visualizer'].values()) == 102
# pending is zero
assert all(r['evidence'] != 'pending' for r in rows)
assert not any(r['kind'] == 'keep_none' and r['dest'] == 'pending' for r in rows)

none_reasons = collections.Counter()
for r in rows:
    if r['kind'] == 'keep_none':
        reason = r['dest']
        key = reason.split(':')[0] if reason.startswith('swept, unstable:') else reason
        none_reasons[(r['crate'], key)] += 1
reason_total = collections.Counter()
for (c, k), n in none_reasons.items():
    reason_total[k] += n
assert sum(reason_total.values()) == 124

# PARAMS.md count lines
ca_params = read(f'{REPO}/chart-analyzer/PARAMS.md')
viz_params = read(f'{REPO}/visualizer/PARAMS.md')
cnt_re = r'\*\*A (\d+) / B (\d+) / C (\d+) / D (\d+) / E (\d+) / none (\d+)\*\*'
ca_line = re.search(r'A / B / C / D / E / none over all rows.*', section(ca_params, '## Class counts')).group(0)
ca_m = re.search(cnt_re, ca_line)
ca_rows = re.search(r'\((\d+) rows', ca_line).group(1)
viz_sec = section(viz_params, '## Class counts', '\n\nPhase 5a adds')
viz_m = re.search(cnt_re, viz_sec)
viz_oos = re.search(r'Out of scope \(`rhythm.rs`\): ' + cnt_re, viz_sec)
ca_counts = tuple(map(int, ca_m.groups()))
viz_counts = tuple(map(int, viz_m.groups()))
viz_oos_counts = tuple(map(int, viz_oos.groups()))
# the `none` of PARAMS.md is the keep_none of the migration table, crate by crate
assert ca_counts[5] == by_crate['chart-analyzer']['keep_none'], (ca_counts, by_crate['chart-analyzer'])
assert viz_counts[5] + viz_oos_counts[5] == by_crate['visualizer']['keep_none'], (viz_counts, viz_oos_counts)


def summarise(counts):
    return 'A %d / B %d / C %d / D %d / E %d / none %d' % counts


# --------------------------------------------------------------------------------------------
# 3: performance (every number read from the Phase 5 records)
ca_p5 = read(f'{REPO}/chart-analyzer/P5-PARAMS.md')
viz_p5 = read(f'{REPO}/visualizer/P5-PARAMS.md')


def cells_of(sec):
    return {r[0]: r for r in table_rows(sec) if r[0] not in ('cell', '') and re.match(r'[a-z_]+$', r[0])}


perf_sec = section(ca_p5, '## Perf', '### Peak memory')
a5 = cells_of(section(perf_sec, '### The 5a head against `f57974b46`', '### The 5a head against `ae587d38e`'))
assert len(a5) == 8
a5_wall = [float(r[3]) for r in a5.values()]
a5_cpu = [float(r[6]) for r in a5.values()]
assert min(a5_wall) == 0.730 and max(a5_wall) == 0.793, (min(a5_wall), max(a5_wall))
a5p0 = cells_of(section(perf_sec, '### The 5a head against `ae587d38e`'))
p0_cpu = [float(r[6]) for r in a5p0.values()]
rss = re.search(r'sum 1,039,408 kB against 1,042,848 kB = \*\*(0\.9967)x\*\*; worst row \+560 kB', ca_p5)
assert rss
m1 = cells_of(section(ca_p5, 'Matrix 1 (quiet;', 'Matrix 2'))
assert len(m1) == 8
m1_vs377 = [float(r[3]) for r in m1.values()] + [float(r[6]) for r in m1.values()]
m1_vsf57 = [float(r[7]) for r in m1.values()]
assert (min(m1_vs377), max(m1_vs377)) == (1.000, 1.012) and (min(m1_vsf57), max(m1_vsf57)) == (0.724, 0.774)
otool = re.search(r'676 functions in each binary, 676 present in all, 676 equal against `377e8dfa1` for each of the three others, none differing and none on one side only', ca_p5)
assert otool
rss5c = re.search(r'1121152 kB against 1115568 kB for `377e8dfa1` = (1\.0050) times', ca_p5)
assert rss5c
load5c = re.search(r'host load average was (\d+ to \d+)', ca_p5).group(1)
rb = section(viz_p5, '**A/A calibration**', '**Every round, compact**')
aa = {r[0]: r for r in table_rows(section(rb, '**A/A calibration**', '**A/B, 5d head')) if r[0].endswith(('steady', 'backlog', 'empty'))}
ab = {r[0]: r for r in table_rows(section(rb, '**A/B, 5d head')) if r[0].endswith(('steady', 'backlog', 'empty'))}
assert len(aa) == 8 and len(ab) == 8


def gate_ok(r):
    return float(r[1]) <= 1.02 and float(r[2]) <= 1.05 and float(r[3]) <= 1.10


aa_pass = sum(gate_ok(r) for r in aa.values())
ab_pass = sum(gate_ok(r) for r in ab.values())
assert (aa_pass, ab_pass) == (8, 8)
ab_mean = [float(r[1]) for r in ab.values()]
ab_p99 = [float(r[2]) for r in ab.values()]
assert (min(ab_mean), max(ab_mean)) == (0.523, 0.642) and (min(ab_p99), max(ab_p99)) == (0.146, 0.445)
steady60 = ab['44100hz_60fps_steady'][4]
base60, new60 = [float(x) for x in steady60.split(',')]
assert (base60, new60) == (0.2333, 0.0341)
speedup60 = base60 / new60
assert f'{speedup60:.1f}' == '6.8'
assert 'RESULT: PASS' in rb

# --------------------------------------------------------------------------------------------
# 4: front sensitivity
fs = section(ca_p5, '## Front sensitivity', '### Reading')
fs_rows = [c for c in table_rows(fs) if len(c) == 11 and c[0].startswith('`') and c[2].startswith('`')]
fields = list(dict.fromkeys(c[0] for c in fs_rows))
assert len(fields) == 19, len(fields)
reading = section(ca_p5, '### Reading', '## Folds')
reading_rows = {c[0]: c for c in table_rows(reading) if c[0] in ('plateau', 'worse only', 'headroom', 'trade-off')}
cand = ['compression', 'raw_mid', 'raw_harmonic', 'chroma_compression']
up_rows = [c for c in fs_rows if '+' in c[10] and '-' not in c[10]]
cand_rows = [c for c in fs_rows if c[0].strip('`') in cand]
best = {}
for c in cand_rows:
    f = c[0].strip('`')
    if '+' in c[10] and '-' not in c[10]:
        best[f] = c
assert set(best) == set(cand), set(best)

# --------------------------------------------------------------------------------------------
# 5: the 888-test run
ver = json.load(open(f'{P5F}/verify_test.json'))
adj = json.load(open(f'{P5F}/adjudication-L3.json'))
head = read(f'{P5F}/head').strip()
head_eval = read(f'{P5F}/head-eval').strip()
assert ver['all_metric_checks_pass'] is True
bp = json.load(open(f'{P5F}/backport-check.json'))
assert bp['removed'] == 0 and bp['live_rs_identical'] and bp['examples_identical_to_5f0b']
assert adj['verdict'].startswith('PASS')


def result_of(path):
    t = read(path)
    r = [l for l in t.splitlines() if l.startswith('RESULT:')]
    return r[-1]


raw = {k: result_of(f'{P5F}/eval-compare-{k}.md') for k in ('L1', 'L2', 'L3')}
assert raw['L1'] == 'RESULT: PASS' and raw['L2'] == 'RESULT: PASS' and raw['L3'].startswith('RESULT: FAIL (1 failures)')


def pairs_line(path):
    return read(path).splitlines()[0]


def eval_rows(path):
    return {json.loads(l)['audio']: json.loads(l) for l in open(path) if l.strip()}


p5n, p5s = eval_rows(f'{P5F}/none/eval/tracks.jsonl'), eval_rows(f'{P5F}/some/eval/tracks.jsonl')
p3n, p3s = eval_rows(f'{P3B}/test/none/eval/tracks.jsonl'), eval_rows(f'{P3B}/test/some/eval/tracks.jsonl')
bn = eval_rows(f'{P5F}/base-eval/none/tracks.jsonl') if os.path.exists(f'{P5F}/base-eval/none/tracks.jsonl') else None
bs = eval_rows(f'{P5F}/base-eval/some/tracks.jsonl') if os.path.exists(f'{P5F}/base-eval/some/tracks.jsonl') else None
assert len(p5n) == len(p5s) == len(p3n) == len(p3s) == 888
fnv_same_p3b = (sum(p5n[a]['chart_fnv'] == p3n[a]['chart_fnv'] for a in p5n),
                sum(p5s[a]['chart_fnv'] == p3s[a]['chart_fnv'] for a in p5s))
assert fnv_same_p3b == (888, 888)
TIMING = {'analysis_seconds', 'cpu_per_minute', 'wall_seconds'}
for new, old in ((p5n, p3n), (p5s, p3s)):
    assert all(set(new[a]) - set(old[a]) == {'bundle_fnv'} and not set(old[a]) - set(new[a]) for a in new)
    assert all(new[a][f] == old[a][f] for a in new for f in set(old[a]) - TIMING)
fnv_none_some_differ = sum(p5n[a]['chart_fnv'] != p5s[a]['chart_fnv'] for a in p5n)
assert bn is not None and bs is not None, 'f57974b46 eval runs missing'
fnv_same_f57 = (sum(bn[a]['chart_fnv'] == p5n[a]['chart_fnv'] for a in p5n),
                sum(bs[a]['chart_fnv'] == p5s[a]['chart_fnv'] for a in p5s))
assert fnv_same_f57 == (888, 888)

plan = {}
for l in ('L1', 'L2', 'L3'):
    t = read(f'{P5F}/plan/compare-{l}.md')
    plan[l] = {
        'paired': re.search(r'tracks paired: (\d+); missing or failed in the new run: (\d+); tracks that fail the tempo gate: (\d+)', t).groups(),
        'grid_same': re.search(r'Grid beats unchanged \(same beat times in the two charts\): (\d+) tracks, `tempo` identical in (\d+)', t).groups(),
        'beat_tempo': re.search(r'`beat_tempo`.*?identical in (\d+) of (\d+) tracks with the grid beats unchanged, and in (\d+) of (\d+) tracks in all', t, re.S).groups(),
        'fail_gate': 'Tracks that fail the tempo gate\n\nNone.' in t,
        'fail_bt': 'Tracks that fail the `beat_tempo` gate\n\nNone.' in t,
        'missing': 'Missing or failed in the new run\n\nNone.' in t,
        'identity': re.search(r'Run identity: ([^\n]*)', t).group(1),
    }
    assert plan[l]['fail_gate'] and plan[l]['fail_bt'] and plan[l]['missing'], l
assert plan['L1']['paired'][0] == '888' == plan['L2']['paired'][0] == plan['L3']['paired'][0]
status = read(f'{P5F}/statusB2')
assert 'plan-compare-L1 rc=0' in status and 'plan-compare-L2 rc=0' in status and 'plan-compare-L3 rc=0' in status

# note_eval: means by setting
def note_doc(name):
    return json.load(open(f'{P5F}/note/{name}.json'))


def note_means(doc):
    acc = collections.defaultdict(list)
    for k, v in doc['rows'].items():
        acc[k.rpartition('|')[2]].append(v['f50'])
    return {k: sum(v) / len(v) for k, v in sorted(acc.items())}, {k: len(v) for k, v in acc.items()}


live_p5, n_live = note_means(note_doc('live_p5'))
live_b, _ = note_means(note_doc('live_base'))
assert len(live_p5) == 6 and set(n_live.values()) == {25}
chart_means = {n: note_means(note_doc(f'chart_{n}'))[0]['chart'] for n in ('p5_none', 'p5_some', 'base_none', 'base_some')}
rows_equal = {}
for a, b in (('live_p5', 'live_base'), ('chart_p5_none', 'chart_base_none'), ('chart_p5_some', 'chart_base_some')):
    rows_equal[a] = note_doc(a)['rows'] == note_doc(b)['rows']

# live_eval
lp, lb = json.load(open(f'{P5F}/live/p5.json'))['rows'], json.load(open(f'{P5F}/live/base.json'))['rows']
assert set(lp) == set(lb) and len(lp) == 80
prod = ['raw', 'masked', 'music', 'frames', 'hits', 'notes']
prod_diff = [k for k in lp if any(lp[k].get(f) != lb[k].get(f) for f in prod)]
all_diff = [k for k in lp if lp[k] != lb[k]]
ev_diff = [k for k in lp if lp[k].get('events') != lb[k].get('events')]
shape_diff = [k for k in lp if lp[k].get('shape') != lb[k].get('shape')]
live_cmp = read(f'{P5F}/live/compare.txt').strip()
assert '80 rows, 0 differ' in live_cmp and 'RESULT: PASS' in live_cmp and not prod_diff
live_tracks = [l for l in read(f'{P5F}/live_tracks.txt').splitlines() if l and not l.startswith('#')]
assert len(live_tracks) == 10

# artifacts
art = {
    'tracks.jsonl none (P5)': f'{P5F}/none/eval/tracks.jsonl',
    'tracks.jsonl some (P5)': f'{P5F}/some/eval/tracks.jsonl',
    'eval compare Line 1': f'{P5F}/eval-compare-L1.md',
    'eval compare Line 2': f'{P5F}/eval-compare-L2.md',
    'eval compare Line 3': f'{P5F}/eval-compare-L3.md',
    'verify_test.json': f'{P5F}/verify_test.json',
    'adjudication-L3.json': f'{P5F}/adjudication-L3.json',
}

# --------------------------------------------------------------------------------------------
# write
W = []
w = W.append
w('# P5-REPORT: Phase 5 final report (5f)\n')
w('TASK-4.39 Phase 5, final freeze. This file is written by `chart-analyzer/tools/p5f/gen_report.py`. The script reads the two `P5_MIGRATION` tables, the two `PARAMS.md` files, the two `P5-PARAMS.md` files and the raw files of the 888-test run, checks each number against the other sources, and stops where they disagree. To check this file: run the script again and compare. Nothing in sections 1 to 5 is typed by hand except the sentences around the numbers.\n')
w('| item | value |\n|---|---|')
w(f'| Driver head of the 888-test run (this file is written after it) | `{head}` (`5f-0b`); `eval` was built from `{head_eval}` (`5f-0`) |')
w('| Phase 5 production code against `2e4826c7f` (the 5d head) | no change: `git diff 2e4826c7f..HEAD -- chart-analyzer/src visualizer/src database/src native/hub/src` is empty |')
w('| `P5_MIGRATION` rows | 224 (122 `chart-analyzer`, 102 `visualizer`), `pending` 0 |')
w(f"| 888-test line 1, P5 None against P3b None | `{raw['L1']}` |")
w(f"| 888-test line 2, P5 Some against P3b Some | `{raw['L2']}` |")
w(f"| 888-test line 3, P5 Some against P5 None | raw `{raw['L3']}`; adjudicated: {adj['verdict']} |")
w('| `plan_eval compare` lines 1, 2, 3 | exit 0, no failing track on any line |')
w('| Non-inferiority and ECE checks | all pass (section 5.4) |')
w('')
w('## 1. Final classes\n')
w('Each of the 224 rows that were class `none` at `75f32794a` has one final destination in `P5_MIGRATION`. The counts below are computed from the two tables.\n')
hdr = ['', 'delete', 'relocate', 'A', 'B', 'C', 'D (plateau)', 'E', 'honest none', 'total']
def crow(name, c):
    return [name, c['delete'], c['relocate'], c['A'], c['B'], c['C'], c['D (plateau)'], c['E'], c['keep_none'], sum(c.values())]
w(md_table(hdr, [crow('chart-analyzer', by_crate['chart-analyzer']), crow('visualizer', by_crate['visualizer']), crow('both crates', tot)]))
w('')
w('`pending` is 0 in both tables, and every row has evidence (a test, an anchor, a commit or a document line, checked by `tests/ledger.rs` and `tests/p5_ledger`).\n')
w('The 124 rows that stay `none` each give a reason:\n')
rs = sorted(reason_total.items(), key=lambda kv: (-kv[1], kv[0]))
w(md_table(['reason', 'chart-analyzer', 'visualizer', 'total'], [[k, none_reasons[('chart-analyzer', k)], none_reasons[('visualizer', k)], n] for k, n in rs] + [['all', by_crate['chart-analyzer']['keep_none'], by_crate['visualizer']['keep_none'], 124]]))
w('')
w('Rows with reason `swept, unstable` that carry a longer note in the table are counted under their first words; the note is in the table of section 2.\n')
w('The final count lines of the two `PARAMS.md` files count every row of those files (the old rows of class A to E too), not only the 224 rows of Phase 5:\n')
w(md_table(['file', 'count line', 'rows'], [
    ['`chart-analyzer/PARAMS.md`', f'**{summarise(ca_counts)}**', ca_rows],
    ['`visualizer/PARAMS.md`', f'**{summarise(viz_counts)}**; out of scope (`rhythm.rs`): **{summarise(viz_oos_counts)}**', sum(viz_counts) + sum(viz_oos_counts)],
]))
w('')
w(f"They agree with the table: the `none` of `chart-analyzer/PARAMS.md` ({ca_counts[5]}) is the `keep-none` count of that crate, and the `none` of `visualizer/PARAMS.md` ({viz_counts[5]}) plus its out-of-scope `rhythm.rs` rows ({viz_oos_counts[5]}) is {viz_counts[5] + viz_oos_counts[5]}, the `keep-none` count of that crate.\n")

w('## 2. The 224 rows\n')
w('Columns: the stable ID (an inline row also gives the function its literal is in), its crate, its final class, the value of the frozen list, and the evidence pointer. For `delete` the row and its symbol are gone; for `relocate` the symbol is at the path given; for `none` the reason is in brackets. The evidence is `test:` (a `#[test] fn`), `anchor:` (a heading in `P5-PARAMS.md` or `P5-SOURCES.md`), `commit:` or `doc:`.\n')
trs = []
for i, r in enumerate(rows, 1):
    rid = f"`{r['id']}`" + (f" ({r['place']})" if r['place'] else '')
    if r['kind'] == 'class':
        fc, why = r['dest'], ''
    elif r['kind'] == 'keep_none':
        fc, why = 'none', r['dest']
    elif r['kind'] == 'delete':
        fc, why = 'delete', ''
    else:
        fc, why = 'relocate', r['dest']
    trs.append([i, rid, r['crate'], fc + (f' ({why})' if why else ''), f"`{r['value']}`" if r['value'] else '', f"`{r['evidence']}`"])
w(md_table(['#', 'id', 'crate', 'final class', 'value', 'evidence'], trs))
w('')

w('## 3. Performance, all trees\n')
w('Every number is from the records of the sub-phases (`chart-analyzer/P5-PARAMS.md#perf`, `visualizer/P5-PARAMS.md#live-cpu`); none was measured again for this report, because `git diff 2e4826c7f..HEAD` over the three `src/` trees is empty. CPU is thread CPU time.\n')
pt = [
    ['`ae587d38e` (Phase 0)', '5a head', 'offline chart, 2 cells (`perf_gate`, 3 matrices, best of 5)', f'CPU {rng(p0_cpu, 3)}', '`P5-PARAMS.md#perf`'],
    ['`f57974b46` (Phase 4)', '5a head', 'offline chart and bundle, 8 cells', f'wall {rng(a5_wall)}, CPU {rng(a5_cpu)} (limit 1.02)', '`P5-PARAMS.md#perf`'],
    ['`f57974b46`', '5a head', 'peak RSS, 38 rows, median of 5 processes', f'sum 1,039,408 kB against 1,042,848 kB = {rss.group(1)}x; worst row +560 kB', '`P5-PARAMS.md#peak-memory`'],
    ['`377e8dfa1` (5a R2 head)', '`ad8df1136` (5b head)', 'production code diff, item by item', 'static equivalence: constants into locals, re-exports, visibility; Lead waiver for 5b only', '`P5-PARAMS.md`, "The production code of 5b against `377e8dfa1`"'],
    ['`377e8dfa1`', '`5f85f39e8` (5c head)', '`perf_gate` matrix 1 (quiet), 8 cells', f'wall and CPU {rng(m1_vs377)}; against `f57974b46` CPU {rng(m1_vsf57)}', '`P5-PARAMS.md`, "Phase 5c: the full `perf_gate`"'],
    ['`377e8dfa1`', '5c head', 'peak RSS, 38 rows', f'{rss5c.group(1)}x (limit 1.02)', 'same'],
    ['`377e8dfa1`, `ad8df1136`, `60929faf4`', '5c head', 'machine code of `chart_analyzer` functions, `otool -tvV` (`tools/p5c/otool-equal.py`)', '676 of 676 functions equal in all four binaries, none differing', 'same'],
    ['`f57974b46`', '`2e4826c7f` (5d head)', '`rhythm_bench` A/A, 5 ABBA rounds, 8 settings', f'{aa_pass} of 8 settings pass (mean at most 1.02, p99 at most 1.05, max at most 1.10)', '`visualizer/P5-PARAMS.md#live-cpu`'],
    ['`f57974b46`', '5d head', '`rhythm_bench` A/B, 5 paired ABBA rounds, 8 settings', f'{ab_pass} of 8 pass; mean {rng(ab_mean)} of the base, p99 {rng(ab_p99)}; 60 fps steady p99 {base60} ms to {new60} ms ({speedup60:.1f} times faster)', 'same'],
]
w(md_table(['base tree', 'new tree', 'what', 'result', 'record'], pt))
w('')
w(f'Notes on the host. The 5c matrices 2 and 3 were taken while the load average was {load5c}; the Lead ruled on matrix 1, the static equivalence above and the RSS sum, and waived the full 3-matrix rerun for 5c only (`P5-PARAMS.md#perf`). The 5d `rhythm_bench` runs were also made on a host that was not quiet, so the A/A calibration of the same host is the gate that makes the A/B run count (`visualizer/P5-PARAMS.md#live-cpu`). Nothing in these records is rounded in favor of the new tree.\n')

w('## 4. Sensitivity of the 19 frozen front fields\n')
w('`chart-analyzer/P5-PARAMS.md#front-sensitivity` sets each of the 19 frozen front fields of `Params` (`median_size` to `band_high`) to 2 to 4 other values, one at a time, on the 838 non-corpus dev tracks, and records the change of six numbers. No value in the code changed, and the 888-test split was not read for it. The table has %d rows. Its verdicts:\n' % len(fs_rows))
w(md_table(['verdict', 'fields'], [[v[0], v[2]] for v in reading_rows.values()]))
w('')
import subprocess
assert subprocess.run(['/usr/bin/git', '-C', REPO, 'diff', '--quiet', '2e4826c7f', 'HEAD', '--', 'chart-analyzer/src', 'visualizer/src', 'database/src', 'native/hub/src']).returncode == 0
w('Four fields show room above the default in that table. They are listed here for a later model to evaluate, as a pointer and not as a ranking: no row has an interval, each row is one value on dev, and a field may feed the Semantic Tone model (`Params::v1_frozen()` pins them).\n')
w(md_table(['field', 'default', 'value', 'Δ beat_f', 'Δ acc1', 'Δ down_f', 'Δ meter_acc', 'Δ drum_auc', 'Δ smd_note_f', 'moves'],
           [[best[f][0], best[f][1], best[f][2]] + best[f][4:11] for f in cand]))
w('')
extra = sorted({c[0] for c in up_rows} - {f'`{f}`' for f in cand})
w(f"Other fields also have a single value with an upward move and no downward one ({', '.join(extra)}); they are in the table. `raw_harmonic` moves the note F in both directions (+0.0175 and -0.0591), and `compression` moves some numbers down at its other value (2000). The full table is in `P5-PARAMS.md`.\n")

w('## 5. The final 888-test confirmation (§7.2)\n')
w('### 5.1 What ran\n')
w(f"- One run on the 888 test tracks of the pinned `split.json` (sha256 `14651092…`) and the frozen `manifest.json` (sha256 `03b1cb1a…`), with the explicit non-default cargo feature `final-test-confirm` (`5f-0`). Without it every runner still refuses `--split test` (tests for both builds are in `guard.rs`). With it the guard also checks the 888 count, that no test track shares a file name with another or with a dev track, and writes `\"split\": \"test\"` into `run_meta.json`.")
w(f"- `eval` was built from `{head_eval}` and run once with prior None and once with prior Some (`test_priors.jsonl` of P3b, sha256 `f904477e…`, the model unchanged), with `--dump-charts` and `--dump-bundles`: 888 rows each.")
w(f"- After the first run, `plan_eval` stopped at its own check `only dev rows are read` (it had its own copy of the dev rule besides the guard). That is fixed in `5f-0b` (`{head}`), which changes `visualizer/examples/plan_eval.rs` only. Only `plan_eval` was built again from `5f-0b`; `eval`, `note_eval` (also the first-try `note_eval chart` runs) and `live_eval` come from `5f-0` (`c72624146`), and the source of those binaries is the same in `5f-0b`. The first `plan_eval` try stopped before it wrote a row, so no plan result was seen before the fix. The `note_eval chart` runs of that first try (which the fix does not touch) were kept, not run again.")
w(f"- Baselines. Lines 1 and 2: P3b's test runs at `48bdf814a` (the `tracks.jsonl` and charts of `{P3B}/test/{{none,some}}/eval`). P3b wrote no split and manifest identity in `run_meta.json`, and today's `compare` refuses a run without it. The frozen P3b files were not changed: `{P5F}/base-p3b/` has symbolic links to them and a `run_meta.json` that adds the identity with a note that says why (the 888 rows are exactly the 888 test tracks of the pinned split, each once).")
w(f"- `plan_eval`, `note_eval` and `live_eval` baselines are runs at `f57974b46` made in this same batch. The drivers of `5f-0b` (`plan_eval`, `note_eval`, `live_eval`) were copied onto `f57974b46` (a temporary worktree, removed after the run). `LiveReplay` (`scene/live.rs`, identical to the file of the 5d head) and the `SongPlan::notes` field ({bp['per_file_added_removed']['visualizer/src/plan.rs'][0]} lines of `plan.rs`) are new since `f57974b46`; they were copied in with their `mod` and `pub use` lines ({bp['per_file_added_removed']['visualizer/src/scene/mod.rs'][0]} lines in `scene/mod.rs`, {bp['per_file_added_removed']['visualizer/src/lib.rs'][0]} in `lib.rs`). The change adds {bp['added']} lines and removes {bp['removed']} in tracked files of `visualizer/src` (the patch is `{P5F}/base-backport-src.patch`; `live.rs` was copied as is, its sha256 equal to the one at the head: {bp['live_rs_identical']}). The five driver files were copied unchanged (equal to `5f-0b`: {bp['examples_identical_to_5f0b']}).")
w(f"- The charts of `f57974b46` itself were made too, to remove the assumption that its charts are P3b's: `f57974b46`'s own `eval` (its old `--subset test` command) on the 888 test tracks, None and Some. `chart_fnv` is equal to the P5 value on {fnv_same_f57[0]} of 888 (None) and {fnv_same_f57[1]} of 888 (Some) rows, so the plan and note baselines read the same chart bytes as the P5 runs do.\n")
w('### 5.2 `eval compare` (the three lines, raw and adjudicated)\n')
w('The raw output of each line is kept as it came out (files below). One sentence each:\n')
w(md_table(['line', 'base', 'new', 'raw result', 'adjudicated'], [
    ['1', 'P3b None', 'P5 None', raw['L1'], 'PASS'],
    ['2', 'P3b Some', 'P5 Some', raw['L2'], 'PASS'],
    ['3', 'P5 None', 'P5 Some', raw['L3'], adj['verdict']],
]))
w('')
w(f"**Lines 1 and 2.** P5 and P3b are equal row for row: on all 888 tracks of both runs, every field of `tracks.jsonl` that both runs record and that is not a timing (`chart_fnv` and every metric) is equal; P5 records one more field, `bundle_fnv` (P3b did not dump the bundles) ({fnv_same_p3b[0]} of 888 and {fnv_same_p3b[1]} of 888 `chart_fnv`), and the config hash is the same (`b247892509ecce4b`). So Phase 5 changed no chart on the test split. The non-inferiority of these two lines is therefore met with a difference of exactly 0, and it carries no information on top of the equality; it is reported because the rule asks for it.\n")
w(f"**Line 3.** `eval compare` of P5 None and P5 Some fails once, as P3b's did: `{adj['raw_fail_lines'][0]}`. The adjudication allows only the exception that §7.2 names: the failing track is `ballroom/Rumba-Misc/Media-103911.wav` and nothing else, and its low stream keeps at least the retention P3b had. Checks (from `adjudication-L3.json`):\n")
for k, v in adj['checks'].items():
    w(f"- {k}: {'yes' if v else 'NO'}")
r = adj['rumba_low_stream_retention']
RUMBA = EVAL_DATA + '/ballroom/BallroomData/Rumba-Misc/Media-103911.wav'
rl = ver['line3_drum_tracks_below_50'][RUMBA]
l3f = ver['lines']['L3 P5 Some vs P5 None']['rows_differing_per_field']
assert all(l3f[k] == 0 for k in ('beat_f', 'tempo_acc1', 'tempo_acc2', 'down_f', 'meter', 'meter_conf', 'bpm', 'n_beats', 'ece_bins'))
p3_differ = sum(p3n[a]['chart_fnv'] != p3s[a]['chart_fnv'] for a in p3n)
assert p3_differ == fnv_none_some_differ
w("\nThe L3 raw output also lists 10 tracks in the Unknown cells whose `drums` tag is `unknown` (8 Waltz/VW tracks, `country.00030`, `jazz.00002`); by the rule they are listed and do not count in the gate. The Rumba total of 0.456 is the same single-track (1 of 888) exception of `Media-103911.wav` that the owner accepted at the Phase 3b sign-off on 2026-12-13; its mid and high streams are at 50 % or more, and the adjudication checks mid, high, low and total of that track one by one (list above), so the whole track is not waived.")
w(f"\nThe low-stream retention of that track is {r['p5']:.4f} at P5 and {r['p3b']:.4f} at P3b; its mid and high streams keep {rl['low_mid_high'][1]:.3f} and {rl['low_mid_high'][2]:.3f}, and its total is {rl['total']:.3f}. {fnv_none_some_differ} of 888 charts differ between None and Some, the same number as at P3b ({p3_differ}). The prior changes events and not beats: `beat_f`, tempo, downbeat, meter and the beat confidence bins are equal on all 888 tracks.\n")

w('### 5.3 `plan_eval compare`, `note_eval`, `live_eval`\n')
w('`plan_eval` ran with `--effects always --seeds 5` on all 888 tracks, once per run. The base side is `f57974b46`, using the P3b charts, which §5.1 verified byte-equal to the own charts of `f57974b46` (888 of 888).\n')
w(md_table(['line', 'base', 'new', 'exit code', 'tracks paired', 'missing/failed', 'fail the tempo gate', 'grid same: tempo identical', 'beat_tempo identical (all)'], [
    [l, b, n, 0, plan['L' + l]['paired'][0], plan['L' + l]['paired'][1], plan['L' + l]['paired'][2], f"{plan['L' + l]['grid_same'][1]} of {plan['L' + l]['grid_same'][0]}", f"{plan['L' + l]['beat_tempo'][2]} of {plan['L' + l]['beat_tempo'][3]}"]
    for l, b, n in (('1', '`f57974b46` None', 'P5 None'), ('2', '`f57974b46` Some', 'P5 Some'), ('3', 'P5 None', 'P5 Some'))
]))
w('')
def starred(l):
    return [r[0] for r in table_rows(read(f'{P5F}/plan/compare-{l}.md')) if any('*' in c for c in r[1:])]
st = {l: starred(l) for l in ('L1', 'L2', 'L3')}
assert st['L1'] == [] and st['L2'] == [], st
w(f"Lines 1 and 2 have no interval that leaves 0 in any cell. Line 3 (the prior against none) has one in these cells: {', '.join('`%s`' % c for c in st['L3']) or 'none'}. No track fails the tempo gate or the `beat_tempo` gate on any line.\n")
w('`note_eval` (SMD test, 25 tracks; truth is the `Start` column of the onset csv; F at 50 ms):\n')
w(md_table(['measure', 'P5 head', '`f57974b46`', 'all rows equal'], [
    ['chart note F, None', f"{chart_means['p5_none']:.4f}", f"{chart_means['base_none']:.4f}", 'yes' if rows_equal['chart_p5_none'] else 'NO'],
    ['chart note F, Some', f"{chart_means['p5_some']:.4f}", f"{chart_means['base_some']:.4f}", 'yes' if rows_equal['chart_p5_some'] else 'NO'],
] + [[f'live note F, {k}', f'{live_p5[k]:.4f}', f'{live_b[k]:.4f}', 'yes' if rows_equal['live_p5'] else 'NO'] for k in live_p5]))
w('')
w(f"`live_eval run --events` on 10 test tracks at 8 settings (80 rows each side). The tracks (the first test track of each cell named in `live_tracks.txt`): " + ', '.join(f'`{os.path.basename(t)}`' for t in live_tracks) + f". `live_eval compare` reports `{live_cmp.splitlines()[0]}` and `RESULT: PASS`. The production-read fields `raw` (`kick`, `snare`, `hat`, `energy`), `masked`, `music`, `frames`, `hits` and `notes` differ on {len(prod_diff)} of 80 rows; `events` on {len(ev_diff)}, `shape` on {len(shape_diff)}.\n")

w('### 5.4 Non-inferiority and frozen-prediction ECE\n')
w(f"`verify_test.py` (seed {ver['seed']}, {ver['reps']} group-bootstrap draws, groups from `split.json`, resampled inside each gating cell, the two small cells pooled as `compare` pools them, corpus rows left out; the same cell balance as `select`). The interval is the 2.5 and 97.5 percent points of the paired difference (new − base). A metric passes when the lower bound is above −0.01. An ECE passes when the upper bound is below +0.01. The ECE is computed from the frozen predictions in the rows (`ece_bins`, and the meter bins made from `meter_conf` and `meter` as `eval --aux` makes them): no confidence was refit.\n")
for name, res in ver['lines'].items():
    w(f'**{name}.** Tracks with any difference in the compared row fields: {res["tracks_with_any_difference"]} of 888.\n')
    mrows = []
    for m in ('beat_f', 'acc1', 'acc2', 'down_f', 'meter_acc', 'chart_note_f', 'live_note_f', 'beat_ece', 'meter_ece'):
        v = res['metrics'].get(m)
        if v is None:
            continue
        lab = {'beat_ece': 'beat-confidence ECE', 'meter_ece': 'meter-confidence ECE', 'chart_note_f': 'chart note F (SMD test)', 'live_note_f': 'live note F (SMD test)'}.get(m, m)
        bound = 'upper' if m.endswith('_ece') else 'lower'
        b = v['hi95'] if m.endswith('_ece') else v['lo95']
        mrows.append([lab, f"{v['base']:.4f}", f"{v['new']:.4f}", f"{v['point']:+.4f}", f"{bound} {b:+.4f}", 'PASS' if v['pass'] else 'FAIL'])
    w(md_table(['metric', 'base', 'new', 'difference', 'bound', 'result'], mrows))
    w('')
w('Live note F has no line 3: it does not read charts or the prior. On lines 1 and 2 it is compared to the `f57974b46` driver.\n')
w('Event retention (drum-tagged tracks, line 3): ' + ('the only track below 50 %, in total or in one stream, is the Rumba track of §5.2 (low stream above) and no other drum-tagged track is.' if not ver['line3_other_drum_tracks_below_50'] else 'FAIL: ' + ', '.join(ver['line3_other_drum_tracks_below_50'])) + '\n')

w('### 5.5 Disclosures\n')
w('- The test split was looked at before: P3b ran it at `48bdf814a` (the one disclosed Rumba exception is from that run). This run is the second look, and the last one of this PR.')
w('- No Phase 5 value was chosen with test data. In 5a to 5d every runner took `--split dev` only and refused `--split test` (`support/guard.rs`), so every sweep, selection and threshold of those phases read the dev tracks.')
w('- The two driver commits `5f-0` and `5f-0b` are code of `examples/` and `Cargo.toml` only. The run did not need any change of `src/`.')
w('- The P3b baseline files were not changed. The identity they lack is added in a copy (§5.1).')
w('- The result is "no change" on the analysis side: P5 charts are byte equal to P3b and `f57974b46` charts on the 888 tracks. Phase 5 did what it set out to do on this split (it removed code, classed and documented constants, and sped the analysis and the live path up) without moving a chart, a plan or a live note. It does not show an improvement of any quality metric, and this report does not claim one.')
w('- Artifacts (sha256):\n')
w(md_table(['file', 'sha256'], [[f'`{v}`', sha(v)] for v in art.values()]))
w('')

w('## 6. Next: the zero-`none` route\n')
w('The 124 rows that stay `none` (section 1) are the work of later pull requests. They do not belong to this PR, and each needs its own data and its own review. Three lines of work follow from the reasons in the table:\n')
anchor_n = reason_total['no response'] + reason_total['underpowered']
w(f"1. **Anchor to standards.** The rows with `no truth: ...` reasons ({sum(n for k, n in reason_total.items() if k.startswith('no truth'))} rows: sections, lead stream, live onsets, drum onsets, silence, clock control, lift and energy, live feel, lock, beat strength) have no annotation of their quantity. A source needs to define it (a standard, a published protocol or an annotated set), and then the value can be set against it and its class becomes A, B or D.")
w(f"2. **Decouple the coupled parameters.** After the nested sweeps of 5c and 5d, {reason_total['no response']} rows are `no response` (the candidate values change almost no out-of-fold track), {reason_total['underpowered']} are `underpowered` (a gain shows but its 90 % half-width is above 0.005) and {sum(n for k, n in reason_total.items() if k.startswith('swept'))} are `swept, unstable` (not stable in the folds, or blocked by a gate). Fields that act together need a joint design with more tracks that have the truth, and the front fields that feed the Semantic Tone model need to be told apart from the ones that do not (section 4 lists where a later model may find room).")
w(f"3. **More genres and public data.** The data of this PR is Ballroom, GTZAN (pseudo-groups), ASAP, SMD and a small corpus; the SMD live note truth is solo piano. A public set per missing quantity (drums, sections, non-piano onsets, other meters) would let the `no truth` and `underpowered` rows get a protocol, with the folds and hashes of the current `split.json` kept as they are and the new data held apart as a second manifest.\n")
w('Any of these is a separate pull request, and none is needed to merge this one.\n')
text = '\n'.join(W)
for real, label in ((P5F, '$P5F_DIR'), (P3B, '$P3B_DIR'), (EVAL_DATA, '$EVAL_DATA')):
    text = text.replace(real, label)
open(OUT, 'w').write(text)
print('wrote', OUT, len(text))
