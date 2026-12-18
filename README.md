# checkpatch-rs

[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange?logo=rust)](Cargo.toml)
[![checkpatch.pl v0.32](https://img.shields.io/badge/checkpatch.pl-v0.32-informational?logo=linux&logoColor=white)](https://github.com/torvalds/linux/blob/c562ba94045a68f8f6040d86f37c1a86e956df89/scripts/checkpatch.pl)
[![Crate dependencies: 0](https://img.shields.io/badge/crate%20dependencies-0-brightgreen)](Cargo.toml)

A Rust drop-in replacement for the Linux kernel's `scripts/checkpatch.pl`
(v0.32, Linux commit `c562ba94045a`): same reports, exit status and `--fix`
edits.

## Installation

### Requirements

* Rust 1.88 or newer
* The PCRE2 library: `libpcre2-dev` on Debian/Ubuntu, `pcre2` on Arch/Fedora

### Install with Cargo

```sh
cargo install --locked checkpatch-rs
```

### Build from source

```sh
cargo build --release --locked
# binary: target/release/checkpatch-rs
```

## Usage

Same options as `checkpatch.pl`:

```sh
# Outside a kernel tree, with the bundled resources
checkpatch-rs --no-tree 0001-example.patch
git format-patch -1 --stdout | checkpatch-rs --no-tree -
checkpatch-rs --no-tree --strict -f drivers/foo/bar.c

# Inside a kernel tree, with tree checks
cd linux && checkpatch-rs -g HEAD~3..HEAD
```

### Replacing the Perl script

Installed as `scripts/checkpatch.pl` in a kernel tree, it reads
`spelling.txt`, `const_structs.checkpatch` and the `checkpatch.rst`
explanations from the tree, and its messages match upstream's exactly.
Anywhere else it uses copies of those files from the pinned commit, built into
the binary. The kernel root is found as upstream finds it: `--root`, the
working directory, or the parent of `scripts/`.

### External programs

Like upstream, it runs `git`, `diff`, `grep`, `scripts/get_maintainer.pl`,
`scripts/spdxcheck.py` and `codespell` where those checks apply. It also runs
`date` to format the CamelCase cache date outside Git, where upstream uses
Perl's `strftime`.

## Compatibility

### What is tested

Every check compares this binary with the pinned Perl script: stdout,
stderr, exit status and every file it creates or changes.

| Suite | Result |
| --- | ---: |
| Options, config, environment, terminals, Git inputs, every rule | 805/805 |
| Every report site and severity reached | 344/344 |
| `--types`, `--ignore` and `--fix` variants | 1228/1228 |
| Generated edge cases | 1000/1000 |
| 113 Linux source files, plain and `--strict --fix` | 226/226 |
| 1,000 Linux commits, from API hunks and from `git format-patch` | 4000/4000 |
| Full Linux tree with tree checks | 312/312 |

### Exceptions to parity

1. **No shell.** File names, revisions and SPDX strings are passed without a
   shell. Names containing shell syntax or unusual whitespace can behave
   differently, and are never executed.
2. **CamelCase cache.** Words that differ only in case are written in a fixed
   order, where upstream uses Perl's random hash order. The cache is written
   atomically instead of truncated in place.
3. **Perl crashes.** A tracked file name that is an invalid regex, such as one
   with an unbalanced `(`, crashes upstream; here the file counts as untracked.
4. **Perl version.** Messages follow Perl 5.42 and later. Older Perl words
   invalid integers as `(number expected)`, and Perl 5.38 decodes some
   malformed 5-byte sequences that later releases reject.
5. **Regex engine.** Patterns run on PCRE2. A match that exceeds PCRE2's step
   limit is retried with a limit of 10⁹; no tested input reaches the default.
6. `--ignore-perl-version` is accepted and has no effect.

## Performance

Median of 10 runs with `--no-tree` (AMD Ryzen 9 9900X, Perl 5.44):

| Workload | Perl | Rust | Speedup |
| --- | ---: | ---: | ---: |
| Short patch on stdin | 73.1 ms | 3.9 ms | 19× |
| `net/core/dev.c` as a new-file patch | 5.19 s | 337.6 ms | 15× |
| `net/core/dev.c`, `--strict` | 5.12 s | 342.1 ms | 15× |
| `include/uapi/linux/bpf.h`, `--strict --fix` | 2.53 s | 150.2 ms | 17× |
| 113 files in one run | 100.40 s | 5.88 s | 17× |

Reproduce with `tests/compat/bench.py`.

## Running tests

### Unit tests

```sh
cargo test --locked
```

### Against the Perl script

Needs Perl, Python 3, Git and GNU diffutils.

```sh
python3 -B tests/compat/fetch.py --linux target/linux --samples target/samples
cargo build --release --locked
python3 -B tests/compat/suite.py --linux target/linux --candidate target/release/checkpatch-rs
python3 -B tests/compat/suite.py --linux target/linux --candidate target/release/checkpatch-rs --variants
python3 -B tests/compat/suite.py --linux target/linux --candidate target/release/checkpatch-rs --generated 1000
```

### In a Linux checkout

```sh
python3 -B tests/compat/tree.py --tree ../linux --candidate target/release/checkpatch-rs
python3 -B tests/compat/suite.py --linux ../linux --candidate target/release/checkpatch-rs --history development
```

## Acknowledgments

`checkpatch.pl` is by Dave Jones, Joel Schopp, Andy Whitcroft, Joe Perches
and the Linux kernel contributors.

## License

GPL-2.0-only, like the original. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
Links dynamically to the system PCRE2 library (BSD-3-Clause).
