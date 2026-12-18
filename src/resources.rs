// SPDX-License-Identifier: GPL-2.0-only
use crate::{
    cli::Options,
    patterns::Types,
    text::{arg, decode, error_message, os},
};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
    fs,
    path::PathBuf,
};

#[derive(Default)]
pub struct Resources {
    pub docs: HashMap<String, String>,
    pub spelling: HashMap<String, String>,
    pub phrase_words: usize,
    pub const_structs: HashSet<String>,
    pub types: Types,
}

fn records(input: &str) -> impl Iterator<Item = &str> {
    input
        .lines()
        .map(str::trim_ascii)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
}

fn read_words(input: &str, path: &str, out: &mut String) -> Vec<String> {
    records(input)
        .filter_map(|s| {
            if s.contains(char::is_whitespace) {
                let _ = writeln!(out, "{path}: '{s}' invalid - ignored");
                None
            } else {
                Some(s.to_owned())
            }
        })
        .collect()
}

fn descriptions(input: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut name = None;
    let mut desc = String::new();
    for line in input.lines().map(str::trim_ascii_end).chain(["."]) {
        let header = line
            .trim_ascii_start()
            .strip_prefix("**")
            .and_then(|v| v.strip_suffix("**"));
        if header.is_some() || !(line.starts_with("    ") || line.is_empty()) {
            if let Some(key) = name.take() {
                map.insert(key, desc.trim_ascii().to_owned());
            }
            desc.clear();
            name = header.map(str::to_owned);
        } else if name.is_some() {
            desc.push_str(line.get(4..).unwrap_or(""));
            desc.push('\n');
        }
    }
    map
}

impl Resources {
    pub fn load(opt: &Options, out: &mut String, err: &mut String) -> Self {
        let mut res = Resources::default();
        // A kernel scripts/ installation uses that tree's exact resources.
        // An independently installed binary carries the pinned defaults.
        let standalone = opt.dir.file_name().is_none_or(|n| n != "scripts");
        let mut local = |name: &str, builtin: &str, warning: &str| {
            let path = opt.dir.join(name);
            match fs::read(&path) {
                Ok(data) => decode(&data),
                Err(e) if standalone && e.kind() == std::io::ErrorKind::NotFound => {
                    builtin.to_owned()
                }
                Err(e) => {
                    let path = arg(path.as_os_str());
                    if warning.is_empty() {
                        let _ = writeln!(
                            err,
                            "{}: Can't read the documentation file {path} {}",
                            opt.program,
                            error_message(&e)
                        );
                        let _ = writeln!(
                            err,
                            "readline() on closed filehandle $docs at {} line 289.",
                            opt.program
                        );
                    } else {
                        let _ = writeln!(err, "{warning} - file '{path}': {}", error_message(&e));
                    }
                    String::new()
                }
            }
        };
        if opt.verbose {
            res.docs = descriptions(&local(
                "../Documentation/dev-tools/checkpatch.rst",
                include_str!("../data/explanations.rst"),
                "",
            ));
        }
        if opt.list {
            return res;
        }
        let spell = local(
            "spelling.txt",
            include_str!("../data/spelling.txt"),
            "No typos will be found",
        );
        for line in records(&spell) {
            if let Some((bad, good)) = line.split_once("||") {
                res.spelling.insert(bad.to_owned(), good.to_owned());
            }
        }
        if opt.visible("CONST_STRUCT") {
            let file = "const_structs.checkpatch";
            let input = local(
                file,
                include_str!("../data/const_structs.checkpatch"),
                "No structs that should be const will be found",
            );
            res.const_structs.extend(read_words(
                &input,
                &arg(opt.dir.join(file).as_os_str()),
                out,
            ));
        }
        if opt.codespell {
            match fs::read(os(&opt.dictionary)) {
                Ok(data) => {
                    for line in records(&decode(&data)) {
                        if line.to_ascii_lowercase().contains(", disabled") {
                            continue;
                        }
                        if let Some((bad, good)) =
                            line.split(',').next().and_then(|s| s.split_once("->"))
                            && !bad.is_empty()
                        {
                            res.spelling.insert(bad.into(), good.into());
                        }
                    }
                }
                Err(e) => {
                    let _ = writeln!(
                        err,
                        "No codespell typos will be found - file '{}': {}",
                        opt.dictionary,
                        error_message(&e)
                    );
                }
            }
        }
        res.phrase_words = res
            .spelling
            .keys()
            .map(|key| key.split(' ').count())
            .max()
            .unwrap_or(1);
        if let Some(path) = &opt.typedefs {
            match fs::read(PathBuf::from(os(path))) {
                Ok(data) => res
                    .types
                    .typedefs
                    .extend(read_words(&decode(&data), path, out)),
                Err(e) => {
                    let _ = writeln!(
                        err,
                        "No additional types will be considered - file '{path}': {}",
                        error_message(&e)
                    );
                }
            }
        }
        res
    }
}
