# checkpatch-rs

[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange?logo=rust)](Cargo.toml)
[![checkpatch.pl v0.32](https://img.shields.io/badge/checkpatch.pl-v0.32-informational?logo=linux&logoColor=white)](https://github.com/torvalds/linux/blob/c562ba94045a68f8f6040d86f37c1a86e956df89/scripts/checkpatch.pl)
[![Crate dependencies: 0](https://img.shields.io/badge/crate%20dependencies-0-brightgreen)](Cargo.toml)

A native Rust implementation of the Linux kernel's `scripts/checkpatch.pl`.
It aims to be a drop-in replacement: for the same invocation it produces the
same reports, standard error, exit status and file edits as the Perl script
at one pinned Linux revision.

| Reference | Value |
| --- | --- |
| Linux commit | `c562ba94045a68f8f6040d86f37c1a86e956df89` |
| `checkpatch.pl` version | 0.32 (blob `b8b64f72`) |
| Resource blobs | See [`upstream.lock`](upstream.lock) |

This is an independent port. It is not affiliated with the Linux kernel
project. See [NOTICE](NOTICE) for attribution.

## Install

Requirements: a Unix-like system, Rust 1.88 or newer, and the PCRE2 8-bit
library (`libpcre2-dev` on Debian and Ubuntu, `pcre2` on Arch and Fedora).
There are no Rust crate dependencies.

```sh
cargo install --locked --git https://github.com/j0xh-sec/checkpatch-rs
# or, from a checkout
cargo build --release --locked   # target/release/checkpatch-rs
```

## Usage

The command line is upstream's. `checkpatch-rs --help` prints the upstream
usage text.

```sh
# Outside a kernel tree, using the bundled resources
checkpatch-rs --no-tree 0001-example.patch
git format-patch -1 --stdout | checkpatch-rs --no-tree -
checkpatch-rs --no-tree --strict -f drivers/foo/bar.c

# Inside a kernel tree, with tree checks enabled
cd linux && checkpatch-rs -g HEAD~3..HEAD
```

### Resources and tree detection

* When the executable's directory is not named `scripts`, it uses the copies
  of `spelling.txt`, `const_structs.checkpatch` and the `checkpatch.rst`
  explanations from the pinned commit that are compiled into the binary.
* When installed as `<tree>/scripts/<name>`, it reads those files from the
  tree like upstream does, including upstream's warnings when they are
  missing. Installing the binary as `scripts/checkpatch.pl` in a tree gives
  the exact upstream invocation, including the program name in messages.
* The kernel root is found as upstream finds it: `--root`, the working
  directory, or the parent of the executable's `scripts/` directory.

### External programs

The checker itself is native, and it never runs `checkpatch.pl`. It calls
other programs where upstream does and under the same conditions, always with
explicit argument lists rather than a shell. The one addition is `date`:

| Program | When |
| --- | --- |
| `git` | `--git`, tracked-file detection, commit ID lookups, CamelCase cache key |
| `diff` | `--file` mode (`diff -u /dev/null FILE`) |
| `perl` + `scripts/get_maintainer.pl` | tree mode, to check for obsolete files |
| `python3` + `scripts/spdxcheck.py` | tree mode inside a Git checkout, SPDX validation |
| `python3` + `codespell_lib` | `--codespell` or `--help` without a dictionary at the default path |
| `grep` | tree mode, `asm/` include checks |
| `date` | tree mode outside Git, to format the CamelCase cache date in local time (upstream uses Perl's `strftime`) |

## Compatibility

### What was compared

Every comparison runs the unmodified pinned `checkpatch.pl` and this binary
under the same name, in identical isolated directories with a fixed
environment. They compare stdout and stderr bytes separately, the exit
status, and every created, changed or removed file with its mode. Nothing is
normalized, except for the single upstream nondeterminism described below.

| Suite | What it covers | Result |
| --- | --- | --- |
| Base | CLI options and aliases, config files, environment, terminals, Git inputs, tree fixtures, resources, every rule, ordered edits | 805/805 |
| Report sites | Independent trace of the reference: every reporting call and severity reached by a passing case | 229/229 names, 332/332 sites, 344/344 site and severity combinations |
| Filters and edits | `--types`, `--ignore` and `--fix` variants per report site | 1228/1228 |
| Generated edge cases | Malformed hunks, truncated mail, line boundaries, arbitrary bytes, nested macros | 1000/1000 |
| Linux source files | 113 pinned files, plain and `--strict --fix` | 226/226 |
| Linux history, development | 800 non-merge commits from frozen GitHub API hunks in mail envelopes, normal and `--strict --fix` | 1600/1600 |
| Linux history, held out | 200 further commits, untouched until final qualification, same modes | 400/400 |
| Linux history via `git format-patch` | The same 800 and 200 commits as real Git-generated patches | 1600/1600 and 400/400 |
| Full Linux tree | Tree checks enabled in a checkout at the pin: 150 recent commits (50 also with `--strict`), 30 `-g` commits, 20 multi-commit ranges plus count and `...` forms, 25 files in `-f` and tracked mode, `get_maintainer.pl`, `spdxcheck.py`, commit-ID lookups, cold and warm CamelCase cache | 312/312 |

The harness is in [`tests/compat`](tests/compat). It is development tooling
in Python and needs Perl, Git and GNU diffutils. CI runs the per-change
suites on every push and pull request, and the full-tree and history suites
weekly. See [.github/workflows/ci.yml](.github/workflows/ci.yml).

### Scope of the claim

These results support a scoped statement. On the tested inputs, environment
and Linux revision, the observable behavior matched. A finite test suite
cannot prove equality on every possible input. The comparison host used
Perl 5.44.0, PCRE2 10.50, Git 2.56.1, GNU diffutils 3.12 and Python 3.14 on
Linux x86_64. CI repeats the per-change suites against Perl 5.44 and against
Ubuntu 24.04's Perl 5.38 and PCRE2 10.42. Regular-expression behavior comes
from the system PCRE2, so other PCRE2 releases are untested.

### Known differences

* **No shell interpretation of names.** Upstream interpolates file names,
  Git revisions and SPDX strings into shell commands. A name such as
  `$(touch x).patch` runs that command under upstream. This port never runs
  a shell. It passes arguments directly and splits names on ASCII
  whitespace, as upstream's commands do for ordinary names. Names containing
  shell syntax (quotes, globs, `$`, backquotes) or unusual whitespace
  (carriage return, form feed, vertical tab) can therefore produce different
  results.
* **CamelCase cache tie order.** Upstream sorts the
  `.checkpatch-camelcase.*` cache case-insensitively from a Perl hash.
  Words that differ only in case are written in Perl's per-process hash
  order, which varies between runs of upstream itself. This port writes
  those ties in a fixed order. The cache's name, words and the order of
  everything else are identical.
* **CamelCase cache writes are atomic.** Upstream truncates the cache in
  place. This port writes a temporary file and renames it over the cache. As
  a result, concurrent runs in one tree never warn and never follow a symlink
  placed during the write. Without a race, files and messages are the same,
  including upstream's errors when the cache cannot be written.
* **Perl interpreter failures.** Where upstream emits Perl runtime warnings,
  such as uninitialized values, those messages are reproduced byte for byte.
  Perl crashes that depend on input are not reproduced, such as an invalid
  regular expression built from a tracked file name containing an unbalanced
  `(`. In that case the file is treated as untracked.
* **Option error wording follows Perl 5.42 and later.** Upstream's option
  errors come from the Getopt::Long module bundled with the user's Perl. For
  an invalid integer such as `--tab-size=x`, Perl 5.42 and later print
  `(integer number expected)`, as this port does. Perl 5.40 and earlier print
  `(number expected)`.
* **Bytes that only older Perl decodes.** Perl 5.38 decodes some malformed
  byte sequences, such as the 5-byte `FA AC AC 83 89`, as Perl-extended code
  points above U+10FFFF, and it warns while running the spelling check.
  Perl 5.44 does not decode them that way, and this port follows Perl 5.44.
* CI checks every case against Perl 5.44. The Ubuntu 24.04 run (Perl 5.38)
  skips by name the three cases affected by the two items above.
* **Regular-expression limits.** Upstream's patterns run on Perl's regex
  engine, which has no backtracking limit and memoizes some failing states.
  This port runs them on PCRE2. One upstream pattern, the declaration scan
  that learns type names, backtracked exponentially in PCRE2 on long
  statements. It is written in an equivalent form that cannot. If any
  pattern still exceeds PCRE2's default limit of 10 million steps, the
  match is retried with a limit of 10⁹ rather than treated as no match. Only
  beyond that would a match be missed. No tested input reaches the default
  limit.
* `--ignore-perl-version` is accepted and has no effect.

## Performance

End-to-end wall time, measured on AMD Ryzen 9 9900X 12-Core Processor under WSL2 (Linux 6.18.58.1-microsoft-standard-WSL2). Each implementation ran 10 times per workload, single-threaded, from identical isolated exports with `--no-tree`, after a warm-up run whose output had to match byte for byte. Peak RSS comes from one further run of each. Reproduce with `tests/compat/bench.py`.

| Workload | Perl median (p95) | Rust median (p95) | Speedup | Peak RSS Perl / Rust |
| --- | ---: | ---: | ---: | ---: |
| short patch on stdin | 73.1 ms (96.2 ms) | 3.9 ms (4.9 ms) | 18.79× | 20.2 / 5.0 MiB |
| large new-file patch (net/core/dev.c) | 5.19 s (5.27 s) | 337.6 ms (359.7 ms) | 15.38× | 29.9 / 13.1 MiB |
| whole file (net/core/dev.c) | 5.16 s (5.24 s) | 349.5 ms (372.7 ms) | 14.76× | 28.6 / 13.0 MiB |
| whole file, --strict (net/core/dev.c) | 5.12 s (5.26 s) | 342.1 ms (379.4 ms) | 14.96× | 28.4 / 13.1 MiB |
| whole file, --strict --fix (include/uapi/linux/bpf.h) | 2.53 s (2.63 s) | 150.2 ms (179.2 ms) | 16.85× | 26.9 / 11.1 MiB |
| 113 files in one run | 100.40 s (101.90 s) | 5.88 s (6.06 s) | 17.08× | 35.6 / 14.9 MiB |

No tested workload is slower than upstream. Times include process start-up, which dominates the short patch for Perl.

## Development

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked

# Differential suites against the pinned Perl reference
python3 -B tests/compat/fetch.py --linux target/linux --samples target/samples
python3 -B tests/compat/suite.py --linux target/linux --candidate target/release/checkpatch-rs
python3 -B tests/compat/suite.py --linux target/linux --candidate target/release/checkpatch-rs --variants
python3 -B tests/compat/suite.py --linux target/linux --candidate target/release/checkpatch-rs --generated 1000
python3 -B tests/compat/suite.py --linux target/linux --candidate target/release/checkpatch-rs --samples target/samples --verify-samples
python3 -B tests/compat/coverage.py --linux target/linux && python3 -B tests/compat/sites.py

# With a clean Linux checkout at the pin
python3 -B tests/compat/tree.py --tree ../linux --candidate target/release/checkpatch-rs
python3 -B tests/compat/suite.py --linux ../linux --candidate target/release/checkpatch-rs --history development
python3 -B tests/compat/bench.py --linux target/linux --candidate target/release/checkpatch-rs --samples target/samples
```

Mismatches keep the exact inputs and both outputs under `target/`. Every
fixed difference is added to the suites as a regression case.

## License

GPL-2.0-only, the same as `checkpatch.pl`. See [LICENSE](LICENSE) and
[NOTICE](NOTICE). The program links dynamically to the system PCRE2 library
(BSD-3-Clause).
