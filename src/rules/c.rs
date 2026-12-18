// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use crate::{
    annotate::Annotator,
    context::{Statement, lines},
    regex::set_types,
};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct CState {
    pub annotation: Annotator,
    pub suppress_through: Option<usize>,
    pub braces: HashSet<usize>,
    pub trailers: HashSet<usize>,
    pub exports: HashMap<usize, bool>,
}
impl Checker<'_> {
    pub(super) fn check_c(&mut self, mut l: Line<'_>) {
        let (line, prev, s) = (l.code, l.prev, l.plain.as_ref());
        if let Some(m) = line.cap(r"^\+.*([[(])\s*$") {
            self.check(
                "OPEN_ENDED_LINE",
                format!("Lines should not end with a '{}'", &m[1]),
                &l.curr(),
            );
        }
        if s.has(r"^\+\{\s*$")
            && let Some(m) = prev.cap(r"^\+(?:(?:(?:$Storage|$Inline)\s*)*\s*$Type\s*)?($Ident)\(")
        {
            self.function = Some(m[1].to_string());
        }
        if s.has(r"^\+\}\s*$") {
            self.function = None;
        }
        if let Some(m) = s.cap(r"^\+([\t]+)(?:}[ \t]*)?else(?:[ \t]*\{)?\s*$") {
            let tabs = format!("+{}\t", &m[1]);
            if let Some(p) = prev.strip_prefix(&tabs)
                && (p.has(r"^break\b")
                    || p.has(r"^return\b")
                        && l.i + 1 < l.patch.code.len()
                        && !l
                            .next
                            .get(1..)
                            .is_some_and(|n| n.starts_with(&format!("{}return", &tabs[1..]))))
            {
                self.warn(
                    "UNNECESSARY_ELSE",
                    "else is not generally useful after a break or return",
                    &l.pair(),
                );
            }
        }
        if let Some(m) = s.cap(r"^\+([\t]+)break\s*;\s*$")
            && let Some(p) = prev
                .strip_prefix(&format!("+{}", &m[1]))
                .and_then(|p| p.cap(r"^(goto|return|break)\b"))
            && self.warn(
                "UNNECESSARY_BREAK",
                format!("break is not useful after a {}", &p[1]),
                &l.pair(),
            )
        {
            self.edits.delete(l.i);
        }
        if l.raw.has(r"^\+.*\$(Revision|Log|Id)") {
            self.warn(
                "CVS_KEYWORD",
                "CVS style keyword markers, these will _not_ be updated",
                &l.curr(),
            );
        }
        if let Some(m) = line.cap(r"\b(__dev(init|exit)(data|const|))\b") {
            self.warn(
                "HOTPLUG_SECTION",
                format!("Using {} is unnecessary", &m[1]),
                &l.curr(),
            );
        }

        let mut stmt = Statement::default();
        if self.c.suppress_through.is_none_or(|n| l.i > n) && l.remaining > 0 && s.has(r".\s*\S") {
            stmt = l.statement(0);
            stmt.normalize();
            if !stmt.text.sub(r";+\s*$", "").contains(['{', ';']) {
                self.c.suppress_through = Some(stmt.next.index);
            }
            self.learn_types(&stmt.text);
        }
        self.check_blocks(&l, &mut stmt);
        let a = self.c.annotation.annotate(
            line,
            l.i + 1,
            self.opt.debug_level("values"),
            &mut self.run.out,
        );
        if !line.starts_with('+') && !line.is_empty() {
            return;
        }
        if line.contains('=')&&line.has(r"^\+\s*(?:$Declare)?([A-Za-z_][A-Za-z\d_]*)\s*=\s*(?:\1|\*\s*\(?\s*&\s*\(?\s*\1\s*\)?\s*\)?)\s*[;,]"){
            self.warn("SELF_ASSIGNMENT","Do not use self-assignments to avoid compiler warnings",&l.curr());
        }
        if prev.starts_with('+')
            && let Some(p) = prev.cap(r"($Lval\s*(?:\.|->))\s*$")
            && let Some(c) = line.cap(r"^\+\s*($Lval)")
        {
            let name = format!("{}{}", &p[1], &c[1]).gsub(r"\s", "");
            self.warn(
                "MULTILINE_DEREFERENCE",
                format!("Avoid multiple line dereference - prefer '{name}'"),
                &l.pair(),
            );
        }
        if line.contains("signed") {
            for m in line
                .caps(r"\b($Declare)\s*(?!char\b|short\b|int\b|long\b)\s*($Ident)?\s*[=,;\[(\)]")
            {
                if let Some(ty) = m[1]
                    .cap(r"^(?:(?:$Storage|$Inline|$Attribute)\s+)*((?:un)?signed)((?:\s*\*)*)\s*$")
                {
                    let (sign, ptr, var) = (ty.get(1), ty[2].trim_ascii_end(), m.get(2));
                    if self.warn(
                        "UNSPECIFIED_INT",
                        format!("Prefer '{sign} int{ptr}' to bare use of '{sign}{ptr}'"),
                        &l.curr(),
                    ) && let Some(re) = self.types.bind(&format!(r"\b{sign}\s*@\s*{var}\b"), ptr)
                    {
                        let new = format!("{sign} int {}{var}", ptr.gsub(r"\s", ""));
                        let edit = &mut self.edits.lines[l.i];
                        *edit = re.replace(edit, new.trim_ascii_end(), false);
                    }
                }
            }
        }
        if self.opt.debug_level("type") > 0 {
            if line.has(r"^.\s*$Declare\s*$") {
                self.error("TEST_TYPE", "TEST: is type", &l.curr());
            } else if self.opt.debug_level("type") > 1
                && let Some(m) = line.cap(r"^.+($Declare)")
            {
                self.error(
                    "TEST_NOT_TYPE",
                    format!("TEST: is not type ({} is)", &m[1]),
                    &l.curr(),
                );
            }
            return;
        }
        if self.opt.debug_level("attr") > 0 {
            if line.has(r"^.\s*$Modifier\s*$") {
                self.error("TEST_ATTR", "TEST: is attr", &l.curr());
            } else if self.opt.debug_level("attr") > 1
                && let Some(m) = line.cap(r"^.+($Modifier)")
            {
                self.error(
                    "TEST_NOT_ATTR",
                    format!("TEST: is not attr ({} is)", &m[1]),
                    &l.curr(),
                );
            }
            return;
        }
        if line.has(r"^.\s*\{")
            && prev.has(r"(?:^|[^=])=\s*$")
            && self.error(
                "OPEN_BRACE",
                "that open brace { should be on the previous line",
                &l.pair(),
            )
            && prev.starts_with('+')
            && l.i > 0
        {
            self.edits.delete(l.i - 1);
            self.edits.delete(l.i);
            self.edits.insert(l.i, l.prev_raw.sub(r"\s*=\s*$", " = {"));
            self.edits.insert(l.i, line.sub(r"^(.\s*)\{\s*", "$1"));
        }
        if let Some(m) = l.raw.cap(r#"^.\s*#\s*include\s+[<"](.*)[">]"#) {
            if m[1].contains("//") {
                self.error(
                    "MALFORMED_INCLUDE",
                    "malformed #include filename",
                    &l.curr(),
                );
            }
            if m[1].starts_with("uapi/") && l.file.has(r"\binclude/uapi/") {
                self.error(
                    "UAPI_INCLUDE",
                    "No #include in ...include/uapi/... should use a uapi/ path prefix",
                    &l.curr(),
                );
            }
        }
        if let Some((left, _)) = line.split_once("//") {
            if self.error("C99_COMMENTS", "do not use C99 // comments", &l.curr())
                && let Some((before, c)) = self.edits.lines[l.i].split_once("//")
            {
                self.edits.lines[l.i] = format!("{before}/* {} */", c.trim_ascii());
            }
            l.code = left;
        }
        self.export_symbol(&l, &stmt);
        self.declarations(&l);
        self.printk(&l);
        self.definition_spacing(&l);
        self.operators(&l, &a);
        self.control(&l, &mut stmt);
        self.camelcase(&l);
        self.macros(&l);
        self.braces(&l);
        self.strings(&l);
        self.kernel(&l, &stmt);
        self.attributes(&l);
        self.calls(&l, &stmt);
        self.functions(&l, &stmt);
        self.allocation(&l, &stmt);
        self.api(&l, &stmt);
        self.permissions(&l, &stmt);
    }

    fn learn_types(&mut self, statement: &str) {
        let s = statement.split('{').next().unwrap_or("");
        let boundary = self.c.annotation.previous == b'E';
        if !s.has(r"(?s)$Ident:\*$|^.\s*$Ident\s*\(|^.\s*else\b") {
            // Upstream's ((?:\s*$Ident)+?) can split one word into several
            // $Ident pieces. Perl memoizes those states; PCRE2 retries them
            // all and stops at its match limit, which reads as no match. Each
            // split ends at a word end the greedy path already tried, and the
            // rest depends only on that end, so atomic pieces give the same
            // match. Likewise only the longest \s*\**\s* run can precede an
            // identifier or "(".
            if boundary&&let Some(m)=s.cap(r"(?s)^.\s*(?:$Storage\s+)?(?:$Inline\s+)?(?:const\s+)?((?>\s*$Ident)+?)\b(?:\s+$Sparse)?\s*+\**+\s*+(?:$Ident|\(\*[^)]*\))(?:\s*$Modifier)?\s*(?:;|=|,|\()"){
                self.possible(&m[1].gsub(r"\s+"," "),'A',s);
            }else if let Some(m)=s.cap(r"(?s)^.(?:$Storage\s+)?(?:$Inline\s+)?(?:const\s+)?($Ident)\b\s*(?!:)"){
                self.possible(&m[1],'B',s);
            }
        }
        if s.contains('(') {
            for m in s.caps(r"(?s)\(($Ident)(?:\s+$Sparse)*[\s*]+\s*\)") {
                self.possible(&m[1], 'C', s);
            }
            if boundary&&let Some(m)=s.cap(r"(?s)^(.(?:typedef\s*)?(?:(?:$Storage|$Inline)\s*)*\s*$Type\s*(?:\b$Ident|\(\*\s*$Ident\))\s*)\("){
                let args=m.after().sub(r"\)[^)]*$","");
                for arg in args.gsub(r"\s*,\s*",",").split(','){
                    if let Some(m)=arg.cap(r"(?s)^(?:const\s+)?($Ident)(?:\s+$Sparse)*\s*\**\s*(:?\b$Ident)?$"){
                        self.possible(&m[1],'D',s);
                    }
                }
            }
        }
    }
    fn possible(&mut self, name: &str, source: char, line: &str) {
        const DENIED: &str = r"^(?:$Modifier|$Storage|$Type|DEFINE_\S+)$|^(?:goto|return|case|else|asm|__asm__|do|#|##|)(?:\s|$)|^(?:typedef|struct|enum)\b";
        let dbg = self.opt.debug_level("possible");
        if dbg > 2 {
            let _ = writeln!(self.run.err, "CHECK<{name}> ({source}:{line})");
        }
        if name.has(DENIED) {
            if dbg > 1 {
                let _ = writeln!(self.run.err, "NOTPOSS: {name} ({source}:{line})");
            }
            return;
        }
        let mut candidate = name.gsub(r"\s*$Storage\s*", "").gsub(r"\s*$Sparse\s*", "");
        if candidate.trim_ascii().is_empty() {
            return;
        }
        let mut changed = false;
        if candidate.has(r"\s") {
            candidate = candidate.gsub(r"\s*$Type\s*", "");
            for modifier in candidate.split_ascii_whitespace() {
                if !modifier.has(DENIED) {
                    if dbg > 0 {
                        let _ = writeln!(
                            self.run.err,
                            "MODIFIER: {modifier} ({candidate}) ({source}:{line})"
                        );
                    }
                    changed |= self.types.modifiers.insert(modifier.to_string());
                }
            }
        } else {
            if dbg > 0 {
                let _ = writeln!(self.run.err, "POSSIBLE: {candidate} ({source}:{line})");
            }
            changed = self.types.extra.insert(candidate);
        }
        if changed {
            set_types(self.types.clone());
        }
    }

    fn export_symbol(&mut self, l: &Line<'_>, stmt: &Statement) {
        let next = stmt.following_line(l.patch);
        if !stmt.text.is_empty()
            && !self.c.exports.contains_key(&next)
            && let Some(m) = l.patch.code(next).cap(r"EXPORT_SYMBOL.*\((.*)\)")
        {
            let name = m[1].cap(r"^\s*($Ident)").map_or(m.get(1), |m| m.get(1));
            let s = &stmt.text;
            let valid = s.has(r"\n.}\s*$")
                || s.cap(r"^(?:.\s*}\s*\n)?.([A-Z_]+)\s*\(\s*($Ident)")
                    .is_some_and(|m| name.contains(&format!("_{}", &m[2])))
                || self.types.bind(r"^.(?:DEFINE_$Ident|DECLARE_$Ident|LIST_HEAD)\(@\)|^.(?:$Storage\s+)?$Type\s*\(\s*\*\s*@\s*\)\s*\(|\b@(?:\s+$Attribute)*\s*(?:;|=|\[|\()",name).is_some_and(|re|re.is_match(s));
            self.c.exports.insert(next, !valid);
        }
        if l.prev.has(r"^.\s*$") && l.code.has(r"EXPORT_SYMBOL.*\((.*)\)") {
            self.c.exports.entry(l.i).or_insert(true);
        }
        if self.c.exports.get(&l.i) == Some(&true) {
            self.warn(
                "EXPORT_SYMBOL",
                "EXPORT_SYMBOL(foo); should immediately follow its function/variable",
                &l.curr(),
            );
        }
    }

    fn check_blocks(&mut self, l: &Line<'_>, stmt: &mut Statement) {
        let line = l.code;
        if line.has(r"\bswitch\s*\(.*\)") {
            let mut errors = String::new();
            let mut sep = "";
            for row in l.block(b'{', true, 0).raw.iter().skip(1) {
                if row.has(r"^\+\s*(case\s+|default:)") && indent(row, self.opt.tab) != l.indent {
                    let _ = writeln!(errors, "{sep}{row}");
                    sep = "";
                } else {
                    sep = "[...]\n";
                }
            }
            if !errors.is_empty() {
                self.error(
                    "SWITCH_CASE_INDENT_LEVEL",
                    "switch and case should be at the same indent",
                    &format!("{}{errors}", l.curr()),
                );
            }
        }
        if line.has(r"^.\s*#") {
            return;
        }
        if let Some(m) = line
            .cap(r"(.*)\b((?:if|while|for|switch|(?:[a-z_]+|)for_each[a-z_]+)\s*\(|do\b|else\b)")
        {
            let parens = l.block(b'(', false, 0);
            if line.has(r"^\+\t{6,}") {
                self.warn(
                    "DEEP_INDENTATION",
                    "Too many leading tabs - consider code refactoring",
                    &l.curr(),
                );
            }
            let ctx = parens.raw.join("\n");
            let n = parens.after;
            if !ctx.contains('{') && l.patch.code(n).has(r"^\+\s*\{") {
                self.error(
                    "OPEN_BRACE",
                    "that open brace { should be on the previous line",
                    &format!("{}\n{ctx}\n{}\n", l.here, l.patch.raw(n)),
                );
            }
            if parens.level == 0
                && !m[0].has(r"}\s*while\s*\($")
                && ctx.has(r"\)\s*;\s*$")
                && indent(l.patch.code(n), self.opt.tab) > l.indent
            {
                self.warn(
                    "TRAILING_SEMICOLON",
                    "trailing semicolon indicates no statements, indent implies otherwise",
                    &format!("{}\n{ctx}\n{}\n", l.here, l.patch.raw(n)),
                );
            }
        }
        if line.has(r"\b(?:(?:if|while|for|(?:[a-z_]+|)for_each[a-z_]+)\s*\(|(?:do|else)\b)")
            && !line.has(r"}\s*while\s*")
        {
            if stmt.text.is_empty() {
                *stmt = l.statement(0);
            }
            self.conditional_indent(l, stmt);
        }
    }
    fn conditional_indent(&mut self, l: &Line<'_>, stmt: &Statement) {
        let mut offset = lines(&stmt.cond) - 1;
        let mut body = stmt.body().replace(COMMENT, " ").gsub(r"(?s)\n.", "\n");
        while body.contains("\\\n") && body.has(r"\n\s+\\\n") {
            offset += body.caps(r"\n\s+\\\n").len();
            body = body.gsub(r"\n\s+\\\n", "\n");
        }
        body = body.sub(r"^.*\bdo\b", "").sub(r"^\s*\{", "");
        if body.has(r"^\s*\\") {
            body = body.sub(r"^\s*\\", "");
        } else if l.prev.has(r"^.\s*#\s*define\s|\\\s*$") {
            return;
        }
        let Some(m) = body.cap(r"^\s*?\n") else {
            return;
        };
        let mut s = m.after();
        offset += 1;
        let mut continued = false;
        loop {
            if s.has(r"^\s*#\s*(?:else|elif)") {
                return;
            }
            if (continued || s.has(r"^\s*?\n|^\s*#|^\s*$Ident\s*:"))
                && let Some((head, tail)) = s.split_once('\n')
            {
                continued = head.ends_with('\\');
                s = tail;
                offset += 1;
            } else {
                break;
            }
        }
        let Some(target) = l.patch.lines_from(l.i).nth(offset) else {
            return;
        };
        if s.is_empty() || !stmt.text.starts_with('+') && !target.starts_with('+') {
            return;
        }
        let tab = self.opt.tab;
        let n = columns(&s[..s.len() - s.trim_ascii_start().len()], tab);
        if !n.is_multiple_of(tab)
            || n < l.indent
            || n == l.indent && !s.has(r"^\s*(?:}|\{|else\b)")
            || n > l.indent.saturating_add(tab)
        {
            let skip = if offset > 1 { "[...]\n" } else { "" };
            self.warn(
                "SUSPECT_CODE_INDENT",
                format!(
                    "suspect code indent for conditional statements ({}, {n})",
                    l.indent
                ),
                &format!("{}{skip}{target}\n", l.curr()),
            );
        }
    }
}
