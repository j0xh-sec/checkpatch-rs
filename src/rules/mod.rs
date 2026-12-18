// SPDX-License-Identifier: GPL-2.0-only
mod allocation;
mod api;
mod attributes;
mod c;
mod calls;
mod control;
mod declarations;
mod email;
mod files;
mod functions;
mod kernel;
mod layout;
mod macros;
mod mail;
mod permissions;
mod spacing;
mod spelling;
mod strings;
mod tree;

use crate::{
    Run,
    cli::Options,
    fix::Edits,
    input::Input,
    patch::{self, COMMENT, Line, Patch},
    regex::Match,
    report::{
        Level::{self, *},
        Reports,
    },
    resources::Resources,
    text::{columns, indent, os},
};
use mail::Mail;
use std::{borrow::Cow, fmt::Write};

pub(crate) struct Checker<'a> {
    opt: &'a Options,
    res: &'a Resources,
    run: &'a mut Run,
    input: &'a Input,
    patch: &'a Patch,
    reports: Reports,
    edits: Edits,
    mail: Mail,
    is_patch: bool,
    binding: Option<bool>,
    license_line: i64,
    function: Option<String>,
    last_coalesced: Option<usize>,
    last_blank: Option<usize>,
    file_seeded: bool,
    c: c::CState,
    types: crate::patterns::Types,
}
impl<'a> Checker<'a> {
    pub fn new(
        opt: &'a Options,
        res: &'a Resources,
        run: &'a mut Run,
        input: &'a Input,
        patch: &'a Patch,
    ) -> Self {
        let reports = Reports {
            strict: run.strict,
            ..Reports::default()
        };
        Self {
            opt,
            res,
            run,
            input,
            patch,
            reports,
            edits: Edits::new(&patch.raw, opt.fix),
            mail: Mail {
                header: !input.file,
                ..Mail::default()
            },
            is_patch: false,
            binding: None,
            license_line: 1,
            function: None,
            last_coalesced: None,
            last_blank: None,
            file_seeded: false,
            c: Default::default(),
            types: res.types.clone(),
        }
    }
    // All rule-side mutations use this result. A suppressed finding cannot
    // produce an edit, even if another rule on the same line is visible.
    fn emit(&mut self, level: Level, kind: &str, msg: impl AsRef<str>, where_: &str) -> bool {
        self.reports.emit(
            self.opt,
            self.res,
            &mut self.run.explained,
            level,
            kind,
            &format!("{}\n{where_}", msg.as_ref()),
        ) && self.opt.fix
    }
    fn error(&mut self, kind: &str, msg: impl AsRef<str>, ctx: &str) -> bool {
        self.emit(Error, kind, msg, ctx)
    }
    fn warn(&mut self, kind: &str, msg: impl AsRef<str>, ctx: &str) -> bool {
        self.emit(Warning, kind, msg, ctx)
    }
    fn check(&mut self, kind: &str, msg: impl AsRef<str>, ctx: &str) -> bool {
        self.emit(Check, kind, msg, ctx)
    }
    fn file_level(&self, otherwise: Level) -> Level {
        if self.input.file { Check } else { otherwise }
    }
    fn userspace(&self, path: &str) -> bool {
        self.opt
            .userspace
            .unwrap_or_else(|| path.has(r"^(?:tools/|scripts/|arch/.*/tools/)"))
    }

    fn near_comment(&mut self, l: &Line<'_>) -> String {
        if l.i + 1 >= l.patch.raw.len()
            && !l.raw.has(r"^\+.*//")
            && !l.patch.raw(l.i.wrapping_sub(1)).has(r"^[+ ].*//")
        {
            let _ = writeln!(
                self.run.err,
                "Use of uninitialized value $rawlines[{}] in pattern match (m//) at {} line 2010.",
                l.i + 1,
                self.opt.program
            );
        }
        l.comment()
    }

