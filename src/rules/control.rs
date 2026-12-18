// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use crate::context::deparenthesize;
use crate::context::{Statement, block_size, lines, statement_lines};

impl Checker<'_> {
    pub(super) fn control(&mut self, l: &Line<'_>, stmt: &mut Statement) {
        let (line, s, i) = (l.code, l.plain.as_ref(), l.i);
        if line.contains('(') {
            for m in line.caps(r"(?:[^&]&\s*|\*)\(\s*($Ident\s*(?:$Member\s*)+)\s*\)") {
                if self.check(
                    "UNNECESSARY_PARENTHESES",
                    format!("Unnecessary parentheses around {}", &m[1]),
                    &l.curr(),
                ) && let Some(re) = self.types.bind(r"\(\s*@\s*\)", &m[1])
                    && let Some(paren) = re.find(&self.edits.lines[i])
                {
                    let range = paren.start()..paren.end();
                    self.edits.lines[i].replace_range(range, &m[1]);
                }
            }
            if let Some(m) = line.cap(r"(\bif\s*|)(\(\s*$Ident\s*(?:$Member\s*)+\))[ \t]*\(")
                && !m[1].starts_with("if")
                && self.check(
                    "UNNECESSARY_PARENTHESES",
                    format!("Unnecessary parentheses around function pointer {}", &m[2]),
                    &l.curr(),
                )
            {
                self.edits
                    .replace(i, &m[2], &deparenthesize(&m[2]).gsub(r"\s", ""));
            }
            if !l.file.starts_with("drivers/staging/")
                && let Some(m) = stmt.text.cap(r"(^.\s*if\s*($balanced_parens))")
            {
                let test = &m[2][1..m[2].len() - 1];
                for found in test.caps(
                    r"(?:^|[^\w&!~])+\s*\(\s*([&!~]?\s*$Lval\s*(?:$Compare\s*$FuncArg)?)\s*\)",
                ) {
                    if found[1].has(r"^\s*\w+\s*$") {
                        continue;
                    }
                    let mut ctx = format!("{}\n", l.here);
                    for row in l.patch.lines_from(i).take(lines(&m[1])) {
                        let _ = writeln!(ctx, "{row}");
                        if row.has(r"^[ +].*\{") {
                            break;
                        }
                    }
                    self.check(
                        "UNNECESSARY_PARENTHESES",
                        format!("Unnecessary parentheses around '{}'", &found[1]),
                        &ctx,
                    );
                }
            }
        }
        if s.has(r"^.\s+[A-Za-z_][A-Za-z\d_]*:(?!\s*\d+)")
            && !s.has(r"^. [A-Za-z\d_][A-Za-z\d_]*:|^.\s+default:")
            && self.warn("INDENTED_LABEL", "labels should not be indented", &l.curr())
        {
            self.edits.sub(i, r"^(.)\s+", "$1");
        }
        if stmt.text.contains(',')&&stmt.text.has(r"^\+\s*(?:$Lval\s*$Assignment\s*)?$FuncArg\s*,\s*(?:$Lval\s*$Assignment\s*)?$FuncArg\s*;\s*$"){
            self.warn("SUSPECT_COMMA_SEMICOLON","Possible comma where semicolon could be used",&l.context(stmt.count()));
        }
        if let Some(m) = stmt.text.cap(r"^.\s*return(\s*)\(") {
            if let Some(v) = stmt.text.cap(r"^.\s*return\s*($balanced_parens)\s*;\s*$") {
                if deparenthesize(&v[1]).has(r"^\s*$FuncArg\s*(?:\?|$)") {
                    self.error(
                        "RETURN_PARENTHESES",
                        "return is not a function, parentheses are not required",
                        &l.curr(),
                    );
                }
            } else if m[1].is_empty() {
                self.error(
                    "SPACING",
                    "space required before the open parenthesis '('",
                    &l.curr(),
                );
            }
        }
        if s.has(r"^[ +]}\s*$")
            && l.prev.has(r"^\+\treturn\s*;\s*$")
            && i >= 2
            && l.patch.code(i - 2).starts_with([' ', '+'])
            && !l.patch.code(i - 2).has(r"^[ +]\s*$Ident\s*:")
        {
            self.warn(
                "RETURN_VOID",
                "void function return statements are not generally useful",
                &l.pair(),
            );
        }
        if let Some(m) = line.cap(r"\bif\s*((?:\(\s*){2,})") {
            let count = m[1].matches('(').count();
            if let Some(c) = m
                .after()
                .cap(r"^$LvalOrFunc\s*($Compare)\s*$LvalOrFunc((?:\s*\))+)")
                && c[8].matches(')').count() >= count
            {
                let hint = if c.get(4) == "==" {
                    " - maybe == should be = ?"
                } else {
                    ""
                };
                self.warn(
                    "UNNECESSARY_PARENTHESES",
                    format!("Unnecessary parentheses{hint}"),
                    &l.curr(),
                );
            }
        }
        if line.contains(['<', '>', '='])
            && let Some(m) =
                line.cap(r"^\+(.*)\b($Constant|[A-Z_][A-Z0-9_]*)\s*($Compare)\s*($LvalOrFunc)")
            && !m[1].has(r"(?:$Operators|\.)\s*$")
            && !m[4].has(r"^(?:Constant|[A-Z_][A-Z0-9_]*)$")
            && self.warn(
                "CONSTANT_COMPARISON",
                "Comparisons should place the constant on the right side of the test",
                &l.curr(),
            )
        {
            let rev = match m.get(3) {
                "<" => ">",
                "<=" => ">=",
                ">" => "<",
                ">=" => "<=",
                other => other,
            };
            let fixed = &mut self.edits.lines[i];
            if let Some(c) = fixed
                .caps(r"\(\s*($Constant|[A-Z_][A-Z0-9_]*)\s*$Compare\s*($LvalOrFunc)\s*\)")
                .into_iter()
                .find(|c| c[1] == m[2] && c[2].trim_ascii() == m[4].trim_ascii())
            {
                fixed.replace_range(c.start()..c.end(), &format!("({} {rev} {})", &m[4], &m[2]));
            }
        }
        if let Some(m) = s.cap(r"\breturn(?:\s*\(+\s*|\s+)(E[A-Z]+)(?:\s*\)+\s*|\s*)[;:,]")
            && !matches!(m.get(1), "EOF" | "ERROR")
            && !m[1].starts_with("EPOLL")
        {
            self.warn(
                "USE_NEGATIVE_ERRNO",
                format!(
                    "return of an errno should typically be negative (ie: return -{})",
                    &m[1]
                ),
                &l.curr(),
            );
        }
        if line.has(r"\b(if|while|for|switch)\(")
            && self.error(
                "SPACING",
                "space required before the open parenthesis '('",
                &l.curr(),
            )
        {
            self.edits.sub(i, r"\b(if|while|for|switch)\(", "$1 (");
        }
        if line.has(r"do\s*(?!\{)") {
            if stmt.text.is_empty() {
                *stmt = l.statement(0);
            }
            let next = l.patch.statement(stmt.next).text.gsub(r"\n.", "\n ");
            if next.has(r"^\s*while\b") {
                let offset = next[..next.len() - next.trim_ascii_start().len()]
                    .matches('\n')
                    .count();
                self.c.trailers.insert(stmt.next.index + offset);
            }
        }
        if !self.c.trailers.contains(&i)
            && !stmt.text.is_empty()
            && line.has(r"\b(?:if|while|for)\s*\(")
            && !line.has(r"^.\s*#")
        {
            self.conditions(l, stmt);
        }
        if line.has(r"(?:\[|\(|&&|\|\|)\s*0[xX][0-9]+\s*(?:&&|\|\|)|(?:&&|\|\|)\s*0[xX][0-9]+\s*(?:&&|\|\||\)|\])"){
            self.warn("HEXADECIMAL_BOOLEAN_TEST","boolean test with hexadecimal, perhaps just 1 & or |?",&l.curr());
        }
        if let Some(m) = line.cap(r"^.\s*(?:}\s*)?else\b(.*)")
            && !m[1].replace(COMMENT, "").has(r"^\s*(?:\sif|\{?\s*\\?\s*$)")
        {
            self.error(
                "TRAILING_STATEMENTS",
                "trailing statements should be on next line",
                &l.curr(),
            );
        }
        if line.has(r"}\s*if\b") {
            self.error(
                "TRAILING_STATEMENTS",
                "trailing statements should be on next line (or did you mean 'else if'?)",
                &l.curr(),
            );
        }
        if let Some(m) = line.cap(r"^.\s*(?:case\s*.*|default\s*):")
            && !m
                .after()
                .has(r"^(?:(?:\s*$;*)(?:\s*\{)?(?:\s*$;*)(?:\s*\\)?\s*$|\s*return\s+)")
        {
            self.error(
                "TRAILING_STATEMENTS",
                "trailing statements should be on next line",
                &l.curr(),
            );
        }
        if l.prev.has(r"}\s*$") && l.prev_indent == l.indent && i > 0 {
            if line.has(r"^.\s*else\s*")
                && self.error(
                    "ELSE_AFTER_BRACE",
                    "else should follow close brace '}'",
                    &l.pair(),
                )
                && l.prev.starts_with('+')
            {
                self.edits.delete(i - 1);
                self.edits.delete(i);
                let left = l.prev_raw.sub(r"}\s*$", "");
                if !left.has(r"^\+\s*$") {
                    self.edits.insert(i, left);
                }
                self.edits.insert(i, l.raw.sub(r"^(.\s*)else", "$1} else"));
            }
            if line.has(r"^.\s*while\s*")
                && l.statement(0).body().has(r"^\s*;")
                && self.error(
                    "WHILE_AFTER_BRACE",
                    "while should follow close brace '}'",
                    &l.pair(),
                )
                && l.prev.starts_with('+')
            {
                self.edits.delete(i - 1);
                self.edits.delete(i);
                self.edits.insert(
                    i,
                    format!(
                        "{} {}",
                        l.prev_raw.trim_ascii_end(),
                        l.raw.trim_start_matches('+').trim_ascii()
                    ),
                );
            }
        }
    }

    fn conditions(&mut self, l: &Line<'_>, stmt: &Statement) {
        let c = &stmt.cond;
        let i = l.i;
        let mut split = false;
        if c.has(r"(?s)\bif\s*\(.*[^<>!=]=[^=].*")
          && (!c.has(r"\b$Lval\s*=\s*[^,)&|=]+")||c.has(r"\b$Lval\s*=\s*(?!\s*\w*ACQUIRE_(?:ERR|FAILED)\s*\()[^,)&|=]+"))
          && self.error("ASSIGN_IN_IF","do not use assignment in if condition",&l.curr())
          &&let Some(m)=l.raw.cap(r"^\+(\s+)if\s*\(\s*(!)?\s*\(\s*(($Lval)\s*=\s*$LvalOrFunc)\s*\)\s*(?:($Compare)\s*($FuncArg))?\s*\)\s*(\{)?\s*$"){
            let (space,neg,assigned,op,other,brace)=(m.get(1),m.get(2),m.get(4),m.get(8),m.get(9),m.get(15));
            self.edits.delete(i);
            self.edits.insert(i,format!("{space}{};",&m[3]));
            let mut test=assigned.to_string();
            if !op.is_empty()&&!other.is_empty(){
                let _=write!(test," {op} {other}");
                if !neg.is_empty(){test=format!("({test})");}
            }
            self.edits.insert(i+1,format!("{space}if ({neg}{test}){}",if brace.is_empty(){""}else{" {"}));
            split=true;
        }
        let tail = stmt
            .body()
            .split('\n')
            .next()
            .unwrap_or("")
            .replace(COMMENT, "");
        if !c.is_empty() && !tail.has(r"^\s*\{?\s*\\*\s*$") && !c.has(r"}\s*while\s*") {
            let n = lines(c) - 1;
            let mut ctx = l.curr();
            if n > 1 {
                ctx.push_str("[...]\n");
            }
            if n > 0 {
                let _ = writeln!(ctx, "{}", l.patch.lines_from(i).nth(n).unwrap_or(""));
            }
            if self.error(
                "TRAILING_STATEMENTS",
                "trailing statements should be on next line",
                &ctx,
            ) && !split
                && n == 0
                && let Some(m) = self.edits.lines[i]
                    .cap(r"^\+(\s*)((?:if|while|for)\s*$balanced_parens)\s*(.*)$")
                && m[4].trim_ascii_end().ends_with(';')
            {
                let first = format!("+{}{}", &m[1], &m[2]);
                let second = format!("{}\t{}", &m[1], m[4].trim_ascii_end());
                self.edits.lines[i] = first;
                self.edits.insert(i + 1, second);
            }
        }
    }

    pub(super) fn braces(&mut self, l: &Line<'_>) {
        let (line, i) = (l.code, l.i);
        let allowed = |stmt: &Statement| {
            statement_lines(&stmt.cond) > 1
                || stmt.body().has(r"\b(?:if|for|while)\b")
                || block_size(stmt.body()) > 1
        };
        if let Some(m) = line.cap(r"(^.*)\bif\b")
            && !m[1].has(r"else\s*$")
        {
            let (level, chunks) = l.full_statement(1);
            if chunks.len() > 1 && level == 0 {
                let mut ctx = format!("{}\n", l.here);
                let (mut idx, mut seen, mut count) = (i, 0, 0);
                for item in &chunks {
                    let lead = item
                        .cond
                        .cap(r"^((?:\s*\n[+-])*\s*)")
                        .map_or("", |m| m.get(1));
                    let at = idx + lines(lead) - 1;
                    self.c.braces.insert(at);
                    let _ = writeln!(ctx, "{}\n[...]", l.patch.raw(at));
                    idx += item.count() - 1;
                    seen += usize::from(item.body().trim_ascii_start().starts_with('{'));
                    count += usize::from(allowed(item));
                }
                if seen > 0 && count == 0 {
                    self.warn(
                        "BRACES",
                        "braces {} are not necessary for any arm of this statement",
                        &ctx,
                    );
                } else if seen > 0 && count != chunks.len() && seen != chunks.len() {
                    self.check(
                        "BRACES",
                        "braces {} should be used on all arms of this statement",
                        &ctx,
                    );
                }
            }
        }
        if !self.c.braces.contains(&i)
            && let Some(m) = line.cap(r"\b(if|while|for|else)\b")
        {
            let (level, chunks) = l.full_statement(m.start());
            let first = &chunks[0];
            if level == 0
                && first.body().trim_ascii_start().starts_with('{')
                && !m.before().has(r"}\s*$")
                && !allowed(first)
                && !chunks
                    .get(1)
                    .is_some_and(|s| s.body().trim_ascii_start().starts_with('{'))
            {
                self.warn(
                    "BRACES",
                    "braces {} are not necessary for single statement blocks",
                    &l.context(lines(first.body())),
                );
            }
        }
        if l.plain.has(r"^.\s*(?:}\s*else|else\s*\{)\s*$") {
            self.check(
                "BRACES",
                "Unbalanced braces around else statement",
                &l.curr(),
            );
        }
        if line.has(r"^.\s*}\s*$")
            && l.prev_raw.has(r"^.\s*$")
            && self.check(
                "BRACES",
                "Blank lines aren't necessary before a close brace '}'",
                &l.pair(),
            )
            && l.prev_raw.starts_with('+')
            && i > 0
        {
            self.edits.delete(i - 1);
        }
        if l.raw.has(r"^.\s*$")
            && l.prev.has(r"^..*\{\s*$")
            && self.check(
                "BRACES",
                "Blank lines aren't necessary after an open brace '{'",
                &l.pair(),
            )
        {
            self.edits.delete(i);
        }
        if line.has(r"\bvolatile\b") && !line.has(r"\b(__asm__|asm)\s+(__volatile__|volatile)\b") {
            self.warn("VOLATILE","Use of volatile is usually wrong: see Documentation/process/volatile-considered-harmful.rst",&l.curr());
        }
    }
}
