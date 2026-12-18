#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Collect source-site evidence without modifying the live parity oracle."""
import argparse
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory

from cases import all_cases
from compare import PROG, PIN, run, verify, fingerprint

HERE = Path(__file__).resolve().parent
EVENT = re.compile(rb"\x1e(\d+):(ERROR|WARNING|CHECK):([A-Z0-9_]+)\x1f")
LEVEL = {"WARN": "WARNING", "ERROR": "ERROR", "CHK": "CHECK"}


def instrument(root, out):
    # Insert the exact source position as a second argument. Perl's caller
    # reports the enclosing statement, which can span multiple report sites.
    source = (root / PROG).read_bytes().splitlines(keepends=True)
    inventory = json.loads((HERE / "inventory.json").read_text())
    for pos in {s["line"] for m in inventory["messages"].values() for s in m["sites"]}:
        line = source[pos - 1]
        call = re.search(br"""(?:\bWARN|\bERROR|\bCHK|&\{\$msg_level\})\(\s*(?:["'][A-Z0-9_]+["']|\$msg_type),""", line)
        if not call:
            raise ValueError(f"Check hook at upstream line {pos}")
        source[pos - 1] = line[:call.end()] + str(pos).encode() + b"," + line[call.end():]
    original = b"".join(source)
    original = original.replace(b"my ($type, $msg) = @_;", b"my ($type, $site, $msg) = @_;")
    original = re.sub(br'(report\("[A-Z]+", \$type, \$msg)\)', br"\1, $site)", original)
    stmt = b"\tmy $output = '';"
    trace = br'print STDERR "\x1e", $_[3], ":$level:$type\x1f";'
    if original.count(stmt) != 1:
        raise ValueError("Check the report() hook against the upstream pin")
    out.write_bytes(original.replace(stmt, stmt + trace))


def locations():
    found = defaultdict(list)
    for src in sorted((HERE.parents[1] / "src").rglob("*.rs")):
        fn = None
        for line in src.read_text().splitlines():
            if m := re.search(r"\bfn (\w+)", line):
                fn = m[1]
            if fn:
                for name in re.findall(r'"([A-Z0-9_]+)"', line):
                    loc = f"{src.stem}::{fn}"
                    if loc not in found[name]:
                        found[name].append(loc)
    return found


def collect(args):
    verify(args.linux)
    reference = json.loads((HERE / "inventory.json").read_text())
    assert reference["commit"] == PIN
    results = json.loads(args.results.read_text())
    cases = list(all_cases())
    if (set(results) != {c[0] for c in cases}
            or any(not results[c[0]]["passed"] or results[c[0]]["argv"] != c[1] for c in cases)):
        raise SystemExit("The complete unfiltered suite must pass before collecting coverage")
    rust = locations()
    sites = {}
    for kind, data in reference["messages"].items():
        for source in data["sites"]:
            for severity in source["levels"]:
                sites[source["line"], kind, LEVEL[severity]] = []
    with TemporaryDirectory(prefix="checkpatch-trace-") as tmp:
        traced = Path(tmp) / "traced.pl"
        instrument(args.linux, traced)

        def probe(case):
            info = results[case[0]]
            reference = info["reference"]
            if len(case) > 6 and case[6].get("absolute"):
                # Diagnostics include FindBin's absolute script path.
                with TemporaryDirectory(prefix="checkpatch-location-") as work:
                    reference = fingerprint(run(args.linux, None, case, parent=work))
                    status, out, err, effects = run(args.linux, traced, case, parent=work)
            else:
                status, out, err, effects = run(args.linux, traced, case)
            # Only a byte-identical *independent* suite.py comparison can
            # supply positive evidence. Fail if tracing changed the oracle.
            original = (status, out, EVENT.sub(b"", err), effects)
            if reference != fingerprint(original):
                raise ValueError(f"{case[0]} changed since the reference run")
            return [(int(pos), msg.decode(), level.decode()) for pos, level, msg in EVENT.findall(err)]

        with ThreadPoolExecutor(args.jobs) as pool:
            for case, events in zip(cases, pool.map(probe, cases)):
                for key in sorted(set(events)):
                    if key not in sites:
                        raise ValueError(f"Unmapped report {key} in {case[0]}")
                    sites[key].append(case[0])

    records = []
    for (line, msg, level), names in sorted(sites.items()):
        record = dict(line=line, type=msg, level=level, rust=rust[msg], cases=names)
        if not names:
            print(f"{line:4} {level:7} {msg}")
        records.append(record)
    seen = [s for s in records if s["cases"]]
    counts = {key: len({s[key] for s in seen}) for key in ("line", "type")}
    print(f'{counts["type"]}/{reference["counts"]["active_names"]} names, '
          f'{counts["line"]}/{reference["counts"]["report_sites"]} sites, '
          f"{len(seen)}/{len(records)} site and severity combinations")
    return dict(commit=PIN, verified=list(results), sites=records)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--linux", required=True, type=Path)
    parser.add_argument("--results", type=Path, default=Path("target/compat/results.json"))
    parser.add_argument("--output", type=Path, default=Path("target/compat/coverage.json"))
    parser.add_argument("--jobs", type=int, default=4)
    args = parser.parse_args()
    evidence = collect(args)
    args.output.write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
