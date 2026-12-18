// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use crate::text::ucfirst;

fn word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '\'' | '`')
}

impl Checker<'_> {
    fn spelling_encoding_warnings(&mut self, raw: &str) {
        let invalid = crate::text::non_scalars(raw);
        if invalid.is_empty() {
            return;
        }
        let mut words: Vec<_> = self.res.spelling.keys().collect();
        words.sort_unstable();
        for (prefix, value) in invalid {
            if self.res.spelling.contains_key(&prefix) {
                continue;
            }
            // Perl matches consecutive simple alternatives in a single
            // trie. Each "ss" entry needs a separate Unicode fold (ß) and
            // terminates that trie. Each viable branch warns independently.
            let mut trie = false;
            for word in &words {
                if !word.starts_with(&prefix) {
                    continue;
                }
                let simple = !word.contains("ss");
                if simple && trie {
                    continue;
                }
                trie = simple;
                let code = if value <= 0xdfff {
                    format!("UTF-16 surrogate U+{value:04X}")
                } else {
                    format!("non-Unicode code point 0x{value:X}")
                };
                let _ = writeln!(
                    self.run.err,
                    "Operation \"pattern match (m//)\" returns its argument for {code} at {} line 3565.",
                    self.opt.program
                );
            }
        }
    }

    pub(super) fn spelling(&mut self, l: &Line<'_>) {
        self.spelling_encoding_warnings(l.raw);
        if !self.opt.visible("TYPO_SPELLING") || self.input.file && !self.reports.strict {
            return;
        }
        // Match whole tokens and dictionary phrases in increasing length.
        // The delimiter after a successful match belongs to that match.
        let mut offset = 0;
        let mut consumed = None;
        let raw = l.raw;
        while offset < raw.len() {
            let tail = &raw[offset..];
            let Some(start) = tail.find(word).map(|n| n + offset) else {
                break;
            };
            let mut end = raw[start..]
                .find(|c| !word(c))
                .map_or(raw.len(), |n| start + n);
            offset = end;
            if consumed == Some(start) {
                continue;
            }
            for _ in 0..self.res.phrase_words {
                let typo = &raw[start..end];
                if let Some(fix) = self.res.spelling.get(&typo.to_ascii_lowercase()) {
                    let fix = if typo.has("^[A-Z]+$") {
                        fix.to_ascii_uppercase()
                    } else if typo.starts_with(|c: char| c.is_ascii_uppercase()) {
                        ucfirst(fix)
                    } else {
                        fix.clone()
                    };
                    let before: String = raw[..start]
                        .chars()
                        .map(|c| if c == '\t' { '\t' } else { ' ' })
                        .collect();
                    let pointer =
                        format!("{}{before}{}\n", l.curr(), "^".repeat(typo.chars().count()));
                    if self.emit(
                        self.file_level(Warning),
                        "TYPO_SPELLING",
                        format!("'{typo}' may be misspelled - perhaps '{fix}'?"),
                        &pointer,
                    ) {
                        let line = &mut self.edits.lines[l.i];
                        let blocked = |c: char| c == '@' || c.is_ascii_alphabetic();
                        if let Some((n, _)) = line.match_indices(typo).find(|(n, _)| {
                            !line[..*n].ends_with(blocked)
                                && !line[n + typo.len()..].starts_with(blocked)
                        }) {
                            line.replace_range(n..n + typo.len(), &fix);
                        }
                    }
                    consumed = raw[end..].chars().next().map(|c| end + c.len_utf8());
                    offset = end;
                    break;
                }
                if raw.as_bytes().get(end) != Some(&b' ') {
                    break;
                }
                let rest = &raw[end + 1..];
                if !rest.starts_with(word) {
                    break;
                }
                end += 1 + rest.find(|c| !word(c)).unwrap_or(rest.len());
            }
        }
    }

    pub(super) fn repeated(&mut self, l: &Line<'_>) {
        let raw = l.raw;
        if !raw.contains(' ') && !l.prev.contains(COMMENT) {
            return;
        }
        let mut skip = usize::from(!self.mail.log);
        for m in raw.caps(r"\b([A-Z]?[a-z]{2,})\b (?=([A-Z]?[a-z]{2,})\b)") {
            if m.start() < skip {
                continue;
            }
            let (first, second) = (m.get(1), m.get(2));
            if first.has(r"struct|union|enum") {
                skip = m.end() + first.len() + second.len() + 1;
                continue;
            }
            if !first.eq_ignore_ascii_case(second) || first == "long" {
                continue;
            }
            if m.start() > usize::from(!self.mail.log)
                && !raw.as_bytes()[m.start() - 1].is_ascii_whitespace()
            {
                continue;
            }
            if raw
                .as_bytes()
                .get(m.e(2))
                .is_some_and(|b| !b" \t.,;?!".contains(b))
            {
                continue;
            }
            if first.has(r"(?i)\b[0-9a-f]{2,}\b")
                && !matches!(
                    first.to_ascii_lowercase().as_str(),
                    "add" | "added" | "bad" | "be"
                )
            {
                continue;
            }
            if self.warn(
                "REPEATED_WORD",
                format!("Possible repeated word: '{first}'"),
                &l.curr(),
            ) {
                self.edits.replace(l.i, &format!("{first} {second}"), first);
            }
        }
        if l.prev.has(r"$;+\s*$")
            && let Some(word) = l.prev_raw.cap(r"\b([A-Z]?[a-z]{2,})\b\s*$")
            && let Some(start) = raw.cap(r"^\+\s*\*\s*")
            && start.after().starts_with(&format!("{} ", &word[1]))
            && self.warn(
                "REPEATED_WORD",
                format!("Possible repeated word: '{}'", &word[1]),
                &l.pair(),
            )
        {
            self.edits.replace(l.i, &format!("{} ", &word[1]), "");
        }
    }
}
