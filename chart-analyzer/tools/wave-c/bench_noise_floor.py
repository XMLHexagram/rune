#!/usr/bin/env python3
"""The p99 gate of `rhythm_bench` against the noise of its own host (Wave C).

`rhythm_bench verdict` reads the tables `A/A` (the base against itself) and `A/B` (the base against
the head): rows `| setting | mean x | p99 x | max x | p99 ms (base, new) |`. The gate of the head is
that every setting has a p99 ratio of at most 1.01, or, where the frame costs about 31 microseconds and
the host's own noise is larger than 1 %, at most the largest p99 ratio the A/A pairs showed plus 0.005;
and that every mean ratio is at most 1.005. Every value, and the floor it was held to, is printed.

usage: bench_noise_floor.py AA_VERDICT.md AB_VERDICT.md
       bench_noise_floor.py --selftest
"""
import re
import sys

LIMIT = 1.01
MARGIN = 0.005
MEAN_LIMIT = 1.005


def rows(text):
    out = {}
    for line in text.split("\n"):
        m = re.match(r"\|\s*(\d+hz_\w+)\s*\|\s*([\d.]+)\s*\|\s*([\d.]+)\s*\|\s*([\d.]+)\s*\|", line)
        if m:
            out[m.group(1)] = tuple(float(m.group(i)) for i in (2, 3, 4))
    return out


def judge(aa_text, ab_text):
    aa, ab = rows(aa_text), rows(ab_text)
    problems = []
    if len(aa) != 8 or len(ab) != 8 or set(aa) != set(ab):
        return ["need 8 settings in both tables"], []
    if "RESULT: PASS" not in ab_text or "RESULT: PASS" not in aa_text:
        problems.append("a verdict is not PASS")
    floor = max(LIMIT, max(p99 for _, p99, _ in aa.values()) + MARGIN)
    lines = [f"A/A p99 largest {max(p99 for _, p99, _ in aa.values()):.3f}; floor {floor:.3f} (limit {LIMIT}, A/A + {MARGIN})"]
    for name, (mean, p99, _) in ab.items():
        verdict = "ok"
        if mean > MEAN_LIMIT:
            verdict = "MEAN"
            problems.append(f"{name}: mean {mean:.3f} > {MEAN_LIMIT}")
        if p99 > floor:
            verdict = "P99"
            problems.append(f"{name}: p99 {p99:.3f} > {floor:.3f}")
        lines.append(f"{name}: mean {mean:.3f} p99 {p99:.3f} ({'within ' + str(LIMIT) if p99 <= LIMIT else 'in the A/A noise'}) {verdict}")
    return problems, lines


def selftest():
    def table(p99s, means=None):
        names = ["44100hz_20fps_steady", "44100hz_30fps_steady", "44100hz_60fps_backlog", "44100hz_60fps_empty",
                 "44100hz_60fps_steady", "48000hz_20fps_steady", "48000hz_30fps_steady", "48000hz_60fps_steady"]
        body = "".join(f"| {n} | {(means or [1.0] * 8)[i]} | {p99s[i]} | 1.0 | 0.03, 0.03 |\n" for i, n in enumerate(names))
        return "| setting | mean x | p99 x | max x | p99 ms |\n|---|---|---|---|---|\n" + body + "\nRESULT: PASS\n"
    quiet = table([1.0] * 8)
    assert judge(quiet, table([1.0] * 7 + [1.009]))[0] == []
    assert judge(quiet, table([1.0] * 7 + [1.015]))[0]
    noisy = table([1.013] + [1.0] * 7)
    assert judge(noisy, table([1.0] * 7 + [1.015]))[0] == []
    assert judge(noisy, table([1.0] * 7 + [1.02]))[0]
    assert judge(quiet, table([1.0] * 8, [1.0] * 7 + [1.01]))[0]
    print("selftest ok")


def main(argv):
    if argv[1:2] == ["--selftest"]:
        selftest()
        return 0
    problems, lines = judge(open(argv[1]).read(), open(argv[2]).read())
    print("\n".join(lines))
    for p in problems:
        print("FAIL", p)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
