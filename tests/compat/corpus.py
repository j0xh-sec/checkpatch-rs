#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Freeze or replay a disjoint development and qualification corpus of Linux commits."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import time

from compare import PIN, SHOW

HERE = Path(__file__).resolve().parent
HISTORY = HERE / "linux-history.tsv"
SAMPLES = HERE / "linux-files.json"


def git(checkout, *args, attempts=4):
    """A partial clone fetches file contents on demand. That can be slow and
    can fail on a network error, so retry before giving up."""
    for attempt in range(attempts):
        try:
            return subprocess.run(["git", "-C", checkout, *args], stdout=subprocess.PIPE,
                                  check=True, timeout=600).stdout
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
            if attempt == attempts - 1:
                raise
            time.sleep(5 * (attempt + 1))


def file_manifest():
    data = json.loads(SAMPLES.read_text())
    if data["commit"] != PIN or len(data["blobs"]) < 100:
        raise ValueError("wrong Linux file pin or insufficient samples")
    return data["blobs"]


def verify_file(name, data, expected):
    digest = hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()
    if digest != expected:
        raise ValueError(f"unexpected contents for {name} at {PIN}")


def export(checkout, dest):
    for name, expected in file_manifest().items():
        file = dest / name
        blob = git(checkout, "show", f"{PIN}:{name}")
        verify_file(name, blob, expected)
        file.parent.mkdir(parents=True, exist_ok=True)
        if file.exists():
            verify_file(name, file.read_bytes(), expected)
        else:
            with file.open("xb") as out:
                out.write(blob)


def from_api(cache, sha):
    """Mail envelope for the commit message and per-file GitHub unified hunks.

    The cache contains public commit records with sha, message and files
    (filename and patch). No guessed author, timestamps, modes or index lines.
    """
    row = json.loads((cache / f"{sha}.json").read_text())
    if row["sha"] != sha or not row["files"]:
        raise ValueError("invalid history record")
    subject, _, log = row["message"].partition("\n")
    if subject.startswith("Merge "):
        raise ValueError(f"unexpected merge {sha}")
    text = f"Subject: [PATCH] {subject}\n\n{log.strip()}\n---\n"
    for change in row["files"]:
        name = change["filename"]
        if not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.+/-]*", name) or ".." in name:
            raise ValueError("unexpected path in exported patch")
        hunks = change["patch"]
        if not hunks.startswith("@@ "):
            raise ValueError("missing unified diff")
        text += f"diff --git a/{name} b/{name}\n--- a/{name}\n+++ b/{name}\n{hunks}"
        if not text.endswith("\n"):
            text += "\n"
    return text.encode()


def freeze(cache):
    rows = []
    seen = set()
    for file in sorted(cache.glob("*.json")):
        sha = file.stem
        if not re.fullmatch("[0-9a-f]{40}", sha):
            raise ValueError(f"unexpected commit {sha}")
        data = from_api(cache, sha)
        digest = hashlib.sha256(data).hexdigest()
        if digest in seen:
            raise ValueError(f"duplicate patch {sha}")
        seen.add(digest)
        rows.append((sha, digest))
    if len(rows) < 1000:
        raise ValueError(f"only {len(rows)} distinct patches")
    with HISTORY.open("x") as out:
        out.write("split\tcommit\tapi_patch_sha256\n")
        for i, (sha, digest) in enumerate(rows):
            split = "qualification" if i % 5 == 0 else "development"
            out.write(f"{split}\t{sha}\t{digest}\n")


def manifest(split):
    rows = [line.split("\t") for line in HISTORY.read_text().splitlines()[1:]]
    if (len({r[1] for r in rows}) != len(rows) or len({r[2] for r in rows}) != len(rows)
            or sum(r[0] == "development" for r in rows) < 800
            or sum(r[0] == "qualification" for r in rows) < 200):
        raise ValueError("duplicate or incomplete history manifest")
    for subset, sha, expected in rows:
        if not re.fullmatch("[a-f0-9]{40}", sha):
            raise ValueError("bad commit ID")
        if subset == split:
            yield sha, expected


def history_cases(split, cache, checkout):
    for sha, expected in manifest(split):
        if cache:
            data = from_api(cache, sha)
            if hashlib.sha256(data).hexdigest() != expected:
                raise ValueError(f"changed API patch {sha}")
        else:
            parents = git(checkout, "rev-list", "-n1", "--parents", sha).split()
            if len(parents) != 2 or parents[0].decode() != sha:
                raise ValueError(f"{sha} must be a non-merge commit with its parent available")
            data = git(checkout, "format-patch", "-M", "--stdout", "-1", sha)
        for mode, options in [("normal", []), ("strict", ["--strict", "--fix"])]:
            yield (f"history-{mode}-{sha}", [*SHOW.split(), *options, "-"], data, {}, False, {},
                   {"timeout": 300})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--freeze", type=Path, help="create a new manifest from cached GitHub data")
    group.add_argument("--checkout", type=Path, help="export pinned samples from a local Linux checkout")
    parser.add_argument("--dest", type=Path, default=Path("target/samples"))
    args = parser.parse_args()
    if args.freeze:
        freeze(args.freeze)
    else:
        export(args.checkout, args.dest)


if __name__ == "__main__":
    main()
