// SPDX-License-Identifier: GPL-2.0-only
//! The parser works with ASCII delimiters. Escape malformed input bytes in
//! memory so that even an unrelated edit can round-trip an arbitrary file.
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};

const ESC: char = '\u{f0000}';

pub fn decode(bytes: &[u8]) -> String {
    let mut result = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        if chunk.valid().contains(ESC) {
            for c in chunk.valid().chars() {
                result.push(c);
                if c == ESC {
                    result.push(c);
                }
            }
        } else {
            result.push_str(chunk.valid());
        }
        for &b in chunk.invalid() {
            result.push(ESC);
            result.push(char::from(b));
        }
    }
    result
}

pub fn encode(text: &str) -> Vec<u8> {
    if !text.contains(ESC) {
        return text.as_bytes().to_vec();
    }
    let mut bytes = Vec::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == ESC
            && chars
                .clone()
                .next()
                .is_some_and(|b| ('\u{80}'..='\u{ff}').contains(&b))
        {
            if let Some(byte) = chars.next() {
                bytes.push(byte as u8);
            }
        } else {
            if c == ESC && chars.clone().next() == Some(ESC) {
                chars.next();
            }
            bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
        }
    }
    bytes
}

/// The directories upstream's which() tests, from split(/:/, $ENV{PATH}).
/// Perl's split drops trailing empty fields but keeps leading and inner ones.
fn path_dirs(path: &[u8]) -> Vec<&[u8]> {
    let mut dirs: Vec<_> = path.split(|&b| b == b':').collect();
    while dirs.last().is_some_and(|d| d.is_empty()) {
        dirs.pop();
    }
    dirs
}

/// Upstream's which(): whether "$dir/$bin" exists for a $PATH entry. An
/// unset PATH warns on every call, and an empty entry tests "/$bin".
/// Callers use the result only as a gate, then run the program by name.
pub fn which(bin: &str, program: &str, err: &mut String) -> bool {
    use std::fmt::Write as _;
    let Some(path) = std::env::var_os("PATH") else {
        let _ = writeln!(
            err,
            "Use of uninitialized value $ENV{{\"PATH\"}} in split at {program} line 1540."
        );
        return false;
    };
    path_dirs(path.as_bytes()).into_iter().any(|dir| {
        let mut file = dir.to_vec();
        file.push(b'/');
        file.extend_from_slice(bin.as_bytes());
        std::path::Path::new(OsStr::from_bytes(&file)).exists()
    })
}

pub fn os(text: &str) -> OsString {
    OsString::from_vec(encode(text))
}
pub fn arg(s: &OsStr) -> String {
    decode(s.as_bytes())
}
pub fn width(s: &str) -> usize {
    if s.contains(ESC) {
        encode(s).len()
    } else {
        s.len()
    }
}

pub fn invalid_offset(s: &str) -> Option<usize> {
    let bytes = encode(s);
    let bad_encoding = std::str::from_utf8(&bytes).err().map(|e| e.valid_up_to());
    let control = bytes
        .iter()
        .position(|&b| matches!(b,0..=8|11|12|14..=31|127));
    bad_encoding.into_iter().chain(control).min()
}

pub fn blank(s: &str) -> String {
    encode(s)
        .into_iter()
        .map(|b| if b == b'\t' { '\t' } else { ' ' })
        .collect()
}

pub fn cat_vet(s: &str) -> String {
    let mut result = String::new();
    for c in s.chars() {
        if c.is_ascii_control() {
            result.push('^');
            // sprintf("%c", 127 + 64) in a byte string produces 0xbf.
            let byte = c as u8 + 64;
            if !byte.is_ascii() {
                result.push(ESC);
            }
            result.push(char::from(byte));
        } else {
            result.push(c)
        }
    }
    result.push('$');
    result
}

/// Perl's permissive utf8 decoder accepts certain non-scalar values, then
/// warns when a case-insensitive spelling match tries to fold them. Decode
/// those values only for diagnostics, never as Rust chars or output text.
pub fn non_scalars(text: &str) -> Vec<(String, u32)> {
    if !text.contains(ESC) {
        return vec![];
    }
    let bytes = encode(text);
    let mut found = Vec::new();
    for (i, &first) in bytes.iter().enumerate() {
        let (extra, min) = match first {
            0xed => (2, 0xd800),
            0xf4..=0xf7 => (3, 0x110000),
            0xf8..=0xfb => (4, 0x200000),
            0xfc..=0xfd => (5, 0x4000000),
            _ => continue,
        };
        let Some(tail) = bytes.get(i + 1..=i + extra) else {
            continue;
        };
        if !tail.iter().all(|b| (0x80..=0xbf).contains(b)) {
            continue;
        }
        let value = tail
            .iter()
            .fold(u32::from(first & (0x3f >> extra)), |v, b| {
                v << 6 | u32::from(b & 63)
            });
        if value >= min {
            let prior = String::from_utf8_lossy(&bytes[..i]);
            let prefix = prior
                .rsplit(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '-' | '\'' | '`'))
                .next()
                .unwrap_or("");
            found.push((prefix.to_ascii_lowercase(), value));
        }
    }
    found
}

pub fn columns(s: &str, tab: usize) -> usize {
    let mut col = 0usize;
    for (i, part) in s.split('\t').enumerate() {
        if i > 0 {
            col = col.saturating_add(tab - col % tab);
        }
        col = col.saturating_add(width(part));
    }
    col
}

pub fn indent(s: &str, tab: usize) -> usize {
    let content = s.get(1..).unwrap_or("");
    columns(
        &content[..content.len() - content.trim_ascii_start().len()],
        tab,
    )
}

pub fn tabify(s: &str, tab: usize) -> String {
    let cols = columns(s, tab);
    format!("{}{}", "\t".repeat(cols / tab), " ".repeat(cols % tab))
}

pub fn ucfirst(text: &str) -> String {
    let mut s = text.to_owned();
    if let Some(first) = s.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    s
}

pub fn error_message(e: &std::io::Error) -> String {
    let msg = e.to_string();
    msg.split(" (os error ").next().unwrap_or(&msg).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arbitrary_bytes_roundtrip() {
        let mut input = (0..=255).collect::<Vec<_>>();
        input.extend_from_slice("Δ\u{f0000}電\u{80}\u{f0000}ÿ".as_bytes());
        input.extend_from_slice(&[0xff, 0xf0, 0x80, 0x80, 0x80]);
        assert_eq!(encode(&decode(&input)), input);
        assert_eq!(invalid_offset(&decode(b"abc\xf3")), Some(3));
        assert_eq!(invalid_offset("hello\t界"), None);
    }
    #[test]
    fn measured_in_bytes() {
        assert_eq!(columns("x\t☃\tz", 8), 17);
    }
    #[test]
    fn path_split_matches_perl() {
        let empty: [&[u8]; 0] = [];
        assert_eq!(path_dirs(b""), empty);
        assert_eq!(path_dirs(b"::"), empty);
        assert_eq!(path_dirs(b"/bin:"), [b"/bin".as_slice()]);
        assert_eq!(path_dirs(b":/a::/b"), [b"".as_slice(), b"/a", b"", b"/b"]);
    }
}
