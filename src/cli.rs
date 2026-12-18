// SPDX-License-Identifier: GPL-2.0-only
use crate::text::{arg, decode, error_message, os, which};
use std::fmt::Write;
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::{OsStr, OsString},
    fs,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug, Default)]
pub struct Options {
    pub program: String,
    pub dir: PathBuf,
    pub inputs: Vec<String>,
    pub quiet: usize,
    pub verbose: bool,
    pub tree: bool,
    pub signoff: bool,
    pub fixes_tag: bool,
    pub patch: bool,
    pub emacs: bool,
    pub terse: bool,
    pub showfile: bool,
    pub file: bool,
    pub git: bool,
    pub strict: bool,
    pub ignore: BTreeSet<String>,
    pub types: BTreeSet<String>,
    pub show_types: bool,
    pub list: bool,
    pub max_line: i64,
    pub min_conf: i64,
    pub tab: usize,
    pub root: Option<String>,
    pub gitroot: PathBuf,
    pub summary: bool,
    pub mailback: bool,
    pub summary_file: bool,
    pub fix: bool,
    pub inplace: bool,
    pub spdx_cxx: bool,
    pub userspace: Option<bool>,
    pub debug: BTreeMap<String, String>,
    pub test_only: Option<String>,
    pub codespell: bool,
    pub dictionary: String,
    pub typedefs: Option<String>,
    pub color: bool,
    pub config: String,
}

const NEGATABLE: &[&str] = &[
    "v",
    "verbose",
    "tree",
    "signoff",
    "fixes-tag",
    "patch",
    "emacs",
    "terse",
    "showfile",
    "f",
    "file",
    "g",
    "git",
    "subjective",
    "strict",
    "show-types",
    "list-types",
    "summary",
    "mailback",
    "summary-file",
    "fix",
    "fix-inplace",
    "ignore-perl-version",
    "spdx-cxx-comments",
    "codespell",
    "userspace",
];
const NUMBERS: &[&str] = &["max-line-length", "min-conf-desc-length", "tab-size"];
const VALUES: &[&str] = &[
    "ignore",
    "types",
    "root",
    "debug",
    "test-only",
    "codespellfile",
    "typedefsfile",
    "color",
    "kconfig-prefix",
];

fn root_ok(root: &str) -> bool {
    let root = PathBuf::from(os(root));
    [
        "COPYING",
        "CREDITS",
        "Kbuild",
        "MAINTAINERS",
        "Makefile",
        "README",
        "Documentation",
        "arch",
        "include",
        "drivers",
        "fs",
        "init",
        "ipc",
        "kernel",
        "lib",
        "scripts",
    ]
    .into_iter()
    .all(|p| root.join(p).exists())
}

const CONF: &str = ".checkpatch.conf";

/// Upstream interpolates $HOME into '.:$HOME:.scripts', splits the result on
/// ':' and tests "$dir/$conf". An empty field therefore probes
/// /.checkpatch.conf rather than the working directory.
fn default_config_paths(home: &OsStr) -> Vec<PathBuf> {
    let mut search = b".:".to_vec();
    search.extend_from_slice(home.as_bytes());
    search.extend_from_slice(b":.scripts");
    search
        .split(|&b| b == b':')
        .map(|dir| {
            let dir = if dir.is_empty() { b"/" } else { dir };
            Path::new(OsStr::from_bytes(dir)).join(CONF)
        })
        .collect()
}

fn config_args(program: &str, err: &mut String) -> Vec<String> {
    // The interpolation warning precedes every other diagnostic upstream.
    let home = env::var_os("HOME").unwrap_or_else(|| {
        let _ = writeln!(
            err,
            "Use of uninitialized value within %ENV in substitution iterator at {program} line 61."
        );
        OsString::new()
    });
    let mut paths = Vec::new();
    if let Some(dir) = env::var_os("CHECKPATCH_CONFIG_DIR").filter(|s| !s.is_empty()) {
        if Path::new(&dir).join(CONF).exists() {
            paths.push(Path::new(&dir).join(CONF));
        } else {
            let _ = writeln!(
                err,
                "{program}: Can't find a readable {CONF} in '{}', falling back to default search paths",
                arg(&dir)
            );
        }
    }
    paths.extend(default_config_paths(&home));
    let Some(path) = paths.into_iter().find(|p| p.exists()) else {
        return vec![];
    };
    if !path.is_file() {
        return vec![];
    }
    match fs::read(path) {
        Ok(bytes) => decode(&bytes)
            .split('\n')
            .flat_map(|line| {
                line.split_ascii_whitespace()
                    .take_while(|w| !w.starts_with('#'))
            })
            .map(String::from)
            .collect(),
        Err(e) => {
            let _ = writeln!(
                err,
                "{program}: Can't find a readable {CONF} file {}",
                error_message(&e)
            );
            vec![]
        }
    }
}

fn filter(set: &mut BTreeSet<String>, value: &str) {
    for s in value.split(',') {
        let word = s
            .split_ascii_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_uppercase();
        if !word.is_empty() && !word.starts_with('#') {
            set.insert(word);
        }
    }
}

