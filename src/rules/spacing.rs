// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use crate::{annotate::Annotation, text::blank};

const OPS: &str = r"<<=|>>=|<=|>=|==|!=|\+=|-=|\*=|/=|%=|\^=|\|=|&=|=>|->|<<|>>|<|>|=|!|~|&&|\|\||,|\^|\+\+|--|&|\||\+|-|\*|/|%|\?:|\?|:|;";

fn left_context(prefix: &str, fragment: &str) -> char {
    if prefix.trim_ascii().is_empty() {
        return 'E';
    }
    match fragment.as_bytes().last().copied() {
        None => 'O',
        Some(b'[' | b'(') => 'B',
        Some(0x1c) => 'C',
        Some(c) if c.is_ascii_whitespace() => 'W',
        _ => 'V',
    }
}
fn right_context(fragment: Option<&str>) -> char {
    let Some(s) = fragment else { return 'E' };
    if s.trim_ascii_start() == "\\" {
        return 'E';
    }
    match s.as_bytes().first().copied() {
        None => 'O',
        Some(b')' | b']' | b';') => 'B',
        Some(0x1c) => 'C',
        Some(c) if c.is_ascii_whitespace() => 'W',
        _ => 'V',
    }
}

impl Checker<'_> {
    pub(super) fn operators(&mut self, l: &Line<'_>, annotation: &Annotation) {
        let (line, i) = (l.code, l.i);
        if line.contains('[') {
            for m in line.caps(r"(.*?\s)\[") {
                let prefix = m.get(1);
                if !prefix.has(r"$Type\s+$")
                    && (m.s(1) != 0 || !prefix.has(r"^.\s+$"))
                    && !prefix.has(r"[{,:]\s+$")
                    && self.error(
                        "BRACKET_SPACE",
                        "space prohibited before open square bracket '['",
                        &l.curr(),
                    )
                {
                    self.edits.sub(i, r"^(\+.*?)\s+\[", "$1[");
                }
            }
        }
        if line.contains('(') {
            for m in line.caps(r"($Ident)\s+\(") {
                let name = m.get(1);
                let ctx = &line[..m.e(1)];
                if matches!(
                    name,
                    "if" | "for"
                        | "while"
                        | "switch"
                        | "return"
                        | "case"
                        | "volatile"
                        | "__volatile__"
                        | "__attribute__"
                        | "format"
                        | "__extension__"
                        | "asm"
                        | "__asm__"
                        | "scoped_guard"
                ) || m.before().has(r"^.\s*#\s*define\s*$")
                    || ctx.has(r"^.\s*#\s*elif\s*$|$Type$")
                {
                    continue;
                }
                if self.warn(
                    "SPACING",
                    "space prohibited between function name and open parenthesis '('",
                    &l.curr(),
                ) {
                    self.edits.replace(i, m.get(0), &format!("{name}("));
                }
            }
        }
        if !line.has(r"#\s*include") && self.opt.visible("SPACING") {
            self.operator_spaces(l, annotation);
        }
        if line.has(r"^\+.*\S\s+;\s*$")
            && self.warn("SPACING", "space prohibited before semicolon", &l.curr())
        {
            self.edits.lines[i] = self.edits.lines[i].gsub(r"(?<=.\S)\s+;", ";");
        }
        if line.contains('=') && line.has(r"^.\s*$Lval\s*=\s*$Lval\s*=(?!=)") {
            self.check(
                "MULTIPLE_ASSIGNMENTS",
                "multiple assignments should be avoided",
                &l.curr(),
            );
        }
        if (line.has(r"\(.*\)\{") && !line.has(r"\($Type\)\{") || line.has(r"\b(?:else|do)\{"))
            && self.error(
                "SPACING",
                "space required before the open brace '{'",
                &l.curr(),
            )
        {
            self.edits.sub(i, r"^(\+.*(?:do|else|\)))\{", "$1 {");
        }
        if line.has(r"}(?![,;)}])\S")
            && self.error(
                "SPACING",
                "space required after that close brace '}'",
                &l.curr(),
            )
        {
            self.edits.sub(i, r"}((?![,;)])\S)", "} $1");
        }
        if line.has(r"\[\s")
            && !line.has(r"\[\s*$")
            && self.error(
                "SPACING",
                "space prohibited after that open square bracket '['",
                &l.curr(),
            )
        {
            self.edits.sub(i, r"\[\s+", "[");
        }
        if line.has(r"\s\]")
            && self.error(
                "SPACING",
                "space prohibited before that close square bracket ']'",
                &l.curr(),
            )
        {
            self.edits.sub(i, r"\s+\]", "]");
        }
        if line.has(r"\(\s")
            && !line.has(r"\(\s*(?:\\)?$|for\s*\(\s+;")
            && self.error(
                "SPACING",
                "space prohibited after that open parenthesis '('",
                &l.curr(),
            )
        {
            self.edits.sub(i, r"\(\s+", "(");
        }
        if line.has(r"\s+\)")
            && !line.has(r"^.\s*\)|for\s*\(.*;\s+\)|:\s+\)")
            && self.error(
                "SPACING",
                "space prohibited before that close parenthesis ')'",
                &l.curr(),
            )
        {
            self.edits.sub(i, r"\s+\)", ")");
        }
    }

    fn operator_spaces(&mut self, l: &Line<'_>, annotation: &Annotation) {
        let text = format!(" {}", l.code.get(1..).unwrap_or(""));
        let ops = text.caps(OPS);
        if ops.is_empty() {
            return;
        }
        let mut fixed = String::new();
        let mut changed = false;
        let mut trim_next = false;
        let mut space_after_comma = false;
        let strict = self.reports.strict;
        let mut last = 0;
        for (n, m) in ops.iter().enumerate() {
            let op = m.get(0);
            let before = m.before();
            let after = m.after();
            let next = ops.get(n + 1).map_or(text.len(), |item| item.start());
            let right = if after.is_empty() {
                None
            } else {
                after.get(..next - m.end())
            };
            let a = left_context(before, &text[last..m.start()]);
            let c = right_context(right);
            let value = annotation
                .values
                .get(m.start() + 1)
                .copied()
                .unwrap_or(b'_');
            let variant = annotation.variants.get(m.start()).copied().unwrap_or(b'_');
            let raw = l.raw.get(last..m.start()).unwrap_or("");
            let raw = if trim_next {
                raw.trim_ascii_start()
            } else {
                raw
            };
            let (mut trim_left, mut add_left, mut add_right) = (false, false, false);
            trim_next = false;
            let mut report = |level, why: &str| {
                let ctx = format!("{}{}^\n", l.curr(), blank(before));
                self.emit(
                    level,
                    "SPACING",
                    format!("{why} '{op}' (ctx:{a}x{c})"),
                    &ctx,
                )
            };
            let last_comma = space_after_comma;
            space_after_comma = false;
            if value != b'V'
                && before.ends_with(|c: char| c.is_ascii_whitespace())
                && after.has(r"^\s*[,)]")
            {
                // Operators can be macro parameters.
            } else if op == ";" {
                if !"WEBC".contains(c) && !after.starts_with(['\\', ';']) {
                    add_right = report(Error, "space required after that");
                }
            } else if op == ":" && variant == b'B' || op == "*" && variant == b'_' {
                // A bitfield or a declarator.
            } else if op == "->" {
                if (a == 'W' || c == 'W') && report(Error, "spaces prohibited around that") {
                    trim_left = true;
                    trim_next = true;
                }
            } else if op == "," {
                if a == 'W' {
                    trim_left = report(Error, "space prohibited before that");
                }
                if !"WEC".contains(c) && !after.starts_with('}') {
                    add_right = report(Error, "space required after that");
                    space_after_comma = add_right;
                }
            } else if matches!(op, "!" | "~")
                || matches!(op, "*" | "-" | "&" | "&&") && variant == b'U'
            {
                if !"WEBC".contains(a)
                    && !before.has(r"(?:\)|!|~|\*|-|&|\||\+\+|--|\{)$")
                    && report(Error, "space required before that")
                    && !last_comma
                {
                    add_left = true;
                }
                if c == 'W'
                    && !(op == "*" && after.has(r"\s*$Modifier\b"))
                    && report(Error, "space prohibited after that")
                {
                    add_left = false;
                    trim_next = true;
                }
            } else if matches!(op, "++" | "--") {
                if !("WEOBC".contains(a) && c != 'W' || a != 'W' && "WOBEC".contains(c)) {
                    add_right = report(Error, "space required one side of that");
                }
                if a == 'W'
                    && ("BE".contains(c) || after.starts_with(';'))
                    && report(Error, "space prohibited before that")
                {
                    trim_left = true;
                    add_right = false;
                }
                if a == 'E' && c == 'W' && report(Error, "space prohibited after that") {
                    trim_next = true;
                    add_right = false;
                }
            } else if matches!(
                op,
                "<<" | ">>" | "&" | "^" | "|" | "+" | "-" | "*" | "/" | "%"
            ) {
                let both = if strict {
                    if right.is_some() {
                        !("EW".contains(a) && "EW".contains(c))
                            && report(Check, "spaces preferred around that")
                    } else {
                        if !(a == 'W' && "OE".contains(c))
                            && report(Check, "space preferred before that")
                        {
                            trim_left = true;
                            add_left = true;
                        }
                        false
                    }
                } else {
                    (a == 'W' && !"WCE".contains(c) || c == 'W' && !"WCE".contains(a))
                        && report(Error, "need consistent spacing around")
                };
                if both {
                    trim_left = true;
                    add_left = true;
                    add_right = true;
                    trim_next = true;
                }
            } else if op == ":" && matches!(variant, b'C' | b'L') {
                if a == 'W' && !l.file.ends_with(".lds.h") {
                    trim_left = report(Error, "space prohibited before that");
                }
            } else if !("EWC".contains(a) && "CWE".contains(c)
                || op == "<" && after.has(r"^\S+@\S+>")
                || op == ">" && before.has(r"<\S+@\S+$")
                || op == ":" && (before.ends_with(':') || after.starts_with(':')))
            {
                let level = if matches!(op, "?:" | "?" | ":") && a == 'V' && c == 'V' {
                    Check
                } else {
                    Error
                };
                if report(level, "spaces required around that") {
                    trim_left = true;
                    add_left = true;
                    add_right = true;
                    trim_next = true;
                }
            }
            if self.opt.fix {
                changed |= trim_left || trim_next || add_left || add_right;
                fixed.push_str(if trim_left { raw.trim_ascii_end() } else { raw });
                if add_left {
                    fixed.push(' ');
                }
                fixed.push_str(op);
                if add_right {
                    fixed.push(' ');
                }
            }
            last = m.end();
        }
        if changed {
            let rest = l.raw.get(last..text.len()).unwrap_or("");
            fixed.push_str(if trim_next {
                rest.trim_ascii_start()
            } else {
                rest
            });
            self.edits.lines[l.i] = fixed;
        }
    }
}
