// SPDX-License-Identifier: GPL-2.0-only
use crate::{
    regex::Match,
    text::{cat_vet, decode},
};
use std::borrow::Cow;

pub const COMMENT: char = '\x1c';
pub struct Patch {
    pub raw: Vec<String>,
    pub code: Vec<String>,
    pub setup: Vec<String>,
    /// The reference preserves the line counter from its masking pass until
    /// the first hunk. It is visible in --showfile metadata diagnostics.
    pub initial_number: i64,
}

#[derive(Clone, Copy, Eq, PartialEq, Default)]
enum Quote {
    #[default]
    Code,
    Block,
    Line,
    Literal(u8),
}
impl Quote {
    fn mask(&mut self, raw: &str, c99: bool) -> String {
        if raw.is_empty() {
            return String::new();
        }
        let src = raw.as_bytes();
        let mut out = src.to_vec();
        let mut i = 1;
        while i < src.len() {
            let c = src[i];
            let next = src.get(i + 1).copied();
            match (*self, c, next) {
                (Self::Code, b'/', Some(b'*')) | (Self::Block, b'*', Some(b'/')) => {
                    *self = if *self == Self::Code {
                        Self::Block
                    } else {
                        Self::Code
                    };
                    out[i..i + 2].fill(COMMENT as u8);
                    i += 2;
                    continue;
                }
                (Self::Code, b'/', Some(b'/')) => {
                    *self = Self::Line;
                    i += 2;
                    continue;
                }
                (Self::Literal(_), b'\\', _) => {
                    out[i] = b'X';
                    if i + 1 < out.len() {
                        out[i + 1] = b'X';
                    } else {
                        out.push(b'X');
                    }
                    i += 2;
                    continue;
                }
                (Self::Code, b'\'' | b'"', _) => *self = Self::Literal(c),
                (Self::Literal(q), _, _) if c == q => *self = Self::Code,
                (_, b'\t', _) => {}
                (Self::Block | Self::Line, _, _) => out[i] = COMMENT as u8,
                (Self::Literal(_), _, _) => out[i] = b'X',
                _ => {}
            }
            i += 1;
        }
        if *self == Self::Line {
            *self = Self::Code;
        }
        // Only ASCII delimiters can start or end a masked range. Every
        // byte of a multibyte character is therefore either kept or masked.
        let mut s = String::from_utf8(out).unwrap_or_else(|_| raw.to_string());
        if s.contains('#') {
            if let Some(m) = s.cap(r"^.\s*#\s*include\s+<(.*)>") {
                s.replace_range(m.s(1)..m.e(1), &"X".repeat(m[1].len()));
            } else if let Some(m) = s.cap(r"^.\s*#\s*(?:error|warning)\s+(.*)\b") {
                s.replace_range(m.s(1).., &"X".repeat(m[1].len()));
            }
        }
        if c99 && let Some(pos) = s.find("//") {
            s.replace_range(pos.., &COMMENT.to_string().repeat(s.len() - pos));
        }
        s
    }
}

pub fn positive(s: &str) -> bool {
    s.is_empty() || s.starts_with(['+', ' '])
}

pub struct Hunk<'a> {
    pub start: i64,
    pub count: usize,
    pub context: &'a str,
}
pub fn hunk(s: &str) -> Option<Hunk<'_>> {
    if !s.starts_with("@@ -") {
        return None;
    }
    let m = s.cap(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@(.*)")?;
    Some(Hunk {
        start: m[1].parse().unwrap_or(i64::MAX),
        count: if m[2].is_empty() {
            1
        } else {
            m[2].parse().unwrap_or(usize::MAX)
        },
        context: m.get(3),
    })
}

