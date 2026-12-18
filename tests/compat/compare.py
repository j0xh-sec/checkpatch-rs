#!/usr/bin/env python3
"""Re-run the upstream behavior probes. Python is used only as a development tool."""
import argparse
from contextlib import contextmanager
from concurrent.futures import ThreadPoolExecutor
import errno
import difflib
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

PIN = "c562ba94045a68f8f6040d86f37c1a86e956df89"
BLOBS = {
    "scripts/checkpatch.pl": "b8b64f7201915b156fde14d996cee7a2e0f88689",
    "scripts/const_structs.checkpatch": "6eb94fddc338a211a2aac9cb6e4cd9d15c4b4a6c",
    "scripts/spelling.txt": "9ec2529bc58472902c9ec9e32bc3c8071ab7d792",
    "Documentation/dev-tools/checkpatch.rst": "6139a08c34cd8d793b7080cf0bd452d54297683d",
}
PROG = "scripts/checkpatch.pl"
HIDDEN = b'''diff --git a/kernel/demo.c b/kernel/demo.c
--- a/kernel/demo.c
+++ b/kernel/demo.c
@@ -18,2 +18,6 @@ static void demo(void *p)
 {
+\tpr_info("foo"
+\t\t"bar");
+\tif (p)
+\t\tkfree(p);
 }
'''
CLEAN = b'''diff --git a/kernel/demo.c b/kernel/demo.c
--- a/kernel/demo.c
+++ b/kernel/demo.c
@@ -12,1 +12,1 @@
-return 0;
+return 1;
'''
SOURCE = b'// SPDX-License-Identifier: GPL-2.0\nint demo(void)\n{\n\treturn 1;\n}\n'
LONG = b'int ' + b'a' * 106 + b';'
BAD = CLEAN.replace(b'+return 1;', b'+return 1; \t')
FILES = {
    "demo.patch": HIDDEN, "clean.patch": CLEAN, "bad.patch": BAD,
    "empty.patch": b"", "other.txt": b"plain prose\n",
    "demo.c": SOURCE.replace(b'return 1;', b'return 1;  '),
    "long.c": SOURCE + LONG + b'\n',
    "long.patch": CLEAN.replace(b'+return 1;', b'+' + LONG),
}
SHOW = "--no-tree --show-types"
CASES = []
def add(name, args, data=b"", extra=None, git=False, env=None):
    CASES.append((name, args.split(), data, extra or {}, git, env or {}))

for key, opts in [
    ("help", "--help"), ("version", "--version"), ("list", "--list-types --color=never"),
    ("list-color", "--color=always --list-types"), ("list-verbose", "-v --list-types"),
    ("unknown-option", "--does-not-exist"), ("conflict", "--verbose --terse"),
    ("git-file-conflict", "--git --file"), ("invalid-tab", "--no-tree --tab-size=1"),
    ("invalid-color", "--color=wrong"), ("outside-tree", "clean.patch"),
    ("bad-root", "--root=. clean.patch"), ("missing-file", "--no-tree missing.patch"),
    ("missing-git", "--no-tree --git HEAD"),
]:
    add(key, opts)
for key, opts in [
    ("clean", "clean.patch"), ("empty", "empty.patch"), ("plain", "other.txt"),
    ("no-patch", "--no-patch other.txt"), ("mailback", "--mailback clean.patch"),
    ("hidden", "demo.patch"), ("hidden-fix", "--types MISSING_SPACE,NEEDLESS_IF --fix demo.patch"),
    ("hidden-inplace", "--types NEEDLESS_IF --fix-inplace demo.patch"),
    ("filter-precedence", "--ignore NEEDLESS_IF --types needless_if demo.patch"),
    ("ignore-fix", "--ignore NEEDLESS_IF,SPLIT_STRING --fix demo.patch"),
    ("test-only", "--test-only=kfree demo.patch"),
    ("terse", "--terse demo.patch"), ("emacs", "--emacs demo.patch"),
    ("showfile", "--showfile demo.patch"), ("verbose", "--verbose demo.patch demo.patch"),
    ("color", "--color=always demo.patch"), ("strict", "--strict demo.patch"),
    ("ordered", "--summary-file clean.patch demo.patch bad.patch"),
    ("early-exit", "bad.patch empty.patch demo.patch"),
    ("quiet", "-q clean.patch"), ("quiet-twice", "-q -q clean.patch"),
    ("no-summary", "--no-summary bad.patch"), ("whitespace", "bad.patch"),
    ("sidecar", "--fix bad.patch"), ("inplace", "--fix-inplace bad.patch"),
    ("no-edit", "--fix clean.patch"), ("file", "-f demo.c"),
    ("file-fix", "-f --fix demo.c"), ("long-patch", "long.patch"),
    ("long-file", "-f long.c"), ("long-strict", "--strict -f long.c"),
    ("long-net", "-f net/long.c"),
]:
    add(key, SHOW + " " + opts, extra={"net/long.c": FILES["long.c"]} if key=="long-net" else None)
