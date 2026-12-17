#!/usr/bin/env python3
"""Parse the two P5_MIGRATION tables (chart-analyzer/tests/ledger.rs, visualizer/tests/ledger.rs)
into rows: crate, id, kind (class|keep_none|delete|relocate), label/reason/path, value, evidence."""
import re, sys, json

import os

# The repository root: this file is chart-analyzer/tools/p5f/ledger_dump.py.
W = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..'))


def tokens(body):
    """Split the table body into top-level calls `name(args)[.method(args)]*,`; strings are Rust literals."""
    i, n, out = 0, len(body), []
    while i < n:
        m = re.compile(r'\s*([a-z_]+)\(').match(body, i)
        if not m:
            break
        name, j, depth, args, cur, instr = m.group(1), m.end(), 1, [], '', False
        while depth:
            c = body[j]
            if instr:
                if c == '\\':
                    cur += body[j:j + 2]
                    j += 2
                    continue
                if c == '"':
                    instr = False
                cur += c
            else:
                if c == '"':
                    instr = True
                    cur += c
                elif c == '(':
                    depth += 1
                    cur += c
                elif c == ')':
                    depth -= 1
                    if depth:
                        cur += c
                elif c == ',' and depth == 1:
                    args.append(cur.strip())
                    cur = ''
                else:
                    cur += c
            j += 1
        if cur.strip():
            args.append(cur.strip())
        # optional `.at("...")` or other method chain on the same entry
        tail = ''
        while True:
            ws = re.compile(r'\s*').match(body, j)
            if body[ws.end():ws.end() + 1] != '.':
                break
            j = ws.end()
            k = j
            depth = 0
            instr = False
            while True:
                c = body[k]
                if instr:
                    if c == '\\':
                        k += 2
                        continue
                    if c == '"':
                        instr = False
                elif c == '"':
                    instr = True
                elif c == '(':
                    depth += 1
                elif c == ')':
                    depth -= 1
                    if depth == 0:
                        k += 1
                        break
                k += 1
            tail += body[j:k]
            j = k
        out.append((name, args, tail))
        m2 = re.compile(r'\s*,').match(body, j)
        i = m2.end() if m2 else j
    return out


def lit(s):
    s = s.strip()
    m = re.fullmatch(r'"((?:[^"\\]|\\.)*)"', s, re.S)
    assert m, s
    return bytes(m.group(1), 'utf-8').decode('unicode_escape') if '\\' in m.group(1) else m.group(1)


def table(path, crate):
    src = open(path).read()
    m = re.search(r'const P5_MIGRATION: \[Migration; (\d+)\] = \[\n', src)
    declared = int(m.group(1))
    start = m.end()
    end = src.index('\n];', start)
    rows = []
    body = re.sub(r'(?m)^\s*//.*$', '', src[start:end])
    for name, args, tail in tokens(body):
        a = [lit(x) for x in args]
        place = ''
        if tail:
            pm = re.fullmatch(r'\.\w+\(("(?:[^"\\]|\\.)*")\)', tail.strip(), re.S)
            assert pm, tail
            place = lit(pm.group(1))
        if name == 'class':
            r = dict(id=a[0], kind='class', dest=a[1], value=a[2], evidence=a[3])
        elif name == 'keep_none':
            r = dict(id=a[0], kind='keep_none', dest=a[1], value=a[2], evidence=a[3])
        elif name == 'delete':
            r = dict(id=a[0], kind='delete', dest='', value=a[1], evidence=a[2])
        elif name == 'relocate':
            r = dict(id=a[0], kind='relocate', dest=a[1], value=a[2], evidence=a[3])
        else:
            raise SystemExit(f'unknown constructor {name}')
        r['crate'] = crate
        r['place'] = place
        rows.append(r)
    assert len(rows) == declared, (path, len(rows), declared)
    return rows


def load():
    return (table(f'{W}/chart-analyzer/tests/ledger.rs', 'chart-analyzer')
            + table(f'{W}/visualizer/tests/ledger.rs', 'visualizer'))


if __name__ == '__main__':
    rows = load()
    json.dump(rows, open(sys.argv[1] if len(sys.argv) > 1 else '/dev/stdout', 'w'), indent=1)
