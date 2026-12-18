#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Compare end-to-end wall time and peak memory of the pinned Perl checker and
a Rust candidate. Both run from identical isolated exports with the same
arguments, inputs and environment. Outputs are compared before timing."""
from argparse import ArgumentParser
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import sys
from tempfile import TemporaryDirectory
import time

from compare import BLOBS, HIDDEN, PIN, PROG, verify

ENV = dict(PATH=os.environ["PATH"], LC_ALL="C", TZ="UTC",
           PERL_HASH_SEED="0", PERL_PERTURB_KEYS="0")


def new_file_patch(name, data):
    lines = data.splitlines(keepends=True)
    head = f"diff --git a/{name} b/{name}\nnew file mode 100644\n--- /dev/null\n+++ b/{name}\n"
    body = b"".join(b"+" + line for line in lines)
    return head.encode() + f"@@ -0,0 +1,{len(lines)} @@\n".encode() + body


def workloads(samples):
    big = sorted((p for p in samples.rglob("*.[ch]") if p.is_file()),
                 key=lambda p: p.stat().st_size)
    if len(big) < 2:
        raise SystemExit(f"need the pinned C samples under {samples}")
    largest, second = big[-1], big[-2]
    rel = lambda p: p.relative_to(samples).as_posix()
    every = [rel(p) for p in sorted(samples.rglob("*")) if p.is_file()]
    return [
        ("short patch on stdin", ["--no-tree", "-"], HIDDEN),
        (f"large new-file patch ({rel(largest)})", ["--no-tree", "-"],
         new_file_patch(rel(largest), largest.read_bytes())),
        (f"whole file ({rel(largest)})", ["--no-tree", "-f", rel(largest)], b""),
        (f"whole file, --strict ({rel(largest)})", ["--no-tree", "--strict", "-f", rel(largest)], b""),
        (f"whole file, --strict --fix ({rel(second)})",
         ["--no-tree", "--strict", "--fix", "-f", rel(second)], b""),
        (f"{len(every)} files in one run", ["--no-tree", "-q", "-f", *every], b""),
    ]


def install(work, linux, program, samples):
    for rel in BLOBS:
        (work / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(program if program and rel == PROG else linux / rel, work / rel)
    (work / PROG).chmod(0o755)
    shutil.copytree(samples, work, dirs_exist_ok=True)


# A child forked from Python inherits Python's resident size in ru_maxrss
# (the pre-exec image is counted). This helper forks from its own small
# image, so wait4 reports the checker's true peak.
MAXRSS_C = r"""
#include <stdio.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>
int main(int argc, char **argv) {
    if (argc < 3) return 125;
    pid_t pid = fork();
    if (pid < 0) return 126;
    if (pid == 0) { execvp(argv[2], argv + 2); _exit(127); }
    int status; struct rusage usage;
    if (wait4(pid, &status, 0, &usage) < 0) return 126;
    FILE *out = fopen(argv[1], "w");
    if (!out) return 126;
    fprintf(out, "%ld\n", usage.ru_maxrss);
    fclose(out);
    return WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
}
"""


def build_helper(tmp):
    compiler = shutil.which("cc")
    if not compiler:
        return None
    source, binary = Path(tmp, "maxrss.c"), Path(tmp, "maxrss")
    source.write_text(MAXRSS_C)
    subprocess.run([compiler, "-O2", "-o", str(binary), str(source)], check=True)
    return binary


def peak_rss(work, argv, data, helper):
    """Peak resident KiB of one run, or None without a C compiler."""
    if helper is None:
        return None
    for sidecar in work.rglob("*.EXPERIMENTAL-checkpatch-fixes"):
        sidecar.unlink()
    report = work.parent / "maxrss.out"
    proc = subprocess.run([str(helper), str(report), PROG, *argv], cwd=work, env=ENV,
                          input=data, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if proc.returncode in (125, 126, 127):
        raise SystemExit(f"peak memory helper failed to run {PROG} ({proc.returncode})")
    return int(report.read_text())


def run_series(work, argv, data, runs):
    times, results = [], set()
    for _ in range(runs):
        for sidecar in work.rglob("*.EXPERIMENTAL-checkpatch-fixes"):
            sidecar.unlink()
        start = time.perf_counter()
        proc = subprocess.Popen([PROG, *argv], cwd=work, env=ENV, stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        out, err = proc.communicate(data)
        times.append(time.perf_counter() - start)
        results.add((proc.returncode, out, err))
    if len(results) != 1:
        raise SystemExit("nondeterministic output across repeated runs")
    return times, results.pop()


def summary(times, peak):
    ordered = sorted(times)
    p95 = ordered[min(len(ordered) - 1, round(0.95 * (len(ordered) - 1)))]
    return {"median_ms": round(statistics.median(times) * 1000, 2),
            "p95_ms": round(p95 * 1000, 2), "peak_rss_kib": peak, "runs": len(times)}


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--linux", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--samples", type=Path, required=True)
    parser.add_argument("--runs", type=int, default=15)
    parser.add_argument("--output", type=Path, default=Path("target/bench.json"))
    args = parser.parse_args()
    verify(args.linux)
    report = {"pin": PIN, "host": {"machine": platform.machine(), "system": platform.release(),
                                   "cpu": _cpu()}, "workloads": []}
    with TemporaryDirectory(prefix="checkpatch-bench-") as tmp:
        perl, rust = Path(tmp, "perl"), Path(tmp, "rust")
        install(perl, args.linux, None, args.samples)
        install(rust, args.linux, args.candidate.resolve(), args.samples)
        helper = build_helper(tmp)
        for label, argv, data in workloads(args.samples):
            # One warm-up each, which must already agree byte for byte.
            _, expected = run_series(perl, argv, data, 1)
            _, actual = run_series(rust, argv, data, 1)
            if expected != actual:
                raise SystemExit(f"outputs differ for {label}; refusing to benchmark")
            perl_t, _ = run_series(perl, argv, data, args.runs)
            rust_t, _ = run_series(rust, argv, data, args.runs)
            perl_m = peak_rss(perl, argv, data, helper)
            rust_m = peak_rss(rust, argv, data, helper)
            row = {"workload": label, "argv": argv, "stdin_bytes": len(data),
                   "perl": summary(perl_t, perl_m), "rust": summary(rust_t, rust_m)}
            row["speedup_median"] = round(row["perl"]["median_ms"] / row["rust"]["median_ms"], 2)
            report["workloads"].append(row)
            print(f"{label:55} perl {row['perl']['median_ms']:9.1f} ms  "
                  f"rust {row['rust']['median_ms']:8.1f} ms  x{row['speedup_median']:<6} "
                  f"rss {row['perl']['peak_rss_kib']}/{row['rust']['peak_rss_kib']} KiB",
                  flush=True)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2) + "\n")
    return 0


def _cpu():
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                return line.split(":", 1)[1].strip()
    except OSError:
        pass
    return platform.processor()


if __name__ == "__main__":
    sys.exit(main())