for key, data in [
    ("stdin", HIDDEN), ("invalid-utf8", CLEAN.replace(b'+return 1;', b'+/* bad \xff */')),
    ("crlf", CLEAN.replace(b'\n', b'\r\n')), ("no-final-lf", CLEAN.rstrip(b'\n')),
    ("mail", b'From: J Doe <j@example.org>\nSubject: [PATCH] demo: Adjust value\n\nUpdate the return value.\n\n---\n' + CLEAN),
    ("maintainers", CLEAN.replace(b'kernel/demo.c', b'MAINTAINERS').replace(b'+return 1;', b'+M: J Doe <j@example.org>')),
    ("multi-hunk", HIDDEN + b'@@ -40,1 +44,1 @@\n-return 0;\n+return 1;  \n'),
    ("multifile", BAD + HIDDEN.replace(b'kernel/demo.c', b'net/sample.c')),
]:
    add(key, SHOW + (" --fix" if key == "multi-hunk" else "") + " -", data)
add("implicit-stdin", SHOW, BAD)
add("config-home", "--no-tree demo.patch", extra={"home/.checkpatch.conf": b"--show-types --types NEEDLESS_IF\n"})
add("config-priority", "--no-tree --show-types demo.patch",
    extra={".checkpatch.conf": b"--types MISSING_SPACE\n","cfg/.checkpatch.conf": b"--types NEEDLESS_IF\n"},
    env={"CHECKPATCH_CONFIG_DIR":"cfg"})
add("config-fallback", "--no-tree clean.patch", env={"CHECKPATCH_CONFIG_DIR":"absent"})
add("codespell", SHOW + " --codespell --codespellfile=dict.txt -",
    CLEAN.replace(b'+return 1;', b'+/* mispelldword */'), {"dict.txt":b"mispelldword->misspelled\n"})
for key, opts in [("git-one","--git HEAD"), ("git-range","--git HEAD~2..HEAD"),
                  ("git-count","-g HEAD-2"), ("tracked","tracked.c")]:
    add(key, SHOW + " " + opts, git=True)

def verify(root):
    for rel, expected in BLOBS.items():
        blob = (root/rel).read_bytes()
        actual = hashlib.sha1(b"blob %d\0" % len(blob) + blob).hexdigest()
        if actual != expected:
            raise SystemExit(f"Wrong blob for {rel}. Use torvalds/linux {PIN}.")

def seed_git(d, env, tracked=()):
    def git(*args):
        subprocess.run(["git",*args], cwd=d, env=env, check=True,
                       stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=10)
    git("init", "-q", "--initial-branch=main", "--object-format=sha1")
    for i in range(3):
        (d/"tracked.c").write_bytes(SOURCE.replace(b"return 1;", b"return %d;  " % i))
        git("add","tracked.c", *tracked)
        git("commit","-q","-s","-m",f"demo: Return {i}", "-m",f"Set the return value to {i}.")

UNREADABLE = b"\0unreadable\0"


def contents(path):
    try:
        return path.read_bytes()
    except PermissionError:
        # Fixtures may deny read access. Compare such a file by its mode.
        return UNREADABLE


def files(d):
    return {str(p.relative_to(d)): (contents(p), p.stat().st_mode & 0o7777)
            for p in d.rglob("*") if ".git" not in p.relative_to(d).parts and p.is_file()}

@contextmanager
def sandbox(parent):
    if parent is None:
        with tempfile.TemporaryDirectory(prefix="checkpatch-") as tmp:
            yield Path(tmp)
        return
    # The same pathname is needed for absolute diagnostics in both runs.
    child = Path(parent) / "work"
    child.mkdir()
    try:
        yield child
    finally:
        shutil.rmtree(child)


def terminal_process(argv, stdin, env, cwd):
    master, slave = os.openpty()
    def reader():
        data = bytearray()
        while True:
            try:
                block = os.read(master, 65536)
            except OSError as exc:
                if exc.errno == errno.EIO:
                    break
                raise
            if not block:
                break
            data.extend(block)
        return bytes(data)
    try:
        with ThreadPoolExecutor(max_workers=1) as pool:
            output = pool.submit(reader)
            try:
                proc = subprocess.run(argv, input=stdin, stdout=slave, stderr=subprocess.PIPE,
                                      env=env, cwd=cwd, timeout=20)
            finally:
                os.close(slave)
            proc.stdout = output.result(timeout=20)
            return proc
    finally:
        os.close(master)


