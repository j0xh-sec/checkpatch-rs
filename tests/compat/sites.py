#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Check the pinned report-site map and generate focused filter and edit variants."""
import argparse
import csv
from pathlib import Path
import json

from cases import all_cases
from compare import PIN
from near import controls

MAP = Path(__file__).with_name("sites.tsv")
FIELDS = ("line", "type", "level", "function", "trigger", "near_miss")


def function(site):
    names = site["rust"]
    if len(names) == 1:
        return names[0]
    line = site["line"]
    if site["type"] == "SPDX_LICENSE_TAG":
        result = "files::license" if line < 3890 else "layout::source"
    elif site["type"] == "SPACING":
        if line < 5000:
            result = "layout::indentation"
        elif line < 5118:
            result = "declarations::definition_spacing"
        elif line < 5581:
            result = "spacing::operator_spaces" if 5264 <= line <= 5453 else "spacing::operators"
        elif line < 6000:
            result = "control::control"
        else:
            result = "kernel::kernel"
    elif site["type"] == "TRAILING_STATEMENTS":
        result = "control::conditions" if line == 5840 else "control::control"
    else:
        result = {
            3967: "layout::length", 4433: "c::check_blocks", 4443: "c::check_blocks",
            4640: "c::check_c", 5003: "declarations::definition_spacing",
            5022: "declarations::definition_spacing", 6186: "macros::macros",
            6230: "macros::macros", 6503: "strings::strings", 6707: "kernel::kernel",
            7195: "calls::calls", 7199: "calls::calls", 7322: "functions::functions",
            7579: "api::api",
        }[line]
    if result not in names:
        raise ValueError(f"Stale Rust mapping at {line}")
    return result


def rows(coverage):
    if coverage["commit"] != PIN:
        raise ValueError("Wrong baseline")
    negative = {int(pos): fixture[0] for group, fixture in controls() for pos in group.split()}
    if not set(negative.values()).issubset(coverage["verified"]):
        raise ValueError("Missing passing near-miss comparisons")
    preferred = {2989: "mail-no-desc", 3000: "mail-diff", 3069: "mail-bad-divider",
                 3661: "whitespace", 4007: "whitespace", 4160: "multi-blank",
                 6385: "hidden", 6413: "hidden", 6525: "hidden",
                 7625: "api-flex-zero", 7894: "mail", 7917: "mail-wrong-address"}
    for site in coverage["sites"]:
        line = site["line"]
        names = [n for n in site["cases"] if not n.startswith("near-")]
        if not names:
            raise ValueError(f"Missing trigger at {line} for {site['type']}")
        trigger = preferred.get(line, names[0])
        if trigger not in names:
            raise ValueError(f"Trigger {trigger} no longer exercises {line}")
        near = negative[line]
        if near in site["cases"]:
            raise ValueError(f"Near miss {near} triggered report at {line}")
        yield (line, site["type"], site["level"], function(site), trigger, near)


def read_map():
    with MAP.open() as stream:
        if stream.readline().strip() != "# " + PIN:
            raise ValueError("Update the site map when changing the pin")
        return list(csv.DictReader(stream, delimiter="\t"))


def variants():
    cases = {c[0]: c for c in all_cases()}
    seen = set()
    for site in read_map():
        trigger, kind = site["trigger"], site["type"]
        if (trigger, kind) in seen:
            continue
        seen.add((trigger, kind))
        _, argv, *rest = cases[trigger]
        if "--types" in argv or any(x.startswith("--types=") for x in argv):
            raise ValueError(f"Already filtered fixture {trigger}")
        selected = kind if not kind.startswith("LONG_LINE_") else "LONG_LINE," + kind
        for mode, flags in [
            ("ignore", ["--ignore", kind, "--fix"]),
            ("only", ["--types", selected, "--fix"]),
            ("inplace", ["--types", selected, "--fix-inplace"]),
            ("message", ["--test-only=NoSuchDiagnosticPhrase", "--fix"]),
        ]:
            yield (f"variant-{mode}-{trigger}-{kind}", [*flags, *argv], *rest)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--coverage", type=Path, default=Path("target/compat/coverage.json"))
    parser.add_argument("--record", action="store_true", help="write the map after reviewing changes")
    args = parser.parse_args()
    evidence = list(rows(json.loads(args.coverage.read_text())))
    if len(evidence) != 344 or len({e[0] for e in evidence}) != 332:
        raise ValueError("incomplete coverage evidence")
    if args.record:
        with MAP.open("w") as stream:
            stream.write("# " + PIN + "\n")
            writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
            writer.writerow(FIELDS)
            writer.writerows(evidence)
    stored = read_map()
    if [[row[k] for k in FIELDS] for row in stored] != [list(map(str, row)) for row in evidence]:
        raise SystemExit("Report-site evidence changed. Inspect it before updating sites.tsv.")
    print(f"{len(evidence)} combinations, {len(list(variants()))} filter and edit comparisons")


if __name__ == "__main__":
    main()