impl Options {
    pub fn visible(&self, kind: &str) -> bool {
        if self.types.is_empty() {
            !self.ignore.contains(kind)
        } else {
            self.types.contains(kind)
        }
    }
    pub fn debug_level(&self, key: &str) -> u32 {
        self.debug
            .get(key)
            .and_then(|val| val.parse().ok())
            .unwrap_or(0)
    }

    pub fn parse(
        args: Vec<String>,
        terminal: bool,
        out: &mut String,
        err: &mut String,
    ) -> Result<Self, u8> {
        let mut args = args.into_iter();
        let program = args.next().unwrap_or_else(|| "checkpatch-rs".into());
        let mut words = config_args(&program, err);
        words.extend(args);
        let dir = env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_owned))
            .unwrap_or_else(|| PathBuf::from("."));
        let mut opt = Options {
            program,
            dir,
            tree: true,
            signoff: true,
            fixes_tag: true,
            patch: true,
            summary: true,
            max_line: 100,
            min_conf: 4,
            config: "CONFIG_".into(),
            dictionary: "/usr/share/codespell/dictionary.txt".into(),
            gitroot: env::var_os("GIT_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| ".git".into()),
            ..Self::default()
        };
        let mut color = String::from("auto");
        let mut tab = 8i64;
        let mut help = false;
        let mut errors = String::new();
        let mut user_codespell = String::new();
        let posix = env::var_os("POSIXLY_CORRECT").is_some();
        let mut iter = words.into_iter();
        while let Some(word) = iter.next() {
            if word == "--" {
                opt.inputs.extend(iter);
                break;
            }
            let Some(key) = word
                .strip_prefix("--")
                .or_else(|| word.strip_prefix('-'))
                .or_else(|| if posix { None } else { word.strip_prefix('+') })
                .filter(|v| !v.is_empty())
            else {
                opt.inputs.push(word);
                if posix {
                    opt.inputs.extend(iter);
                    break;
                }
                continue;
            };
            let (name, mut given) = key
                .split_once('=')
                .map_or((key, None), |(a, b)| (a, Some(b)));
            if word == "--color" || word == "-color" {
                given = Some("auto");
            }
            let spelling = name;
            let name = name.to_ascii_lowercase();
            let mut key = name.as_str();
            let mut flag = true;
            if let Some(base) = key.strip_prefix("no-").or_else(|| key.strip_prefix("no"))
                && NEGATABLE.contains(&base)
            {
                key = base;
                flag = false;
            }
            if VALUES.contains(&key) || NUMBERS.contains(&key) {
                let val = match given {
                    Some(v) => Some(v.to_string()),
                    None => iter.next(),
                };
                let Some(value) = val.filter(|s| !s.is_empty()) else {
                    let _ = writeln!(errors, "Option {name} requires an argument");
                    continue;
                };
                if NUMBERS.contains(&key) {
                    let Ok(n) = value.replace('_', "").parse::<i64>() else {
                        let _ = writeln!(
                            errors,
                            "Value \"{value}\" invalid for option {name} (integer number expected)"
                        );
                        continue;
                    };
                    match key {
                        "tab-size" => tab = n,
                        "max-line-length" => opt.max_line = n,
                        _ => opt.min_conf = n,
                    }
                } else {
                    match key {
                        "ignore" => filter(&mut opt.ignore, &value),
                        "types" => filter(&mut opt.types, &value),
                        "root" => opt.root = Some(value),
                        "test-only" => opt.test_only = Some(value),
                        "debug" => {
                            if let Some((k, v)) = value.split_once('=') {
                                opt.debug.insert(k.to_owned(), v.to_owned());
                            } else {
                                let _ = writeln!(
                                    errors,
                                    "Option debug, key \"{value}\", requires a value"
                                );
                            }
                        }
                        "codespellfile" => user_codespell = value,
                        "typedefsfile" => opt.typedefs = Some(value),
                        "color" => color = value,
                        "kconfig-prefix" => opt.config = value,
                        _ => unreachable!(),
                    }
                }
                continue;
            }
            if !NEGATABLE.contains(&key)
                && !matches!(
                    key,
                    "q" | "quiet" | "no-color" | "nocolor" | "h" | "help" | "version"
                )
            {
                let _ = writeln!(errors, "Unknown option: {spelling}");
                continue;
            }
            if given.is_some() {
                let _ = writeln!(errors, "Option {name} does not take an argument");
                continue;
            }
            match key {
                "q" | "quiet" => opt.quiet += 1,
                "v" | "verbose" => opt.verbose = flag,
                "tree" => opt.tree = flag,
                "signoff" => opt.signoff = flag,
                "fixes-tag" => opt.fixes_tag = flag,
                "patch" => opt.patch = flag,
                "emacs" => opt.emacs = flag,
                "terse" => opt.terse = flag,
                "showfile" => opt.showfile = flag,
                "file" | "f" => opt.file = flag,
                "git" | "g" => opt.git = flag,
                "subjective" | "strict" => opt.strict = flag,
                "show-types" => opt.show_types = flag,
                "list-types" => opt.list = flag,
                "summary" => opt.summary = flag,
                "mailback" => opt.mailback = flag,
                "summary-file" => opt.summary_file = flag,
                "fix" => opt.fix = flag,
                "fix-inplace" => opt.inplace = flag,
                "ignore-perl-version" => {}
                "spdx-cxx-comments" => opt.spdx_cxx = flag,
                "userspace" => opt.userspace = Some(flag),
                "codespell" => opt.codespell = flag,
                "no-color" | "nocolor" => color = "1".into(),
                "h" | "help" | "version" => help = true,
                _ => unreachable!(),
            }
        }
        help |= !errors.is_empty();
        // Upstream uses the last --codespellfile only when it is true in Perl
        // terms, then tests the default file, the mode and which() in turn.
        let user_dict = !user_codespell.is_empty() && user_codespell != "0";
        if user_dict {
            opt.dictionary = user_codespell;
        }
        const CODESPELL: &str = "import os.path as p, codespell_lib as c; \
            print(p.join(p.dirname(c.__file__),'data','dictionary.txt'),end='')";
        if !user_dict
            && !Path::new(&opt.dictionary).is_file()
            && (help || opt.codespell)
            && which("python3", &opt.program, err)
            && let Ok(p) = Command::new("python3").args(["-c", CODESPELL]).output()
            && p.status.success()
            && Path::new(&os(&decode(&p.stdout))).is_file()
        {
            opt.dictionary = decode(&p.stdout);
        }
        if help {
            err.push_str(&errors);
            let usage = include_str!("../data/usage.txt")
                .replace("$max_line_length", &opt.max_line.to_string())
                .replace("$min_conf_desc_length", &opt.min_conf.to_string())
                .replace("$tabsize", &tab.to_string())
                .replace("$codespellfile", &opt.dictionary)
                .replace("${CONFIG_}", &opt.config)
                .replace("$P", &opt.program);
            out.push_str(&usage);
            return Err(u8::from(!errors.is_empty()));
        }
        let p = &opt.program;
        if opt.git && (opt.file || opt.fix) {
            let _ = writeln!(err, "{p}: --git cannot be used with --file or --fix");
            return Err(2);
        }
        if opt.verbose && opt.terse {
            let _ = writeln!(err, "{p}: --verbose cannot be used with --terse");
            return Err(2);
        }
        let auto = color.eq_ignore_ascii_case("auto");
        opt.color = match color.to_ascii_lowercase().as_str() {
            "0" | "always" => true,
            "1" | "never" => false,
            "auto" => terminal,
            _ => {
                let _ = writeln!(err, "{p}: Invalid color mode: {color}");
                return Err(2);
            }
        };
        if opt.list {
            return Ok(opt);
        }
        opt.fix |= opt.inplace;
        if opt.inputs.is_empty() {
            opt.inputs.push("-".into());
        }
        // On a pipe, the upstream terminal probe leaves ENOTTY in errno.
        let last_errno = if auto && !terminal { 25 } else { 2 };
        if tab < 2 {
            let _ = writeln!(err, "{p}: Invalid TAB size: {tab}");
            return Err(last_errno);
        }
        opt.tab = tab as usize;
        for k in opt.debug.keys() {
            if !matches!(k.as_str(), "values" | "type" | "possible" | "attr") {
                let _ = writeln!(
                    err,
                    "Global symbol \"$dbg_{k}\" requires explicit package name (did you forget to declare \"my $dbg_{k}\"?) at (eval 6) line 1."
                );
                return Err(last_errno);
            }
        }
        if opt.terse {
            opt.emacs = true;
            opt.quiet += 1;
        }
        if opt.tree {
            if let Some(root) = &opt.root {
                if !root_ok(root) {
                    let _ = writeln!(err, "{p}: {root}: --root does not point at a valid tree");
                    return Err(2);
                }
            } else if root_ok(".") {
                opt.root = Some(".".into());
            } else if let Some((parent, _)) = p.rsplit_once("/scripts/")
                && root_ok(parent)
            {
                opt.root = Some(parent.to_owned());
            } else {
                out.push_str("Must be run from the top-level dir. of a kernel tree\n");
                return Err(2);
            }
        }
        if opt.file {
            opt.signoff = false;
            opt.fixes_tag = false;
        }
        Ok(opt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_search_matches_upstream_home_interpolation() {
        let paths = |home: &str| {
            default_config_paths(OsStr::new(home))
                .into_iter()
                .map(|p| p.into_os_string().into_string().unwrap())
                .collect::<Vec<_>>()
        };
        let conf = |dir: &str| format!("{dir}/{CONF}");
        assert_eq!(
            paths("/home/u"),
            [conf("."), conf("/home/u"), conf(".scripts")]
        );
        // Unset or empty HOME leaves an empty field, which is the root.
        assert_eq!(paths(""), [conf("."), conf(""), conf(".scripts")]);
        assert_eq!(
            paths("a::b"),
            [conf("."), conf("a"), conf(""), conf("b"), conf(".scripts")]
        );
    }
}