def run(root, candidate, case, *, parent=None):
    name, args, stdin, extra, git, overrides, *settings = case
    opts = settings[0] if settings else {}
    with sandbox(parent) as d:
        env = dict(PATH=os.environ["PATH"], HOME=str(d/"home"), LC_ALL="C", TZ="UTC",
                   GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null",
                   PERL_HASH_SEED="0", PERL_PERTURB_KEYS="0")
        env.update(overrides)
        # A None override removes the variable, as in a minimal service environment.
        env = {k: v for k, v in env.items() if v is not None}
        for role in ("AUTHOR", "COMMITTER"):
            env["GIT_"+role+"_NAME"]="J Doe"
            env["GIT_"+role+"_EMAIL"]="j@example.org"
            env["GIT_"+role+"_DATE"]="2024-01-01T00:00:00+00:00"
        (d/"home").mkdir()
        for f in BLOBS:
            (d/f).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(candidate if candidate and f==PROG else root/f,d/f)
        (d/PROG).chmod(0o755)
        for rel, data in {**FILES, **extra}.items():
            if Path(rel).is_absolute() or ".." in Path(rel).parts:
                raise ValueError(f"unsafe fixture name {rel!r}")
            path = d / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            if data is None:
                path.unlink(missing_ok=True)
                continue
            data, mode = data if isinstance(data, tuple) else (data, 0o644)
            if data is None:
                path.mkdir()
            else:
                path.write_bytes(data)
            path.chmod(mode)
            os.utime(path, (1704067200, 1704067200))
        if git:
            seed_git(d, env, opts.get("tracked", ()))
        program = opts.get("program", PROG)
        if program != PROG:
            if not re.fullmatch(r"scripts/[\w.-]+", program):
                raise ValueError("invalid checker installation name")
            (d/PROG).rename(d/program)
        before=files(d)
        if opts.get("tty"):
            proc = terminal_process([program, *args], stdin, env, d)
        else:
            proc=subprocess.run([program,*args], input=stdin, capture_output=True, env=env, cwd=d, timeout=opts.get("timeout", 20))
        after=files(d)
        delta={p:after.get(p) for p in sorted(before.keys() | after.keys()) if before.get(p)!=after.get(p)}
        return proc.returncode, proc.stdout, proc.stderr, delta

def fingerprint(result):
    code, out, err, delta = result
    sha=lambda data: hashlib.sha256(data).hexdigest()
    return dict(exit=code, stdout_sha256=sha(out), stderr_sha256=sha(err),
                types_seen=[m.decode() for m in re.findall(rb"^(?:ERROR|WARNING|CHECK):([A-Z0-9_]+):",out,re.M)],
                changed={p: None if f is None else dict(sha256=sha(f[0]),mode=oct(f[1])) for p,f in delta.items()})

def show_diff(case, expected, actual):
    print("FAIL",case)
    if expected[0]!=actual[0]:
        print("  exit", expected[0], "vs", actual[0])
    for stream, a, b in zip(("stdout","stderr"),expected[1:3],actual[1:3]):
        if a==b:
            continue
        aa, bb = ([repr(x) for x in s.splitlines(True)] for s in (a,b))
        print("\n".join(difflib.unified_diff(aa,bb,"reference/"+stream,"other/"+stream,lineterm=""))[:2800])
    if expected[3]!=actual[3]:
        print("  file differences",fingerprint(expected)["changed"],fingerprint(actual)["changed"])

def main():
    pa=argparse.ArgumentParser(description=__doc__)
    pa.add_argument("--linux", required=True,type=Path,help="Linux tree or export with the four pinned files")
    pa.add_argument("--candidate", type=Path,help="Rust binary to compare. Default reruns Perl to test stability.")
    pa.add_argument("--case",action="append",choices=[c[0] for c in CASES],help="select one or more cases")
    pa.add_argument("--record",type=Path,help="write local reference fingerprints as JSON")
    args=pa.parse_args()
    verify(args.linux)
    results={}
    failed=[]
    for case in CASES:
        key=case[0]
        if args.case and key not in args.case:
            continue
        ref=run(args.linux,None,case)
        if key=="hidden" and not all(b"WARNING:"+k+b":" in ref[1] for k in (b"MISSING_SPACE", b"NEEDLESS_IF")):
            raise SystemExit("Unexpected reference output from hidden diagnostic probe.")
        if key=="list" and len(re.findall(rb"^\d+\t",ref[1],re.M))!=232:
            raise SystemExit("Unexpected reference list count.")
        if key=="hidden-fix" and b"@@ -18,2 +18,5 @@" not in ref[3].get("demo.patch.EXPERIMENTAL-checkpatch-fixes",(b"",))[0]:
            raise SystemExit("Reference hunk edit did not match.")
        other=run(args.linux,args.candidate,case)
        results[key]=dict(argv=case[1],**fingerprint(ref))
        if ref!=other:
            failed.append(key)
            show_diff(key,ref,other)
    if args.record:
        args.record.write_text(json.dumps(dict(commit=PIN,reference=results),indent=2)+"\n")
    mode="candidate comparison" if args.candidate else "Perl repeatability only"
    print(f"{len(results)-len(failed)}/{len(results)} matched ({mode})")
    return int(bool(failed))

if __name__=="__main__":
    sys.exit(main())
