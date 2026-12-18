// SPDX-License-Identifier: GPL-2.0-only
//! A native Rust checker for Linux kernel patches and source files.
//! The public entry point accepts argv including the invoked program name.
mod annotate;
mod cli;
mod context;
mod fix;
mod input;
mod patch;
mod patterns;
mod regex;
mod report;
mod resources;
mod rules;
mod text;

use cli::Options;
use patch::Patch;
use resources::Resources;
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    fmt::Write as _,
    io::{self, IsTerminal, Write as _},
};

#[derive(Default)]
struct Run {
    out: String,
    err: String,
    explained: HashSet<String>,
    corrupt: bool,
    strict: bool,
    obsolete: HashMap<String, bool>,
    camel: HashSet<String>,
    seeded: bool,
    linker_symbols: HashSet<String>,
}

impl Run {
    fn execute(&mut self, argv: Vec<String>, terminal: bool) -> Result<u8, u8> {
        let opt = Options::parse(argv, terminal, &mut self.out, &mut self.err)?;
        self.strict = opt.strict;
        let res = Resources::load(&opt, &mut self.out, &mut self.err);
        if opt.list {
            report::list_types(&opt, &res, &mut self.out);
            return Ok(0);
        }
        let inputs = input::expand(&opt, &mut self.err)?;
        let banner = inputs.len() > 1 && opt.quiet == 0;
        let mut status = 0;
        for (name, title) in inputs {
            let input = input::read(&opt, name, title, &mut self.err)?;
            if banner {
                let bar = "-".repeat(text::width(&input.title));
                let _ = writeln!(self.out, "{bar}\n{}\n{bar}", input.title);
            }
            let patch = Patch::parse(&input.bytes, !opt.ignore.contains("C99_COMMENT_TOLERANCE"));
            regex::set_types(res.types.clone());
            let mut check = rules::Checker::new(&opt, &res, self, &input, &patch);
            check.scan();
            if !check.finish()? {
                status = 1;
            }
        }
        report::summary(&opt, status, &mut self.out);
        Ok(status)
    }
}

/// Run one invocation using the current environment, standard streams and
/// working directory. A zero status includes upstream's silent early exits.
pub fn run(argv: impl IntoIterator<Item = OsString>) -> u8 {
    let mut state = Run::default();
    let args = argv.into_iter().map(|s| text::arg(&s)).collect();
    let status = state
        .execute(args, io::stdout().is_terminal())
        .unwrap_or_else(|code| code);
    let _ = io::stderr().lock().write_all(&text::encode(&state.err));
    if io::stdout()
        .lock()
        .write_all(&text::encode(&state.out))
        .is_err()
    {
        return 1;
    }
    status
}