impl Patch {
    pub fn parse(input: &[u8], c99: bool) -> Self {
        let raw: Vec<_> = decode(input)
            .split_terminator('\n')
            .map(String::from)
            .collect();
        let mut code = Vec::with_capacity(raw.len());
        let mut setup = Vec::new();
        let mut in_docs = false;
        let mut quote = Quote::Code;
        let mut left = 0usize;
        let mut initial_number = 0;
        for (i, line) in raw.iter().enumerate() {
            if let Some(m) = line.cap(r"^\+\+\+\s+(\S+)") {
                in_docs = m[1].ends_with("Documentation/admin-guide/kernel-parameters.txt");
            }
            let masked = if let Some(h) = hunk(line) {
                initial_number = h.start - 1;
                left = h.count.saturating_add(1);
                let edge = raw[i + 1..]
                    .iter()
                    .filter(|s| !s.starts_with('-'))
                    .take(left)
                    .find_map(|s| {
                        if s.contains("/*") || s.contains("*/") {
                            if s.has(r#""[^"]*(?:/\*|\*/)[^"]*""#) {
                                return None;
                            }
                            return s.cap(r"/\*|\*/").map(|m| m.get(0));
                        }
                        None
                    });
                quote = if edge == Some("*/")
                    || edge.is_none()
                        && raw
                            .get(i + 1)
                            .is_some_and(|s| s.has(r"^.\s*(?:\*\*+| \*)(?:\s|$)"))
                {
                    Quote::Block
                } else {
                    Quote::Code
                };
                line.clone()
            } else if left != 0 && positive(line) {
                quote.mask(line, c99)
            } else {
                line.clone()
            };
            if left <= 1 {
                left = 0;
            } else if positive(&masked) {
                left -= 1;
            }
            if in_docs && masked.starts_with('+') {
                setup.push(masked.clone());
            }
            code.push(masked);
        }
        Self {
            raw,
            code,
            setup,
            initial_number,
        }
    }
    pub fn raw(&self, i: usize) -> &str {
        self.raw.get(i).map_or("", String::as_str)
    }
    pub fn code(&self, i: usize) -> &str {
        self.code.get(i).map_or("", String::as_str)
    }
    pub fn lines_from(&self, i: usize) -> impl Iterator<Item = &str> {
        self.raw
            .get(i..)
            .unwrap_or_default()
            .iter()
            .filter(|s| !s.starts_with('-'))
            .map(String::as_str)
    }
    pub fn raw_range(&self, i: usize, last: usize) -> String {
        (i..=last.min(self.raw.len()))
            .map(|n| self.lines_from(n).next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub struct Line<'a> {
    pub patch: &'a Patch,
    pub i: usize,
    pub first: usize,
    pub remaining: usize,
    pub file: &'a str,
    pub number: i64,
    pub raw: &'a str,
    pub code: &'a str,
    pub plain: Cow<'a, str>,
    pub prev: &'a str,
    pub prev_raw: &'a str,
    pub next: &'a str,
    pub next_raw: &'a str,
    pub width: usize,
    pub indent: usize,
    pub prev_indent: usize,
    pub here: String,
}
impl Line<'_> {
    pub fn curr(&self) -> String {
        format!("{}\n{}\n", self.here, self.raw)
    }
    pub fn pair(&self) -> String {
        format!("{}\n{}\n{}\n", self.here, self.prev_raw, self.raw)
    }
    pub fn vet(&self) -> String {
        format!("{}\n{}\n", self.here, cat_vet(self.raw))
    }
    pub fn context(&self, count: usize) -> String {
        let mut out = format!("{}\n", self.here);
        let mut it = self.patch.lines_from(self.i);
        for _ in 0..count {
            out.push_str(it.next().unwrap_or(""));
            out.push('\n');
        }
        out
    }
    pub fn quoted(&self) -> &str {
        self.code
            .cap(r"$String")
            .and_then(|m| self.raw.get(m.start()..m.end()))
            .unwrap_or("")
    }
    pub fn raw_comment(&self) -> String {
        let bytes = self
            .code
            .bytes()
            .zip(self.raw.bytes())
            .filter_map(|(c, b)| (c == COMMENT as u8).then_some(b))
            .collect();
        String::from_utf8(bytes).unwrap_or_default()
    }
    pub fn comment(&self) -> String {
        for raw in [
            self.raw,
            self.patch.raw(self.i.wrapping_sub(1)),
            self.next_raw,
        ] {
            if raw.starts_with(['+', ' '])
                && let Some(i) = raw.rfind("//")
            {
                return raw[i..].to_string();
            }
        }
        if let Some(m) = self.raw.cap(r".*(/\*.*\*/)\s*(?:\\\s*)?$") {
            return m[1].to_string();
        }
        let mut in_comment = false;
        let mut text = String::new();
        for i in self.first..self.i {
            let raw = self.patch.raw(i);
            if i == self.first && raw.has(r"^.\s*\*") || raw.contains("/*") {
                in_comment = true;
            }
            if in_comment {
                text.push_str(raw);
                text.push('\n');
            } else {
                text.clear();
            }
            if raw.contains("*/") {
                in_comment = false;
            }
        }
        text.pop();
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quoted_and_removed_lines() {
        let patch = Patch::parse(
            b"@@ -1,1 +1,3 @@\n-/*\n+f(\"/*\"); //h\n+/* c\n+  */x;",
            true,
        );
        assert_eq!(patch.code(2), "+f(\"XX\"); \x1c\x1c\x1c");
        assert!(patch.code(4).ends_with("x;"));
        assert_eq!(patch.raw(2), "+f(\"/*\"); //h");
    }
    #[test]
    fn hunk_lengths() {
        assert_eq!(hunk("@@ -0,0 +1 @@ f()").unwrap().count, 1);
        assert_eq!(hunk("@@ -10 +9,0 @@").unwrap().start, 9);
        assert!(hunk("@@@ -1 +1 @@@").is_none());
    }
}
