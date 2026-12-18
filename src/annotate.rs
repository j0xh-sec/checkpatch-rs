// SPDX-License-Identifier: GPL-2.0-only
//! Record value context one byte at a time. The variant at an operator
//! distinguishes binary/unary uses, bitfields, case labels and goto labels.
use crate::regex::Match;
use std::fmt::Write;

pub struct Annotator {
    preprocessor: bool,
    pending: u8,
    stack: Vec<u8>,
    colon: u8,
    pub previous: u8,
}
impl Default for Annotator {
    fn default() -> Self {
        Self {
            preprocessor: false,
            pending: b'_',
            stack: vec![b'E'],
            colon: b'O',
            previous: b'E',
        }
    }
}
pub struct Annotation {
    pub values: Vec<u8>,
    pub variants: Vec<u8>,
}

fn as_str(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("ASCII annotations")
}

impl Annotator {
    pub fn annotate(
        &mut self,
        line: &str,
        number: usize,
        debug: u32,
        out: &mut String,
    ) -> Annotation {
        let stream = if line.is_empty() {
            "\n".into()
        } else {
            format!(" {}\n", line.get(1..).unwrap_or(""))
        };
        let mut kind = self.previous;
        let mut values = Vec::with_capacity(stream.len() + 1);
        values.push(kind);
        let mut variants = vec![b'_'; stream.len()];
        let mut pos = 0;
        if debug > 1 {
            let _ = writeln!(out, "{stream}");
        }
        while pos < stream.len() {
            let cur = &stream[pos..];
            let first = cur.as_bytes()[0];
            if self.stack.is_empty() {
                self.stack.push(b'E');
            }
            if debug > 1 {
                let _ = write!(
                    out,
                    " <{}> <{}> <{}>",
                    as_str(&self.stack),
                    kind as char,
                    self.pending as char
                );
            }
            let tag;
            let mut length = 1;
            let mut detail = None;
            let ident = first.is_ascii_alphabetic() || first == b'_';
            if first.is_ascii_whitespace() {
                length = cur.len() - cur.trim_ascii_start().len();
                tag = "WS";
                if cur[..length].contains('\n') && self.preprocessor {
                    kind = self.stack.pop().unwrap_or(b'E');
                    self.preprocessor = false;
                }
            } else if first == b'('
                && self.pending == b'_'
                && let Some(m) = cur.cap(r"^(\(\s*$Type\s*)\)")
            {
                length = m[1].len();
                tag = "CAST";
                self.stack.push(kind);
                kind = b'c';
            } else if ident && let Some(m) = cur.cap(r"^($Type)\s*(?:$Ident|,|\)|\(|\s*$)") {
                length = m[1].len();
                tag = "DECLARE";
                kind = b'T';
            } else if ident && let Some(m) = cur.cap(r"^($Modifier)\s*") {
                length = m[1].len();
                tag = "MODIFIER";
                kind = b'T';
            } else if first == b'#'
                && let Some(m) = cur.cap(r"^(#\s*define\s*$Ident)(\(?)")
            {
                length = m[1].len();
                tag = "DEFINE";
                self.preprocessor = true;
                self.stack.push(kind);
                if !m[2].is_empty() {
                    self.pending = b'N';
                }
                if debug > 1 {
                    detail = Some(format!("DEFINE({},{})", &m[1], &m[2]));
                }
                kind = b'E';
            } else if first == b'#'
                && let Some(m) = cur.cap(r"^#\s*(?:undef\s*$Ident|include\b)")
            {
                length = m.end();
                tag = "UNDEF";
                self.preprocessor = true;
                self.stack.push(kind);
            } else if first == b'#'
                && let Some(m) = cur.cap(r"^#\s*(?:ifdef|ifndef|if)")
            {
                length = m.end();
                tag = "PRE_START";
                self.preprocessor = true;
                self.stack.extend([kind, kind]);
                kind = b'E';
            } else if first == b'#'
                && let Some(m) = cur.cap(r"^#\s*(?:else|elif)")
            {
                length = m.end();
                tag = "PRE_RESTART";
                self.preprocessor = true;
                self.stack.push(self.stack.last().copied().unwrap_or(b'E'));
                kind = b'E';
            } else if first == b'#'
                && let Some(m) = cur.cap(r"^#\s*endif")
            {
                length = m.end();
                tag = "PRE_END";
                self.preprocessor = true;
                self.stack.pop();
                self.stack.push(kind);
                kind = b'E';
            } else if cur.starts_with("\\\n") {
                length = 2;
                tag = "PRECONT";
            } else if cur.starts_with("__attribute__") {
                length = "__attribute__".len();
                tag = "ATTR";
                self.pending = kind;
                kind = b'N';
            } else if let Some(rest) = cur.strip_prefix("sizeof") {
                length = 6;
                tag = "SIZEOF";
                if rest.trim_ascii_start().starts_with('(') {
                    self.pending = b'V';
                }
                kind = b'N';
            } else if ident && let Some(m) = cur.cap(r"^(?:if|while|for)\b") {
                length = m.end();
                tag = "COND";
                self.pending = b'E';
                kind = b'N';
            } else if cur.starts_with("case") {
                length = 4;
                tag = "CASE";
                self.colon = b'C';
                kind = b'N';
            } else if ident && let Some(m) = cur.cap(r"^(?:return|else|goto|typeof|__typeof__)\b") {
                length = m.end();
                tag = "KEYWORD";
                kind = b'N';
            } else if first == b'(' {
                tag = "PAREN";
                self.stack.push(self.pending);
                self.pending = b'_';
                kind = b'N';
                if debug > 1 {
                    detail = Some("PAREN('(')".into());
                }
            } else if first == b')' {
                tag = "PAREN";
                let next = self.stack.pop().unwrap_or(b'E');
                if next != b'_' {
                    kind = next;
                }
                if debug > 1 {
                    detail = Some(if next == b'_' {
                        "PAREN(')')".into()
                    } else {
                        format!("PAREN(')') -> {}", kind as char)
                    });
                }
            } else if ident && let Some(m) = cur.cap(r"^($Ident)\s*\(") {
                length = m[1].len();
                tag = "FUNC";
                kind = b'V';
                self.pending = b'V';
            } else if ident && let Some(m) = cur.cap(r"^($Ident\s*):(?:\s*\d+\s*([,=;]))?") {
                length = m[1].len();
                tag = "IDENT_COLON";
                if !m[2].is_empty() && kind == b'C' || kind == b'T' {
                    self.colon = b'B';
                } else if kind == b'E' {
                    self.colon = b'L';
                }
                if debug > 1 {
                    detail = Some(format!(
                        "IDENT_COLON({},{}>{})",
                        &m[1], kind as char, self.colon as char
                    ));
                }
                kind = b'V';
            } else if (ident || first.is_ascii_digit() || first == b'.')
                && let Some(m) = cur.cap(r"^($Ident|$Constant)")
            {
                length = m.end();
                tag = "IDENT";
                kind = b'V';
            } else if let Some(m) = cur.cap(r"^$Assignment") {
                length = m.end();
                tag = "ASSIGN";
                kind = b'N';
            } else if matches!(first, b';' | b'{' | b'}') {
                tag = "END";
                kind = b'E';
                self.colon = b'O';
            } else if first == b',' {
                tag = "COMMA";
                kind = b'C';
            } else if first == b'?' {
                tag = "QUESTION";
                kind = b'N';
            } else if first == b':' {
                tag = "COLON";
                variants[pos] = self.colon;
                if debug > 1 {
                    detail = Some(format!("COLON(:,{})", self.colon as char));
                }
                kind = if matches!(self.colon, b'C' | b'L') {
                    b'E'
                } else {
                    b'N'
                };
                self.colon = b'O';
            } else if first == b'[' {
                tag = "CLOSE";
                kind = b'N';
            } else if let Some(m) = cur.cap(r"^(?:-(?![->])|\+(?!\+)|\*|&&|&)") {
                length = m.end();
                tag = "OPV";
                variants[pos] = if kind == b'V' { b'B' } else { b'U' };
                kind = b'N';
            } else if let Some(m) = cur.cap(r"^$Operators") {
                length = m.end();
                tag = "OP";
                if !matches!(m.get(0), "++" | "--") {
                    kind = b'N';
                }
            } else {
                tag = "C";
                length = cur.chars().next().map_or(1, char::len_utf8);
            }
            if debug > 1 {
                if let Some(detail) = detail {
                    let _ = writeln!(out, "{detail}");
                } else {
                    let _ = writeln!(out, "{tag}({})", &cur[..length]);
                }
            }
            pos += length;
            values.resize(pos + 1, kind);
        }
        if debug != 0 {
            let _ = writeln!(
                out,
                "{number} > .{}\n{number} > {}\n{number} >  {}",
                stream
                    .strip_suffix('\n')
                    .unwrap_or(&stream)
                    .replace('\t', " "),
                as_str(&values),
                as_str(&variants)
            );
        }
        self.previous = kind;
        Annotation { values, variants }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn operator_variants() {
        let mut state = Annotator::default();
        let a = state.annotate("+x = *p * -n;", 1, 0, &mut String::new());
        assert_eq!(a.variants[5], b'U');
        assert_eq!(a.variants[8], b'B');
        assert_eq!(a.variants[10], b'U');
        let a = state.annotate("+unsigned f:1;", 2, 0, &mut String::new());
        assert_eq!(a.variants[11], b'B');
    }
}
