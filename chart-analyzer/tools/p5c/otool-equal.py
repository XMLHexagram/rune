#!/usr/bin/env python3
"""Machine-code equality of the `chart_analyzer` functions of two or more `perf_gate` binaries.

  otool-equal.py BIN_A BIN_B [BIN_C ...]

For each binary `otool -tvV` is read; every function whose symbol names `chart_analyzer` is cut out, its
addresses and branch targets are replaced by `ADDR` and the symbol's `17h<hash>E` suffix is dropped, and the
instruction text is hashed. The report lists, for each pair against the first binary, the number of functions
in both, those whose instructions are equal, and those that differ or exist on one side only.
"""
import hashlib
import re
import subprocess
import sys

HEX = re.compile(r"0x[0-9a-f]+")
HASH = re.compile(r"17h[0-9a-f]{16}E")


def functions(path):
    out = subprocess.run(["otool", "-tvV", path], capture_output=True, text=True, check=True).stdout
    funcs, name, body = {}, None, []
    for line in out.splitlines():
        if line.endswith(":") and not line.startswith(("\t", " ")) and not re.match(r"^[0-9a-f]{8,}", line):
            if name:
                funcs[name] = body
            name = HASH.sub("", line[:-1]) if "chart_analyzer" in line else None
            body = []
        elif name:
            line = re.sub(r"^[0-9a-f]{16}\t", "", line)
            body.append(HEX.sub("ADDR", HASH.sub("", line)))
    if name:
        funcs[name] = body
    return {n: hashlib.sha256("\n".join(b).encode()).hexdigest() for n, b in funcs.items()}


def main():
    bins = sys.argv[1:]
    base = functions(bins[0])
    print(f"{bins[0]}: {len(base)} chart_analyzer functions")
    for other in bins[1:]:
        o = functions(other)
        both = base.keys() & o.keys()
        same = [n for n in both if base[n] == o[n]]
        diff = sorted(both - set(same))
        only_a = sorted(base.keys() - o.keys())
        only_b = sorted(o.keys() - base.keys())
        print(f"{other}: {len(o)} functions; in both {len(both)}, equal {len(same)}, differ {len(diff)}, only in first {len(only_a)}, only here {len(only_b)}")
        for n in diff[:20]:
            print("  differs:", n[:160])
        for n in only_a[:10]:
            print("  only in first:", n[:160])
        for n in only_b[:10]:
            print("  only here:", n[:160])


main()