    fn found_file(&mut self, file: &str) {
        if self.obsolete(file) {
            self.warn("OBSOLETE",format!("{file} is marked as 'obsolete' in the MAINTAINERS hierarchy.  No unnecessary modifications please."),"");
        }
        self.reports.strict =
            self.opt.strict || file.has(r"^(?:drivers/net/|net/|drivers/staging/)");
        self.license_line = 1;
        if !file.starts_with("MAINTAINERS") && !file.starts_with("dev/null") {
            let binding = file.has(r"^(?:Documentation/devicetree/|include/dt-bindings/)");
            if self
                .binding
                .replace(binding)
                .is_some_and(|prev| prev != binding)
            {
                self.warn("DT_SPLIT_BINDING_PATCH","DT binding docs and includes should be a separate patch. See: Documentation/devicetree/bindings/submitting-patches.rst","");
            }
        }
    }
    pub fn scan(&mut self) {
        let patch = self.patch;
        let mut remaining = 0usize;
        let mut number = patch.initial_number;
        if patch
            .raw
            .last()
            .is_some_and(|line| patch::hunk(line).is_some())
        {
            // The comment-edge probe reads one line past a truncated hunk.
            let _ = writeln!(
                self.run.err,
                "Use of uninitialized value $rawlines[{}] in pattern match (m//) at {} line 2806.",
                patch.raw.len(),
                self.opt.program
            );
        }
        let mut first = 0;
        let mut file = "";
        let mut stash = usize::MAX;
        let mut previous = usize::MAX;
        let mut width = 0;
        let mut leading = 0;
        let mut prev_indent = 0;
        for (i, line) in patch.code.iter().map(String::as_str).enumerate() {
            let raw = patch.raw(i);
            if !self.mail.log {
                if line.has(r"^(?: mode change [0-7]+ => [0-7]+ \S+|rename (?:from|to) \S+|diff --git a/[\w/.\-]+ b/\S+)\s*$"){
                    self.is_patch=true;
                }
                if let Some(h) = patch::hunk(line) {
                    self.is_patch = true;
                    first = i + 1;
                    self.c = Default::default();
                    number = h.start - 1;
                    remaining = h.count.saturating_add(1);
                    self.function = h.context.cap(r"\b(\w+)\s*\(").map(|m| m[1].to_string());
                    continue;
                }
            }
            if patch::positive(line) {
                number = number.saturating_add(1);
                remaining = remaining.saturating_sub(1);
                width = columns(raw.get(1..).unwrap_or(""), self.opt.tab);
                previous = stash;
                stash = i;
                prev_indent = leading;
                leading = indent(raw, self.opt.tab);
            } else if remaining == 1 {
                remaining = 0;
            }
            let display_line = if self.input.file {
                number
            } else {
                (i + 1) as i64
            };
            let mut here = format!("#{display_line}: ");
            let name = line
                .cap(r"^diff --git.*?(\S+)$")
                .or_else(|| line.cap(r"^\+\+\+\s+(\S+)"));
            if let Some(m) = &name {
                file = m.get(1);
                let mut prefix = "";
                if !self.input.file
                    && let Some((p, f)) = file.split_once('/')
                {
                    prefix = p;
                    file = f;
                }
                self.mail.log = false;
                if line.starts_with("+++") {
                    if !prefix.is_empty()
                        && self.opt.tree
                        && let Some(root) = &self.opt.root
                        && std::path::Path::new(&os(root)).join(os(prefix)).exists()
                    {
                        self.warn(
                            "PATCH_PREFIX",
                            format!("patch prefix '{prefix}' exists, appears to be a -p0 patch"),
                            "",
                        );
                    }
                    if file.starts_with("include/asm/") {
                        self.error("MODIFIED_INCLUDE_ASM","do not modify files in include/asm, change architecture specific files in arch/<architecture>/include/asm",&format!("{here}{raw}\n"));
                    }
                }
            }
            if self.opt.showfile {
                self.reports.prefix = format!("{file}:{number}: ");
            } else if self.opt.emacs {
                self.reports.prefix = format!("{}:{display_line}: ", self.input.name);
            }
            if name.is_some() {
                self.found_file(file);
                continue;
            }
            if remaining != 0 {
                let _ = write!(here, "FILE: {file}:{number}:");
                self.reports.lines += 1;
            }
            let l = Line {
                patch,
                i,
                first,
                remaining,
                file,
                number,
                raw,
                code: line,
                plain: if line.contains(COMMENT) {
                    Cow::Owned(line.replace(COMMENT, " "))
                } else {
                    Cow::Borrowed(line)
                },
                prev: patch.code(previous),
                prev_raw: patch.raw(previous),
                next: patch.code(i + 1),
                next_raw: patch.raw(i + 1),
                width,
                indent: leading,
                prev_indent,
                here,
            };
            self.metadata(&l);
            if remaining == 0 || line.starts_with('-') {
                continue;
            }
            self.general(&l);
            if !file.has(r"\.(?:h|c|rs|s|S|sh|dtsi|dts)$") {
                continue;
            }
            self.source(&l);
            if !file.has(r"\.(?:h|c|pl|dtsi|dts)$") {
                continue;
            }
            self.indentation(&l);
            if !file.has(r"\.(?:h|c)$") {
                continue;
            }
            self.check_c(l);
        }
    }
    pub fn finish(&mut self) -> Result<bool, u8> {
        self.run.strict = self.reports.strict;
        if self.patch.raw.is_empty()
            || self.opt.mailback && (self.reports.clean() || !self.is_patch)
            || !self.opt.patch && !self.is_patch
        {
            return Err(0);
        }
        if !self.is_patch && !self.input.name.ends_with("cover-letter.patch") {
            self.error(
                "NOT_UNIFIED_DIFF",
                "Does not appear to be a unified-diff format patch",
                "",
            );
        }
        self.finish_mail();
        let clean = self.reports.clean();
        let out = &mut self.run.out;
        self.reports.print(self.opt, &self.input.name, out);
        if !clean && self.opt.fix {
            self.edits.save(
                &self.patch.raw,
                self.opt,
                &self.input.name,
                self.input.file,
                out,
                &mut self.run.err,
            )?;
        }
        if self.opt.quiet == 0 {
            let _ = writeln!(
                out,
                "\n{} {}",
                self.input.title,
                if clean {
                    "has no obvious style problems and is ready for submission."
                } else {
                    "has style problems, please review."
                }
            );
        }
        Ok(clean)
    }
}
