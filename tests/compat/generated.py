# SPDX-License-Identifier: GPL-2.0-only
"""Deterministic input probes. Case i has the same bytes for any suite size."""
import random

from cases import patch
from compare import CLEAN, HIDDEN, SHOW

SEED = 0xC562BA94
HEADER = CLEAN.partition(b"@@ -")[0]
MAIL = (b"From: J Doe <j@example.org>\nSubject: [PATCH] demo: Sample\n\n"
        b"Change the return value.\n\nSigned-off-by: J Doe <j@example.org>\n---\n")
GAPS = ["", " ", "  ", "\t", " \t"]
OPS = ["+", "-", "/", "*", "&", "^", "!=", "%", "=", "||", "|", "<<", ">>",
       "<", "<=", "+=", "==", ">", "&&", "->", ".", ",", "?", ":", "-="]


def hunk(rows, start=4, count=None):
    if count is None:
        count = sum(row.startswith((b"+", b" ")) for row in rows)
    old = sum(row.startswith((b"-", b" ")) for row in rows)
    return b"@@ -%d,%d +%d,%d @@\n" % (start, old, start, count) + b"\n".join(rows) + b"\n"


def payload(index, group, rng):
    pick = rng.choice
    if group == "hunk":
        rows = [pick([b" ", b"", b"+x=1;", b"-x=2;", b"  \t", b"+", b"!",
                      b"\\ No newline at end of file", b"+\tif (a)", b"no prefix"])
                for _ in range(rng.randrange(1, 12))]
        return HEADER + hunk(rows, rng.randrange(0, 5), rng.randrange(0, 14))
    if group == "mail":
        message = MAIL + HIDDEN
        return message[:rng.randrange(1, len(message))]
    if group == "bytes":
        # Include every octet, malformed UTF-8, ASCII controls and a genuine
        # escape-codepoint sequence. Keep arbitrary data inside a comment.
        samples = [b"\xc0\x80", b"\xfe", b"\xc2", b"\xed\xa0\x80", b"\x7f",
                   "\U000f0000\u00ff".encode(), "雪☃".encode(), bytes(range(256))]
        chunk = bytes(rng.randrange(256) for _ in range(rng.randrange(1, 30)))
        if index % 3 == 0:
            chunk = samples[(index // 3) % len(samples)]
        return HEADER + hunk([b"+/* " + chunk + b" */  ", b"+\treturn 0;"])
    if group == "macro":
        left, right = pick([("(", ")"), ("call(", ")"), ("(void *)(", ")"), ("wrap(a, ", ")")])
        depth = rng.randrange(1, 28)
        body = left * depth + "x+y" + right * (depth - index % 2)
        return patch("#define STEP(x,y) \\\n\t" + pick(["do { ", " ", "({ ", ""]) +
                     body + pick(["; } while (0)", "; })", "", " \\"]))
    if group == "operators":
        items = [pick(["a", "b", "1", "foo(i)", "s->name", "p[2]", "(int)x", "*p", "-1"])
                 for _ in range(4)]
        expr = items[0]
        for term in items[1:]:
            expr += pick(GAPS) + pick(OPS) + pick(GAPS) + term
        return patch(pick(["\treturn ", "\tx = ", "\t", ""]) + expr + pick([";", ";  ", " ;;"]))
    if group == "quote":
        parts = ["int", " ", "==", "/*", " */", '"hi"', '("', '");', " //", "\\", "x",
                 "'a'", "foo(", ")", " \t", "/* x */", "{}", ";", "=", " -", "<", "é"]
        return patch("\n".join("".join(pick(parts) for _ in range(rng.randrange(1, 9)))
                               for _ in range(rng.randrange(1, 7))))
    if group == "control":
        lines = [" void f(void *p)", " {", "+\tif (p) {", "-\t\tdrop(p);", "+\t\tkfree(p);",
                 "+\t}", "+\telse", "+\t\treturn;", " }"]
        for _ in range(rng.randrange(4)):
            del lines[rng.randrange(len(lines))]
        return HEADER + hunk([line.encode() for line in lines])
    if group == "boundary":
        data = pick([CLEAN, HIDDEN, MAIL + HIDDEN, patch("int x = 0;  "), patch("/* hi */\n")])
        ending = pick([b"\r\n", b"\n", b"\r", b"\r\r\n"])
        return data.replace(b"\n", ending).rstrip(b"\n\r") + pick([b"", ending, b"\r", b"\n\n"])
    if group == "multi":
        file = pick(["net/test.c", "tools/header.h", "drivers/example.c", "file.rs", "example.txt"])
        other = pick(["if(a){\n\tb();\n}", "call( x ,y );", "long unsigned a = 0;\n",
                      "\tif (v)\n\t\tkfree(v);", "/*\n * Test\n */", ""])
        return HIDDEN + hunk([b"+\tint var;", b" ", b"+\treturn(x);"], 44) + patch(other, file)
    if group == "width":
        width = pick([8, 16, 79, 80, 81, 99, 100, 101, 120])
        word = pick(["a", "é", "🦀", "a ", "\t", "x_", "ab\t"])
        return patch(pick(["\t", "    ", "", "  \t"]) + "/* " + word * width + " */")
    raise AssertionError(group)


def generated(count):
    groups = ["hunk", "mail", "bytes", "macro", "operators", "quote", "control", "boundary",
              "multi", "width"]
    for i in range(count):
        rng = random.Random(SEED + i)
        index, pos = divmod(i, len(groups))
        group = groups[pos]
        data = payload(index, group, rng)
        options = rng.choice([[], ["--fix"], ["--fix", "--strict"], ["--strict", "--emacs"],
                              ["--showfile", "--fix"], ["--terse", "--strict"],
                              ["--strict", "--fix", "--ignore", "SPACING"]])
        yield (f"generated-{group}-{i:05d}", [*SHOW.split(), *options, "-"], data, {}, False, {})
