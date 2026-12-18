// SPDX-License-Identifier: GPL-2.0-only
//! The reference distinguishes a person's display name, name comments,
//! address (including subaddressing), and trailing review annotations.
use super::*;
use crate::text::{decode, ucfirst};

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Email {
    pub name: String,
    pub name_comment: String,
    pub address: String,
    pub comment: String,
}
fn quote(name: &str) -> String {
    let name = name.trim_matches([' ', '"']);
    if name.has(r"[^\w \-]") {
        format!("\"{}\"", name.gsub(r#"(?<!\\)""#, r#"\""#))
    } else {
        name.to_owned()
    }
}

impl Email {
    pub fn parse(s: &str) -> Self {
        let (mut name, address, comment) = if let Some(m) = s.cap(r"^(.*)<(\S+@\S+)>(.*)$") {
            (m[1].to_string(), m.get(2), m.get(3))
        } else if let Some(m) = s.cap(r"(\S+@\S+)(.*)$") {
            let name = m.before().trim_ascii().trim_matches('"');
            if !name.is_empty() && !m[1].has(r"^<[^>]+>$") {
                return Self::default();
            }
            (name.to_owned(), m.get(1), m.get(2))
        } else {
            return Self::default();
        };
        let mut quoted = String::new();
        if let Some(m) = name.cap(r#""(.+)""#) {
            quoted = m.get(1).to_owned();
            name.replace_range(m.start()..m.end(), "");
        }
        let mut name_comment = String::new();
        while let Some(m) = name.cap(r"\s*($balanced_parens)\s*") {
            name_comment.push_str(m[1].trim_ascii());
            name.replace_range(m.start()..m.end(), " ");
        }
        let name = quote(&format!("{quoted} {}", name.trim_matches([' ', '"'])));
        Self {
            name,
            name_comment,
            address: address
                .trim_ascii()
                .trim_start_matches('<')
                .trim_end_matches('>')
                .into(),
            comment: comment.trim_ascii().into(),
        }
    }
    pub fn format(&self) -> String {
        let mut text = quote(&self.name);
        let address = self.address.trim_ascii().trim_end_matches(['.', ',', '"']);
        if text.is_empty() {
            text.push_str(address);
        } else {
            if !self.name_comment.is_empty() {
                let _ = write!(text, " {}", self.name_comment);
            }
            let _ = write!(text, " <{address}>");
        }
        if !self.comment.is_empty() {
            let _ = write!(text, " {}", self.comment);
        }
        text
    }
    pub fn mismatch(&self, other: &Self) -> Option<&'static str> {
        if self == other {
            return Some("");
        }
        if self.address.eq_ignore_ascii_case(&other.address) {
            return Some(if self.name == other.name {
                "email comments"
            } else {
                "email name"
            });
        }
        if self.name == other.name {
            let base = |s: &str| s.sub(r"(\S+)\+\S+(@.*)", "$1$2");
            return Some(if base(&self.address) == base(&other.address) {
                "email subaddress"
            } else {
                "email address"
            });
        }
        None
    }
}

fn base64(s: &str) -> Vec<u8> {
    let mut out = vec![];
    let mut bits = 0;
    let mut word = 0u32;
    for c in s.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        word = word << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((word >> bits) as u8);
        }
    }
    out
}

pub(super) fn decode_header(s: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for m in s.caps(r"(?i)=\?([\w-]+)\?([QB])\?([^?]*)\?=") {
        let gap = &s[at..m.start()];
        if at == 0 || !gap.trim_ascii().is_empty() {
            out.push_str(gap);
        }
        let bytes = if m[2].eq_ignore_ascii_case("B") {
            base64(&m[3])
        } else {
            let mut bytes = vec![];
            let mut input = m[3].as_bytes();
            while let Some((&b, rest)) = input.split_first() {
                input = rest;
                if b == b'='
                    && let Some(code) = rest
                        .get(..2)
                        .and_then(|a| std::str::from_utf8(a).ok())
                        .and_then(|s| u8::from_str_radix(s, 16).ok())
                {
                    input = &rest[2..];
                    bytes.push(code);
                } else {
                    bytes.push(if b == b'_' { b' ' } else { b });
                }
            }
            bytes
        };
        out.push_str(&decode(&bytes));
        at = m.end();
    }
    out.push_str(&s[at..]);
    out
}

