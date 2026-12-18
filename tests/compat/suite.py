#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Run isolated live differential tests. Preserve the first failing bytes on disk."""
from argparse import ArgumentParser
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory

from cases import all_cases
from compare import fingerprint, run, show_diff, verify


def save_result(directory, result):
    directory.mkdir(parents=True, exist_ok=True)
    (directory / "stdout").write_bytes(result[1])
    (directory / "stderr").write_bytes(result[2])
    (directory / "result.json").write_text(json.dumps(fingerprint(result), indent=2) + "\n")
    for path, change in result[3].items():
        if change is not None:
            output = directory / "changed" / path
            output.parent.mkdir(parents=True, exist_ok=True)
            output.write_bytes(change[0])


def file_cases(root, verify_samples=False):
    from corpus import file_manifest, verify_file
    expected = file_manifest().copy() if verify_samples else None
    for file in sorted(root.rglob("*")):
        name = file.relative_to(root).as_posix()
        if not file.is_file() or file.is_symlink() or any(part.startswith(".") for part in Path(name).parts):
            continue
        if not re.fullmatch(r"[\w+./-]+", name) or name.startswith("-"):
            raise ValueError(f"unexpected sample path {name!r}")
        data = file.read_bytes()
        if expected is not None:
            verify_file(name, data, expected.pop(name))
        for mode, options in [("file", []), ("strict", ["--strict", "--fix"])]:
            # Whole large files take Perl tens of seconds on slow CI runners.
            yield ("real-" + mode + "-" + name.replace("/", "-"),
                   ["--no-tree", "--show-types", "-f", *options, name],
                   b"", {name: data}, False, {}, {"timeout": 600})
    if expected:
        raise ValueError(f"{len(expected)} samples missing in {root}")


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--linux", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--artifacts", type=Path, default=Path("target/compat"))
    profile = parser.add_mutually_exclusive_group()
    profile.add_argument("--variants", action="store_true", help="test filters and edits by report site")
    profile.add_argument("--samples", type=Path, help="compare each file in a trusted Linux source export")
    profile.add_argument("--history", choices=["development", "qualification"])
    profile.add_argument("--generated", type=int, help="deterministically generate this many probes")
    parser.add_argument("--verify-samples", action="store_true", help="check the full pinned sample manifest")
    parser.add_argument("--history-cache", type=Path, help="replay frozen API hunks instead of git format-patch")
    parser.add_argument("--match", default=".", help="select case names by regular expression")
    parser.add_argument("--skip", action="append", default=[], metavar="NAME",
                        help="exclude one case by exact name, for documented reference-environment differences")
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--brief", action="store_true")
    args = parser.parse_args()
    verify(args.linux)
    if args.verify_samples and not args.samples:
        parser.error("--verify-samples requires --samples")
    if args.generated is not None:
        from generated import generated
        source = generated(args.generated)
    elif args.history:
        from corpus import history_cases
        source = history_cases(args.history, args.history_cache, args.linux)
    elif args.variants:
        from sites import variants
        source = variants()
    else:
        source = file_cases(args.samples, args.verify_samples) if args.samples else all_cases()
    cases = [case for case in source if re.search(args.match, case[0])]
    unknown = set(args.skip) - {case[0] for case in cases}
    if unknown:
        parser.error(f"--skip names no selected case: {sorted(unknown)}")
    if args.skip:
        cases = [case for case in cases if case[0] not in args.skip]
        print(f"skipped {len(args.skip)}: {' '.join(sorted(args.skip))}")
    if not cases or len(set(c[0] for c in cases)) != len(cases):
        parser.error("case selection is empty or has duplicate names")

    def test(case):
        try:
            with TemporaryDirectory(prefix="checkpatch-compare-") as work:
                expected = run(args.linux, None, case, parent=work)
                actual = run(args.linux, args.candidate, case, parent=work)
        except (OSError, subprocess.SubprocessError) as e:
            return str(e)
        return expected, actual

    failed = []
    results = {}
    args.artifacts.mkdir(parents=True, exist_ok=True)
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        for case, result in zip(cases, pool.map(test, cases)):
            name = case[0]
            if isinstance(result, str):
                print("ERROR", name, result)
                failed.append(name)
                continue
            expected, actual = result
            passed = expected == actual and actual[0] >= 0 and b"panicked at" not in actual[2]
            results[name] = {"argv": case[1], "passed": passed, "reference": fingerprint(expected)}
            if not passed:
                failed.append(name)
                if args.brief:
                    print("FAIL", name)
                else:
                    show_diff(name, expected, actual)
                path = args.artifacts / name
                save_result(path / "reference", expected)
                save_result(path / "rust", actual)
                (path / "stdin").write_bytes(case[2])
                (path / "invocation.json").write_text(json.dumps({"argv": case[1], "env": case[5]}, indent=2) + "\n")
    (args.artifacts / "results.json").write_text(json.dumps(results, indent=2) + "\n")
    print(f"{len(cases) - len(failed)}/{len(cases)} matched")
    return int(bool(failed))


if __name__ == "__main__":
    sys.exit(main())
