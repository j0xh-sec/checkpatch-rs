#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Compare the pinned Perl checker and a Rust candidate inside a full Linux
checkout at the pinned commit, with tree checks enabled.

Both programs run as scripts/checkpatch.pl from the tree root, one phase after
the other, so paths, helpers (get_maintainer.pl, spdxcheck.py, git) and the
CamelCase cache behave identically. The checkout must be clean. The reference
script is restored from Git afterwards and the tree is verified unchanged."""
from argparse import ArgumentParser
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import BLOBS, PIN, PROG, fingerprint, show_diff

CACHE_GLOB = ".checkpatch-camelcase.*"
TIMEOUT = 600


def git(tree, *args, data=None):
    return subprocess.run(["git", "-C", str(tree), *args], input=data, check=True,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=300).stdout


def blob_id(data):
    return hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()


def check_tree(tree):
    if git(tree, "rev-parse", "HEAD").decode().strip() != PIN:
        raise SystemExit(f"{tree} must be checked out at {PIN}")
    for rel, expected in BLOBS.items():
        if blob_id((tree / rel).read_bytes()) != expected:
            raise SystemExit(f"{rel} differs from the pinned blob")
    status = git(tree, "status", "--porcelain", "--untracked-files=all")
    if status:
        raise SystemExit(f"{tree} has local changes:\n{status.decode()[:2000]}")


def commits(tree, count):
    out = git(tree, "rev-list", "--no-merges", f"-n{count}", PIN).decode().split()
    if len(out) < count:
        raise SystemExit("not enough history; fetch more commits")
    return out


def ranges(tree, count):
    """Consecutive first-parent ranges, some of which cross merges."""
    first = git(tree, "rev-list", "--first-parent", f"-n{count * 12}", PIN).decode().split()
    result = []
    for i in range(count):
        tip = first[i * 11]
        span = 2 + i % 7
        result.append(f"{first[i * 11 + span]}..{tip}")
    return result


def files(tree):
    """A fixed spread of tracked file types with tree-dependent rules."""
    wanted = [
        "kernel/fork.c", "kernel/sched/core.c", "mm/slub.c", "net/core/sock.c",
        "drivers/net/ethernet/intel/e1000/e1000_main.c", "drivers/staging/greybus/loopback.c",
        "fs/ext4/super.c", "include/linux/sched.h", "include/linux/list.h",
        "include/uapi/linux/bpf.h", "arch/x86/kernel/cpu/common.c",
        "arch/arm64/boot/dts/arm/juno.dts", "init/Kconfig", "drivers/net/Kconfig",
        "lib/Makefile", "Documentation/process/submitting-patches.rst",
        "rust/kernel/lib.rs", "scripts/Makefile.build", "tools/lib/bpf/libbpf.c",
        "drivers/gpu/drm/drm_atomic.c", "sound/core/pcm_native.c",
        "Documentation/devicetree/bindings/net/ethernet-controller.yaml",
        "security/selinux/hooks.c", "block/blk-core.c", "crypto/aes_generic.c",
    ]
    present = [f for f in wanted if (tree / f).is_file()]
    if len(present) < 20:
        raise SystemExit("expected sample files are missing from the tree")
    return present


def cases(tree, args):
    shas = commits(tree, args.commits)
    # Seeds the CamelCase cache from include/ on the first (cold) run.
    camel = (b"diff --git a/kernel/fork.c b/kernel/fork.c\n--- a/kernel/fork.c\n+++ b/kernel/fork.c\n"
             b"@@ -100,3 +100,4 @@\n int x;\n+int NewCamelThing = PageReserved;\n int y;\n int z;\n")
    out = [("camelcase-cold", ["--strict", "--show-types", "-"], camel)]
    for i, sha in enumerate(shas):
        patch = git(tree, "format-patch", "-M", "--stdout", "-1", sha)
        out.append((f"stdin-{sha[:12]}", ["--show-types", "-"], patch))
        if i % 3 == 0:
            out.append((f"strict-{sha[:12]}", ["--strict", "--show-types", "-"], patch))
    for sha in shas[:args.singles]:
        out.append((f"git-{sha[:12]}", ["--show-types", "-g", sha], b""))
    for rng in ranges(tree, args.ranges):
        out.append((f"range-{rng.replace('..', '-')[:25]}", ["--show-types", "-g", rng], b""))
    out.append(("range-count", ["--show-types", "-g", f"{shas[0]}-4"], b""))
    out.append(("range-three-dot", ["--show-types", "--git", f"{shas[0]}~6...{shas[0]}"], b""))
    out.append(("range-summary", ["-q", "--summary-file", "-g", f"{shas[0]}~10..{shas[0]}"], b""))
    for path in files(tree):
        name = path.replace("/", "-")
        out.append((f"file-{name}", ["--show-types", "-f", path], b""))
        out.append((f"tracked-{name}", ["--show-types", "--terse", path], b""))
    for path in files(tree)[:8]:
        out.append((f"file-strict-{path.replace('/', '-')}", ["--strict", "--show-types", "-f", path], b""))
    return out


def environment(home):
    return dict(PATH=os.environ["PATH"], HOME=str(home), LC_ALL="C", TZ="UTC",
                GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null",
                PERL_HASH_SEED="0", PERL_PERTURB_KEYS="0")


def execute(tree, env, case, timeout=TIMEOUT):
    name, argv, data = case
    try:
        proc = subprocess.run([PROG, *argv], cwd=tree, env=env, input=data,
                              capture_output=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return (-1, b"", b"timeout")
    return (proc.returncode, proc.stdout, proc.stderr)


def caches(tree):
    return {p.name: p.read_bytes() for p in tree.glob(CACHE_GLOB)}


def canonical(cache):
    """Upstream writes sort { lc($a) cmp lc($b) } keys %camelcase. Perl's
    sort is stable, so words equal under lc() keep the per-process hash
    order, which varies with PERL_HASH_SEED. Compare those ties unordered and
    everything else exactly, including the file name and the order of groups."""
    import itertools
    result = {}
    for name, data in cache.items():
        lines = data.split(b"\n")
        result[name] = [sorted(group) for _, group in itertools.groupby(lines, key=bytes.lower)]
    return result


def clear_caches(tree):
    for p in tree.glob(CACHE_GLOB):
        p.unlink()


def phase(tree, env, all_cases, jobs, timeout=TIMEOUT):
    """Cold-cache case first and alone, then the rest against the warm cache."""
    clear_caches(tree)
    results = {all_cases[0][0]: execute(tree, env, all_cases[0], timeout)}
    cold = caches(tree)
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        for case, result in zip(all_cases[1:], pool.map(lambda c: execute(tree, env, c, timeout), all_cases[1:])):
            results[case[0]] = result
    warm = caches(tree)
    clear_caches(tree)
    return results, cold, warm


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--tree", type=Path, required=True, help="clean Linux checkout at the pin")
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--artifacts", type=Path, default=Path("target/tree"))
    parser.add_argument("--commits", type=int, default=150)
    parser.add_argument("--singles", type=int, default=30)
    parser.add_argument("--ranges", type=int, default=20)
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--timeout", type=int, default=TIMEOUT,
                        help="seconds per run; slow runners need more for long Git ranges")
    args = parser.parse_args()
    tree = args.tree.resolve()
    candidate = args.candidate.resolve()
    clear_caches(tree)
    check_tree(tree)
    all_cases = cases(tree, args)
    if len({c[0] for c in all_cases}) != len(all_cases):
        raise SystemExit("duplicate case names")
    print(f"{len(all_cases)} cases", flush=True)
    script = tree / PROG
    with TemporaryDirectory(prefix="checkpatch-tree-") as tmp:
        home = Path(tmp, "home")
        home.mkdir()
        env = environment(home)
        expected, cold_ref, warm_ref = phase(tree, env, all_cases, args.jobs, args.timeout)
        try:
            shutil.copyfile(candidate, script)
            script.chmod(0o755)
            actual, cold_rust, warm_rust = phase(tree, env, all_cases, args.jobs, args.timeout)
        finally:
            git(tree, "checkout", "--", PROG)
        check_tree(tree)
    failed = []
    results = {}
    args.artifacts.mkdir(parents=True, exist_ok=True)
    for name, argv, data in all_cases:
        a, b = expected[name], actual[name]
        passed = a == b and a[0] >= 0 and b"panicked at" not in b[2]
        results[name] = {"argv": argv, "passed": passed,
                         "reference": fingerprint((*a, {}))}
        if not passed:
            failed.append(name)
            show_diff(name, (*a, {}), (*b, {}))
            path = args.artifacts / name
            for role, r in (("reference", a), ("rust", b)):
                (path / role).mkdir(parents=True, exist_ok=True)
                (path / role / "stdout").write_bytes(r[1])
                (path / role / "stderr").write_bytes(r[2])
                (path / role / "exit").write_text(f"{r[0]}\n")
            (path / "stdin").write_bytes(data)
            (path / "argv.json").write_text(json.dumps(argv) + "\n")
    for label, ref, rust in (("cold cache", cold_ref, cold_rust), ("warm cache", warm_ref, warm_rust)):
        if canonical(ref) != canonical(rust):
            failed.append(label)
            print("FAIL", label, sorted(ref), sorted(rust))
            for role, cache in (("reference", ref), ("rust", rust)):
                for name, data in cache.items():
                    out = args.artifacts / label.replace(" ", "-") / role / name
                    out.parent.mkdir(parents=True, exist_ok=True)
                    out.write_bytes(data)
    if not cold_ref:
        print("NOTE: the first case did not create a CamelCase cache")
    (args.artifacts / "results.json").write_text(json.dumps(results, indent=2) + "\n")
    total = len(all_cases) + 2
    print(f"{total - len(failed)}/{total} matched")
    return int(bool(failed))


if __name__ == "__main__":
    sys.exit(main())
