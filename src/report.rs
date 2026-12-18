// SPDX-License-Identifier: GPL-2.0-only
use crate::{cli::Options, resources::Resources};
use std::{collections::HashSet, env, fmt::Write};

pub const REPAIR_NOTE: &str = "\nNOTE: For some of the reported defects, checkpatch may be able to\n      mechanically convert to the typical style using --fix or --fix-inplace.\n";
pub const WHITESPACE_NOTE: &str = "\nNOTE: Whitespace errors detected.\n      You may wish to use scripts/cleanpatch or scripts/cleanfile\n";
pub const FINAL_NOTE: &str = "\nNOTE: If any of the errors are false positives, please report\n      them to the maintainer, see CHECKPATCH in MAINTAINERS.\n";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Level {
    Error,
    Warning,
    Check,
}
use Level::*;
impl Level {
    fn name(self) -> &'static str {
        match self {
            Error => "ERROR",
            Warning => "WARNING",
            Check => "CHECK",
        }
    }
}

fn color(level: &str) -> &'static str {
    match level {
        "ERROR" => "\x1b[31m",
        "WARNING" => "\x1b[33m",
        "CHECK" => "\x1b[32m",
        _ => "",
    }
}
fn ansi(opt: &Options) -> bool {
    opt.color
        && env::var_os("NO_COLOR").is_none_or(|s| s.is_empty())
        && env::var_os("ANSI_COLORS_DISABLED").is_none()
}
pub fn list_types(opt: &Options, res: &Resources, out: &mut String) {
    let paint = ansi(opt);
    out.push_str("#\tMessage type\n\n");
    if opt.color {
        out.push_str(" ( Color coding: ");
        for level in ["ERROR", "WARNING", "CHECK"] {
            if paint {
                out.push_str(color(level));
            }
            out.push_str(level);
            if paint {
                out.push_str("\x1b[0m");
            }
            out.push_str(" | ");
        }
        out.push_str("Multiple levels / Undetermined )\n\n");
    }
    for (i, line) in include_str!("../data/types.tsv").lines().enumerate() {
        let (kind, level) = line.split_once('\t').expect("catalog entry");
        let _ = write!(out, "{}\t", i + 1);
        if paint && level != "MIXED" {
            let _ = writeln!(out, "{}{kind}\x1b[0m", color(level));
        } else {
            let _ = writeln!(out, "{kind}");
        }
        if let Some(desc) = res.docs.get(kind) {
            let _ = writeln!(out, "\t{}\n", desc.replace('\n', "\n\t"));
        }
    }
}

#[derive(Default)]
pub struct Reports {
    pub rendered: String,
    pub prefix: String,
    pub errors: usize,
    pub warnings: usize,
    pub checks: usize,
    pub lines: usize,
    pub strict: bool,
    pub cleaners: bool,
}
impl Reports {
    pub fn clean(&self) -> bool {
        self.errors + self.warnings + self.checks == 0
    }
    pub fn emit(
        &mut self,
        opt: &Options,
        res: &Resources,
        shown: &mut HashSet<String>,
        level: Level,
        kind: &str,
        msg: &str,
    ) -> bool {
        if (level == Check && !self.strict)
            || !opt.visible(kind)
            || opt
                .test_only
                .as_ref()
                .is_some_and(|needle| !msg.contains(needle))
        {
            return false;
        }
        match level {
            Error => self.errors += 1,
            Warning => self.warnings += 1,
            Check => self.checks += 1,
        }
        let paint = ansi(opt);
        let mut s = String::new();
        if paint {
            s.push_str(color(level.name()));
        }
        let _ = write!(s, "{}{}:", self.prefix, level.name());
        if opt.show_types {
            if paint {
                s.push_str("\x1b[34m");
            }
            s.push_str(kind);
            s.push(':');
        }
        if paint {
            s.push_str("\x1b[0m");
        }
        s.push(' ');
        s.push_str(msg);
        s.push('\n');
        if opt.showfile
            && let Some(start) = s.find('\n')
        {
            if let Some(end) = s[start + 1..].find('\n') {
                s.replace_range(start + 1..=start + 1 + end, "");
            } else {
                s.truncate(start);
            }
        }
        if opt.terse {
            s.truncate(s.find('\n').unwrap_or(s.len()));
            s.push('\n');
        }
        self.rendered.push_str(&s);
        if let Some(desc) = res.docs.get(kind)
            && shown.insert(kind.into())
        {
            self.rendered.push_str(desc);
            self.rendered.push_str("\n\n");
        }
        true
    }
    pub fn print(&self, opt: &Options, filename: &str, out: &mut String) {
        out.push_str(&self.rendered);
        if opt.summary && !(self.clean() && opt.quiet == 1) {
            if opt.summary_file {
                let _ = write!(out, "{filename} ");
            }
            let _ = write!(
                out,
                "total: {} errors, {} warnings, ",
                self.errors, self.warnings
            );
            if self.strict {
                let _ = write!(out, "{} checks, ", self.checks);
            }
            let _ = writeln!(out, "{} lines checked", self.lines);
        }
        if opt.quiet == 0 {
            if !self.clean() && !opt.fix {
                out.push_str(REPAIR_NOTE);
            }
            if self.cleaners {
                out.push_str(WHITESPACE_NOTE);
            }
        }
    }
}

pub fn summary(opt: &Options, status: u8, out: &mut String) {
    if opt.quiet != 0 {
        return;
    }
    for (what, types) in [("Used", &opt.types), ("Ignored", &opt.ignore)] {
        if types.is_empty() {
            continue;
        }
        let _ = write!(out, "\nNOTE: {what} message types:");
        for ty in types {
            out.push(' ');
            out.push_str(ty);
        }
        out.push('\n');
    }
    if status != 0 {
        out.push_str(FINAL_NOTE);
    }
}
