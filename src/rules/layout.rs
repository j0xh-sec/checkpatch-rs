// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use crate::text::tabify;
impl Checker<'_> {
    pub(super) fn source(&mut self, l: &Line<'_>) {
        let (raw, line) = (l.raw, l.code);
        if l.number != self.license_line
            && raw.has(r"\bSPDX-License-Identifier:")
            && line.as_bytes().get(1) == Some(&(COMMENT as u8))
        {
            self.warn(
                "SPDX_LICENSE_TAG",
                format!(
                    "Misplaced SPDX-License-Identifier tag - use line {} instead",
                    self.license_line
                ),
                &l.curr(),
            );
        }
        if raw.has(r"\bSPDX-.*:") && !raw.has(r"\bSPDX-(?:License-Identifier|FileCopyrightText):") {
            self.warn("SPDX_LICENSE_TAG", "Disallowed SPDX tag", &l.curr());
        }
        if line.starts_with('+')
            && l.width as i64 > self.opt.max_line
            && self.opt.visible("LONG_LINE")
        {
            self.length(l);
        }
        if line.starts_with('+')
            && l.next.starts_with("\\ No newline at end of file")
            && self.warn(
                "MISSING_EOF_NEWLINE",
                "adding a line without newline at end of file",
                &l.curr(),
            )
        {
            self.edits.delete(l.i + 1);
        }
        if l.file.ends_with(".S")
            && line.has(r"^\+\s*(?:[A-Z]+_)?SYM_[A-Z]+_(?:START|END)(?:_[A-Z_]+)?\s*\(\s*\.L")
        {
            self.warn("AVOID_L_PREFIX","Avoid using '.L' prefixed local symbol names for denoting a range of code via 'SYM_*_START/END' annotations; see Documentation/core-api/asm-annotations.rst",&l.curr());
        }
    }
    fn length(&mut self, l: &Line<'_>) {
        let line = l.code;
        let limit = self.opt.max_line;
        let fits = |pos| columns(line.get(1..pos).unwrap_or(""), self.opt.tab) as i64 <= limit;
        if line.cap(r#"^\+\s*$logFunctions\s*\(\s*(?:(?:KERN_\S+\s*|[^"]*))?($String\s*(?:|,|\)\s*;)\s*)$"#).is_some_and(|m|fits(m.s(1)))
           ||line.has(r"^\+\s*$String\s*(?:\s*|,|\)\s*;)\s*$|^\+\s*#\s*define\s+\w+\s+$String$|^\+.*\bEFI_GUID\s*\(|^\+\s*(?:\w+)?\s*DEFINE_PER_CPU")
           ||l.raw.has(r"(?i)^\+.*\b[a-z][\w.+\-]*://\S+"){return;}
        let kind = if line.cap(r"($;[\s$;]*)$").is_some_and(|m| fits(m.s(1))) {
            "LONG_LINE_COMMENT"
        } else if l
            .plain
            .cap(r"\s*($String(?:\s*(?:\\|,\s*|\)\s*;\s*))?)$")
            .is_some_and(|m| fits(m.s(1)))
        {
            "LONG_LINE_STRING"
        } else {
            "LONG_LINE"
        };
        self.emit(
            self.file_level(Warning),
            kind,
            format!("line length of {} exceeds {limit} columns", l.width),
            &l.curr(),
        );
    }

    fn fix_indent(&mut self, i: usize) {
        let line = &mut self.edits.lines[i];
        if let Some(m) = line.cap(r"^\+([ \t]+)") {
            line.replace_range(m.s(1)..m.e(1), &tabify(&m[1], self.opt.tab));
        }
    }
    pub(super) fn indentation(&mut self, l: &Line<'_>) {
        let (raw, line, s, prev, i) = (l.raw, l.code, l.plain.as_ref(), l.prev, l.i);
        if raw.has(r"^\+\s* \t\s*\S|^\+\s*        \s*") {
            self.reports.cleaners = true;
            if self.error(
                "CODE_INDENT",
                "code indent should use tabs where possible",
                &l.vet(),
            ) {
                self.fix_indent(i);
            }
        }
        if raw.starts_with('+')
            && raw.contains(" \t")
            && self.warn("SPACE_BEFORE_TAB", "please, no space before tabs", &l.vet())
        {
            let fixed = &mut self.edits.lines[i];
            for m in fixed
                .caps(r" +\t")
                .into_iter()
                .map(|m| (m.start(), m.end()))
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
            {
                fixed.replace_range(m.0..m.1, &"\t".repeat(1 + (m.1 - m.0 - 1) / self.opt.tab));
            }
        }
        if let Some(m) = s.cap(r"^\+\s+($Assignment)[^=]") {
            let op = m.get(1);
            if self.check(
                "ASSIGNMENT_CONTINUATIONS",
                format!("Assignment operator '{op}' should be on the previous line"),
                &l.pair(),
            ) && l.prev_raw.starts_with('+')
                && i > 0
            {
                let _ = write!(self.edits.lines[i - 1], " {op}");
                self.edits.sub(i, r"^(\+\s+)$Assignment\s*", "$1");
            }
        }
        if let Some(m) = raw.cap(r"^\+\s*(&&|\|\|)")
            && self.check(
                "LOGICAL_CONTINUATIONS",
                "Logical continuations should be on the previous line",
                &l.pair(),
            )
            && l.prev_raw.starts_with('+')
            && i > 0
        {
            let pos = prev
                .trim_end_matches(|c: char| c.is_ascii_whitespace() || c == COMMENT)
                .len();
            if let Some(tail) = l.prev_raw.get(pos..) {
                let fixed = &mut self.edits.lines[i - 1];
                if fixed.ends_with(tail) {
                    fixed.insert_str(fixed.len() - tail.len(), &format!(" {}", &m[1]));
                }
            }
            self.edits.sub(i, r"^(\+\s*)(?:&&|\|\|)\s*", "$1");
        }
        if let Some(m)=s.cap(r"^\+\t+( +)(?:$c90_Keywords\b|\{\s*$|\}\s*(?:else\b|while\b|\s*$)|$Declare\s*$Ident\s*[;=])")
          &&m[1].len()%self.opt.tab!=0&&self.warn("TABSTOP","Statements should start on a tabstop",&l.curr()){
            self.edits.sub(i,r"(^\+\t+) +",&format!("$1{}","\t".repeat(m[1].len()/self.opt.tab)));
        }
        if prev.trim_ascii_end().ends_with([',','&','|'])
          &&prev.has(r"^\+([ \t]*)((?:$c90_Keywords(?:\s+if)\s*)|(?:$Declare\s*)?(?:$Ident|\(\s*\*\s*$Ident\s*\))\s*|(?:\*\s*)*$Lval\s*=\s*$Ident\s*)\(.*(&&|\|\||,)\s*$"){
            self.align(l);
        }
        if line.contains(')')
            && line
                .cap(r"^\+(.*)\(\s*$Type\s*\)([ \t]++)(?![={]|\\$|$Attribute|__attribute__)")
                .is_some_and(|m| !m[1].has(r"\b(?:sizeof|__alignof__)\s*$"))
            && self.check("SPACING", "No space is necessary after a cast", &l.curr())
        {
            self.edits.sub(i, r"(\(\s*$Type\s*\))[ \t]+", "$1");
        }
        self.block_comments(l);
        self.blank_lines(l);
        if raw.starts_with("+ ")
            && !line.has(r"^\+ *(?:$;|#|$Ident:)")
            && self.warn(
                "LEADING_SPACE",
                "please, no spaces at the start of a line",
                &l.vet(),
            )
        {
            self.fix_indent(i);
        }
    }
    fn align(&mut self, l: &Line<'_>) {
        let Some(m) = l.prev.cap(r"^\+(\t*)(.*)$") else {
            return;
        };
        let tabs = m.get(1);
        let rest = m.get(2);
        let mut stack = Vec::new();
        for (n, c) in rest.bytes().enumerate() {
            match c {
                b'(' => stack.push(n),
                b')' => {
                    stack.pop();
                }
                _ => {}
            }
        }
        let Some(&index) = stack.last() else {
            return;
        };
        let pos = columns(&rest[..index], self.opt.tab) + 1;
        let Some(cur) = l.code.cap(r"^[ +]([ \t]*)") else {
            return;
        };
        let tab = self.opt.tab;
        let good = format!("{tabs}{}{}", "\t".repeat(pos / tab), " ".repeat(pos % tab));
        if cur.get(1) != good
            && cur
                .get(1)
                .strip_prefix(tabs)
                .is_none_or(|tail| tail.len() != pos || !tail.trim_matches(' ').is_empty())
            && self.check(
                "PARENTHESIS_ALIGNMENT",
                "Alignment should match open parenthesis",
                &l.pair(),
            )
            && l.code.starts_with('+')
        {
            self.edits.sub(l.i, r"^\+[ \t]*", &format!("+{good}"));
        }
    }
    fn block_comments(&mut self, l: &Line<'_>) {
        let prev = l.prev_raw;
        let old = l.prev.has(r"$;[ \t]*$");
        let start = prev.has(r"^\+.*?/\*") && !prev.has(r"\*/[ \t]*$");
        let star = l.raw.has(r"^\+[ \t]*\*");
        if old && start && l.raw.starts_with('+') && !star {
            self.warn(
                "BLOCK_COMMENT_STYLE",
                "Block comments use * on subsequent lines",
                &l.pair(),
            );
        }
        if l.raw.has(r"^\+[ \t]*.+\*/[ \t]*$")
            && !l.raw.has(r"^\+(?:[ \t]*\*/|.*/\*.*\*/|.*\*{2,}/)[ \t]*$")
        {
            self.warn(
                "BLOCK_COMMENT_STYLE",
                "Block comments use a trailing */ on a separate line",
                &l.curr(),
            );
        }
        if old
            && l.code.has(r"^\+[ \t]*$;")
            && star
            && (start || prev.has(r"^\+[ \t]*\*"))
            && let Some(m) = prev
                .cap(r"^\+([ \t]*/?)\*")
                .or_else(|| prev.cap(r"^\+(.*/?)\*"))
            && columns(&m[1], self.opt.tab) != l.indent
        {
            self.warn(
                "BLOCK_COMMENT_STYLE",
                "Block comments should align the * on each line",
                &l.pair(),
            );
        }
    }
    fn blank_lines(&mut self, l: &Line<'_>) {
        let (prev, line, s, i) = (l.prev, l.code, l.plain.as_ref(), l.i);
        if prev.has(r"^[+ ]};?\s*$")&&line.starts_with('+')&&
            !line.has(r"^\+(?:[a-z_]*init|\s*(?:$|EXPORT_SYMBOL|early_param|ALLOW_ERROR_INJECTION|(?i:MODULE_)|#\s*(?:end|elif|else)|(?:static\s+)?[A-Z_]*ATTR|DECLARE|NOKPROBE_SYMBOL|builtin_\w*driver|__setup))")
            &&self.check("LINE_SPACING","Please use a blank line after function/struct/union/enum declarations",&l.pair()){
            self.edits.insert(i,"+");
        }
        if prev.has(r"^[+ ]\s*$") && line.has(r"^\+\s*$") && self.last_blank != i.checked_sub(1) {
            if self.check(
                "LINE_SPACING",
                "Please don't use multiple blank lines",
                &l.pair(),
            ) {
                self.edits.delete(i);
            }
            self.last_blank = Some(i);
        }
        if let Some(m) = prev.cap(r"\+(\s+)\S")
            && s.strip_prefix('+')
                .and_then(|s| s.strip_prefix(m.get(1)))
                .is_some_and(|tail| tail.has(r"^\S"))
        {
            let pl = prev.gsub(r"\b(?:$Attribute|$Sparse)\b", "");
            let sl = s.gsub(r"\b(?:$Attribute|$Sparse)\b", "");
            let declaration = |s: &str| {
                s.has(r"^\+\s+$Declare\s*$Ident\s*[=,;:\[]")
                ||s.has(r"^\+\s+$Declare\s*\(\s*\*\s*$Ident(?:\s*\[\s*(?:$Ident|$Constant)?\s*\])?\s*\)\s*[=,;:\[(]")
                ||s.has(r"^\+\s+$Ident(?:\s+|\s*\*\s*)$Ident\s*[=,;\[]|^\+\s+$declaration_macros")
            };
            if declaration(&pl)&&!pl.has(r"^\+\s+$c90_Keywords\b|(?:$Compare|$Assignment|$Operators)\s*$|(?:\{\s*|\\)$")&&!declaration(&sl)
              &&!sl.has(r#"^\+\s+(?:(?:static\s+)?(?:const\s+)?(?:union|struct|enum|typedef)\b|$|[{}.#"?:(\[]|$Ident\s*:\s*\d+\s*[,;]|\(?\s*(?:$Compare|$Assignment|$Operators))"#)
              &&self.warn("LINE_SPACING","Missing a blank line after declarations",&l.pair()){
                self.edits.insert(i,"+");
            }
        }
    }
}