fn suggestion(tag: &str) -> Option<&'static str> {
    let a = tag.to_ascii_lowercase().replace('-', "");
    [
        "Signed-off-by:",
        "Co-developed-by:",
        "Acked-by:",
        "Tested-by:",
        "Reviewed-by:",
        "Reported-by:",
        "Suggested-by:",
    ]
    .into_iter()
    .find(|standard| {
        let b = standard.to_ascii_lowercase().replace('-', "");
        if a.len().abs_diff(b.len()) > 2 {
            return false;
        }
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, x) in a.bytes().enumerate() {
            let mut prev = row[0];
            row[0] = i + 1;
            for (j, y) in b.bytes().enumerate() {
                let score = (prev + usize::from(x != y))
                    .min(row[j] + 1)
                    .min(row[j + 1] + 1);
                prev = row[j + 1];
                row[j + 1] = score;
            }
        }
        row[b.len()] <= 2
    })
}

impl Checker<'_> {
    pub(super) fn signature(&mut self, l: &Line<'_>) {
        let Some(m) = l
            .code
            .cap(r"(?i)^(\s*)([a-z0-9_-]+by:|$signature_tags)(\s*)(.*)")
        else {
            return;
        };
        let (tag, address) = (m.get(2), m.get(4));
        let preferred = ucfirst(&tag.to_ascii_lowercase());
        let ctx = l.curr();
        let idx = l.i;
        if !tag.has(r"$signature_tags") {
            if let Some(standard) = suggestion(tag) {
                if self.warn(
                    "BAD_SIGN_OFF",
                    format!("Non-standard signature: '{tag}' - perhaps '{standard}'?"),
                    &ctx,
                ) {
                    self.edits.replace(idx, tag, standard);
                }
            } else {
                self.warn(
                    "BAD_SIGN_OFF",
                    format!("Non-standard signature: {tag}"),
                    &ctx,
                );
            }
        }
        for (cond, msg) in [
            (
                !m[1].is_empty(),
                format!("Do not use whitespace before {preferred}"),
            ),
            (
                preferred.ends_with("-by:") && preferred != tag,
                format!("'{preferred}' is the preferred signature form"),
            ),
            (
                m.get(3) != " ",
                format!("Use a single space after {preferred}"),
            ),
        ] {
            if cond && self.warn("BAD_SIGN_OFF", msg, &ctx) {
                self.edits.lines[idx] = format!("{preferred} {address}");
            }
        }
        let mut parsed = Email::parse(address);
        let suggested = parsed.format();
        if suggested.is_empty() {
            self.error(
                "BAD_SIGN_OFF",
                format!("Unrecognized email address: '{address}'"),
                &ctx,
            );
        } else {
            if parsed != Email::parse(&suggested)
                && self.warn(
                    "BAD_SIGN_OFF",
                    format!("email address '{address}' might be better as '{suggested}'"),
                    &ctx,
                )
            {
                self.edits.replace(idx, address, &suggested);
            }
            let stripped = parsed.address.gsub(r"\([^()]*\)", "");
            if stripped != parsed.address
                && self.warn(
                    "BAD_SIGN_OFF",
                    format!(
                        "address part of email should not have comments: '{}'",
                        parsed.address
                    ),
                    &ctx,
                )
            {
                self.edits.replace(idx, &parsed.address, &stripped);
            }
            if parsed.name_comment.caps(r"\([^)]+\)").len() > 1 {
                self.warn(
                    "BAD_SIGN_OFF",
                    format!("Use a single name comment in email: '{address}'"),
                    &ctx,
                );
            }
            if address.has(r"(?i)stable@(?:vger\.)?kernel\.org") {
                if !parsed.comment.is_empty() && !parsed.comment.has(r"^#.+")
                    || !parsed.name.is_empty()
                {
                    let numeric = parsed.name.gsub(r#"[a-zA-Z\s\-"]+"#, "");
                    let mut comment = parsed
                        .comment
                        .sub(r"^\((.*)\)$", "$1")
                        .sub(r"^\[(.*)\]$", "$1")
                        .gsub(r"^[\s#]+|\s+$", "");
                    if numeric != comment {
                        comment = format!("{comment} {numeric}").trim_ascii().into();
                    }
                    let mut fixed = parsed.address;
                    if !comment.is_empty() {
                        let _ = write!(fixed, " # {comment}");
                    }
                    if self.warn(
                        "BAD_STABLE_ADDRESS_STYLE",
                        format!("Invalid email format for stable: '{address}', prefer '{fixed}'"),
                        &ctx,
                    ) {
                        self.edits.replace(idx, address, &fixed);
                    }
                }
            } else if !parsed.comment.is_empty() && !parsed.comment.has(r"^(?:#.+|\(.+\))$") {
                let comment = parsed
                    .comment
                    .sub(r"^\[(.*)\]$", "$1")
                    .sub(r"^/\*(.*)\*/$", "$1");
                let comment = comment.trim_ascii().sub(r"^[^\w]$", "");
                parsed.comment = if comment.is_empty() {
                    comment
                } else {
                    format!("({comment})")
                };
                let fixed = parsed.format();
                if self.warn(
                    "BAD_SIGN_OFF",
                    format!("Unexpected content after email: '{address}', should be: '{fixed}'"),
                    &ctx,
                ) {
                    self.edits.replace(idx, address, &fixed);
                }
            }
        }
        if !self
            .mail
            .signatures
            .insert(l.code.gsub(r"\s", "").to_ascii_lowercase())
        {
            self.warn("BAD_SIGN_OFF", "Duplicate signature", &ctx);
        }
        if tag.eq_ignore_ascii_case("Co-developed-by:") {
            if address == self.mail.author {
                self.warn("BAD_SIGN_OFF",format!("Co-developed-by: should not be used to attribute nominal patch author '{}'",self.mail.author),&ctx);
            }
            let next = l.next_raw.cap(r"(?i)^signed-off-by:\s*(.*)");
            let mut pair = ctx.clone();
            if idx + 1 < l.patch.raw.len() {
                let _ = writeln!(pair, "{}", l.next_raw);
            }
            if let Some(sign) = next {
                if sign.get(1) != address {
                    self.warn(
                        "BAD_SIGN_OFF",
                        "Co-developed-by and Signed-off-by: name/email do not match",
                        &pair,
                    );
                }
            } else {
                self.warn(
                    "BAD_SIGN_OFF",
                    "Co-developed-by: must be immediately followed by Signed-off-by:",
                    &pair,
                );
            }
        }
        if tag.has(r"(?i)^reported(?:|-and-tested)-by:$")
            && !l.next_raw.has(r"(?i)^(closes|link):\s*")
        {
            self.warn("BAD_REPORTED_BY_LINK","Reported-by: should be immediately followed by Closes: or Link: with a URL to the report",&format!("{ctx}{}\n",l.next_raw));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn name_and_comments() {
        let email = Email::parse("A. B (maintainer) <a@example.org> (v2)");
        assert_eq!(email.format(), "\"A. B\" (maintainer) <a@example.org> (v2)");
        assert_eq!(Email::parse("a@b").format(), "a@b");
        assert_eq!(Email::parse("not an address").format(), "");
    }
    #[test]
    fn header_encoding() {
        assert_eq!(
            decode_header("=?UTF-8?Q?=C3=89va_Smith?= <a@b>"),
            "Éva Smith <a@b>"
        );
        assert_eq!(decode_header("=?utf-8?b?w4l2YQ==?="), "Éva");
        assert_eq!(suggestion("Sined-off-by:"), Some("Signed-off-by:"));
    }
}
