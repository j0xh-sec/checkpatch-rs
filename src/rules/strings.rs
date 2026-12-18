// SPDX-License-Identifier: GPL-2.0-only
use super::*;

impl Checker<'_> {
    pub(super) fn strings(&mut self, l: &Line<'_>) {
        let (line, raw, prev, i) = (l.code, l.raw, l.prev_raw, l.i);
        if line.has(r"^\+\s*$String")
            && l.prev.has(r#""\s*$"#)
            && !prev.has(r#"(?:\\(?:[ntr]|[0-7]{1,3}|x[0-9a-fA-F]{1,2})|;\s*|\{\s*)"\s*$"#)
            && self.warn(
                "SPLIT_STRING",
                "quoted string split across lines",
                &l.pair(),
            )
            && prev.has(r#"^\+.*"\s*$"#)
            && self.last_coalesced != i.checked_sub(1)
        {
            let extracted = l.quoted();
            if let Some((before, tail)) = raw.split_once(extracted)
                && let Some(rest) = extracted.get(1..)
            {
                let close = tail
                    .cap(r"^(\s*\)\s*;\s*$|\s*,\s*)")
                    .map_or("", |m| m.get(1));
                self.edits.delete(i - 1);
                self.edits.delete(i);
                self.edits.insert(
                    i - 1,
                    format!("{}{}{}", prev.sub(r#""\s*$"#, ""), rest, close.trim_ascii()),
                );
                let other = format!("{before}{}", &tail[close.len()..]);
                if !other.has(r"\+\s*$") {
                    self.edits.insert(i, other);
                }
                self.last_coalesced = Some(i);
            }
        }
        if prev.has(r#"[^\\]\w"$"#) && raw.has(r#"^\+[\t ]+"\w"#) {
            self.warn(
                "MISSING_SPACE",
                "break quoted strings at a space character",
                &l.pair(),
            );
        }
        if let Some(function) = &self.function
            && line.starts_with('+')
            && line.contains('"')
        {
            let string = l.quoted();
            if string.len() != function.len() + 2
                && string
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .any(|s| s == function)
            {
                self.warn("EMBEDDED_FUNCTION_NAME",format!("Prefer using '\"%s...\", __func__' to using '{function}', this function's name, in a string"),&l.curr());
            }
        }
        if raw.has(r#"^\+.*\([^"]*"$tracing_logging_tags{0,3}%s(?:\s*\(\s*\)\s*)?$tracing_logging_tags{0,3}(?:\\n)?"\s*,\s*__func__\s*\)\s*;"#)
            && self.warn("TRACING_LOGGING","Unnecessary ftrace-like logging - prefer using ftrace",&l.curr()){
            self.edits.delete(i);
        }
        if raw.has(r#"^.*".*\s\\n"#)
            && self.warn(
                "QUOTED_WHITESPACE_BEFORE_NEWLINE",
                "unnecessary whitespace before a quoted newline",
                &l.curr(),
            )
        {
            self.edits.sub(i, r#"^(\+.*".*)\s+\\n"#, r"$1\n");
        }
        if (line.has(r"$String[A-Z_]")
            || line
                .cap(r"([A-Za-z0-9_]+)$String")
                .is_some_and(|m| !matches!(m.get(1), "L" | "u")))
            && self.check(
                "CONCATENATED_STRING",
                "Concatenated strings should use spaces between elements",
                &l.curr(),
            )
        {
            for m in line.caps(r"$String") {
                let Some(s) = raw.get(m.start()..m.end()) else {
                    continue;
                };
                let fixed = &mut self.edits.lines[i];
                let word = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_';
                if let Some((start, _)) = fixed
                    .match_indices(s)
                    .find(|(n, _)| fixed.as_bytes().get(n + s.len()).is_some_and(word))
                {
                    fixed.insert(start + s.len(), ' ');
                }
                if let Some((start, _)) = fixed
                    .match_indices(s)
                    .find(|(n, _)| fixed.as_bytes().get(n.wrapping_sub(1)).is_some_and(word))
                {
                    fixed.insert(start, ' ');
                }
            }
        }
        if line.has(r#"$String\s*[Lu]?""#)
            && self.warn(
                "STRING_FRAGMENTS",
                "Consecutive strings are generally better as a single string",
                &l.curr(),
            )
        {
            for m in line.caps(r#"($String)(?=\s*")"#) {
                let Some(s) = raw.get(m.start()..m.end()) else {
                    continue;
                };
                let fixed = &mut self.edits.lines[i];
                if let Some((start, after)) = fixed.match_indices(s).find_map(|(n, _)| {
                    let rest = &fixed[n + s.len()..];
                    rest.trim_ascii_start()
                        .strip_prefix('"')
                        .map(|tail| (n + s.len() - 1, fixed.len() - tail.len()))
                }) {
                    fixed.replace_range(start..after, "");
                }
            }
        }
        if raw.contains('%') {
            let mut seen = [false; 2];
            for m in line.caps(r#"(?:^|")([X\t]*)(?:"|$)"#) {
                let string = raw.get(m.s(1)..m.e(1)).unwrap_or("").replace("%%", "__");
                for (idx, (old, new, kind, pattern)) in [
                    ('L', "ll", "PRINTF_L", r"%[*\d.$]*L([diouxX])"),
                    ('Z', "z", "PRINTF_Z", r"%[*\d.$]*Z([diouxX])"),
                ]
                .into_iter()
                .enumerate()
                {
                    if !seen[idx]
                        && let Some(m) = string.cap(pattern)
                    {
                        self.warn(
                            kind,
                            format!("%{old}{0} is non-standard C, use %{new}{0}", &m[1]),
                            &l.curr(),
                        );
                        seen[idx] = true;
                    }
                }
                if string.has(r"0x%[*\d.\$lzth]*[diou]") {
                    self.error(
                        "PRINTF_0XDECIMAL",
                        "Prefixing 0x with decimal output is defective",
                        &l.curr(),
                    );
                }
            }
        }
        if raw.ends_with('\\') && !l.plain.matches('"').count().is_multiple_of(2) {
            self.warn(
                "LINE_CONTINUATIONS",
                "Avoid line continuations in quoted strings",
                &l.curr(),
            );
        }
        if line.has(r"^.\s*#\s*if\s+0\b") {
            self.warn(
                "IF_0",
                "Consider removing the code enclosed by this #if 0 and its #endif",
                &l.curr(),
            );
        }
        if line.has(r"^.\s*#\s*if\s+1\b") {
            self.warn(
                "IF_1",
                "Consider removing the #if 1 and its #endif",
                &l.curr(),
            );
        }
        if let Some(test)=l.prev.cap(r"\bif\s*\(\s*($Lval)\s*\)")
          && let Some(call)=line.cap(r"\b(kfree|usb_free_urb|debugfs_remove(?:_recursive)?|(?:kmem_cache|mempool|dma_pool)_destroy)\s*\(\s*($Lval)\s*\)\s*;")
          && call[2]==test[1]{
            let func=call.get(1);
            if self.warn("NEEDLESS_IF",format!("{func}(NULL) is safe and this check is probably not required"),&l.pair())
               && let Some(leading)=l.patch.code(i.wrapping_sub(1)).cap(r"^\+(\t*)if\s*\(\s*($Lval)\s*\)\s*$")
               && leading[2]==test[1] && call.before().has(r"^\+\t+$") && call.after().trim_ascii().is_empty()
               && leading[1].len()+2==call.start(){
                self.edits.delete(i-1);
                self.edits.replace(i,"+\t","+");
            }
        }
    }
}
