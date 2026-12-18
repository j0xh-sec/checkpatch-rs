// SPDX-License-Identifier: GPL-2.0-only
use super::email::{Email, decode_header};
use super::*;
use crate::{
    input::commit_info,
    text::{blank, invalid_offset},
};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Mail {
    pub header: bool,
    pub log: bool,
    pub has_log: bool,
    pub signoff: usize,
    pub author: String,
    pub author_sob: String,
    pub mismatch: Option<&'static str>,
    pub signatures: HashSet<String>,
    pub fixes: bool,
    pub needs_fixes: String,
    pub revert: bool,
    pub separator: bool,
    pub log_lines: usize,
    pub stack: bool,
    pub long: bool,
    pub diff: bool,
    pub changed_files: bool,
    pub charset: bool,
    pub last_id: Option<usize>,
}

impl Checker<'_> {
    pub(super) fn metadata(&mut self, l: &Line<'_>) {
        let (s, raw, i) = (l.code, l.raw, l.i);
        if self.mail.log {
            if !s.trim_ascii().is_empty() {
                self.mail.log_lines += 1;
            }
        } else if self.mail.has_log && self.mail.log_lines < 2 {
            self.warn(
                "COMMIT_MESSAGE",
                "Missing commit description - Add an appropriate one",
                "",
            );
            self.mail.log_lines = 2;
        }
        if self.mail.log && !self.mail.diff && s.has(r"^(?:\s+diff\b.*a/([\w/]+)\s+b/\1\b|\s*(?:---\s+a/|\+\+\+\s+b/|@@ -\d+,\d+ \+\d+,\d+ @@))"){
            self.error("DIFF_IN_COMMIT_MSG","Avoid using diff content in the commit message - patch(1) might not work",&l.curr());
            self.mail.diff=true;
        }
        if s.has(r"^new (file )?mode.*[7531]\d{0,2}$") && !l.file.has(r"scripts/|\.(py|pl|awk|sh)$")
        {
            self.error(
                "EXECUTE_PERMISSIONS",
                "do not set execute permissions for source files",
                &format!("{}FILE: {}\n", l.here, l.file),
            );
        }
        if s.starts_with("From:") || s.starts_with("=?") {
            let decoded = decode_header(s);
            if let Some(from) = decoded.strip_prefix("From:") {
                let mut author = from.trim_ascii_start().to_owned();
                for line in &l.patch.raw[i + 1..] {
                    if !line.starts_with([' ', '\t']) {
                        break;
                    }
                    author.push_str(line.trim_ascii_start());
                }
                self.mail.author = Email::parse(&author.replace('"', "")).format();
            }
        }
        if let Some(m) = s.cap(r"(?i)^\s*signed-off-by:\s*(.*)") {
            self.mail.signoff += 1;
            self.mail.log = false;
            if !self.mail.author.is_empty()
                && self.mail.mismatch != Some("")
                && let Some(kind) = Email::parse(&m[1]).mismatch(&Email::parse(&self.mail.author))
            {
                self.mail.author_sob = m[1].to_owned();
                self.mail.mismatch = Some(kind);
            }
        }
        if self.mail.log
            && s.has(r"^---.+")
            && self.error(
                "BAD_COMMIT_SEPARATOR",
                "Invalid commit separator - some tools may have problems applying this",
                &l.curr(),
            )
        {
            self.edits.lines[i] = self.edits.lines[i].replace('-', "=");
        }
        if s == "---" {
            self.mail.separator = true;
            self.mail.log = false;
        }
        if s.has(r"^\s*MAINTAINERS\s*\|") {
            self.mail.changed_files = true;
        }
        if !self.mail.header {
            self.signature(l);
            if !self.is_patch {
                self.mail.revert |= s.starts_with("This reverts commit");
                if let Some(m) = s.cap(r"(?:BUG: K.|UB)SAN: |Call Trace:|stable@|syzkaller") {
                    self.mail.needs_fixes = m[0].to_owned();
                }
            }
            self.fixes(l);
        } else if s.has(r"(?i)^Subject:.*\b(?:checkpatch|sparse|smatch)\b[^:]") {
            self.warn(
                "EMAIL_SUBJECT",
                "A patch subject line should describe the change not the tool that found it",
                &l.curr(),
            );
        }
        if l.file.is_empty()
            && !self.mail.separator
            && s.has(r"(?i)^\s*change-id:")
            && self.error(
                "GERRIT_CHANGE_ID",
                "Remove Gerrit Change-Id's before submitting upstream",
                &l.curr(),
            )
        {
            self.edits.delete(i);
        }
        if self.mail.log {
            self.mail.stack|=s.has(r"^(?:\s*(?:WARNING:|BUG:|\[\s*\d+\.\d{6}\s*\]|\[<[0-9a-fA-F]{8,}>\]|#\d+\s*\[[0-9a-fA-F]+\]\s*\w+ at [0-9a-fA-F]+)|(?:\s+\w+:\s+[0-9a-fA-F]+){3})");
            if !self.mail.long&&crate::text::width(s)>75&&!self.mail.stack && !s.has(r"(?i)^\s*(?:[\w/.]+\s+\|\s+\d+|(?:[\w.+\-]*/)++[\w.+\-]+:|Fixes:|https?:|Link:|Closes:|$signature_tags)"){
                self.warn("COMMIT_LOG_LONG_LINE","Prefer a maximum 75 chars per line (possible unwrapped commit description?)",&l.curr());
                self.mail.long=true;
            }
            if s.trim_ascii().is_empty() {
                self.mail.stack = false;
            }
            if let Some(m) = s.cap(r"^\s*(\w+:)\s*(\S+)") {
                let (tag, val) = (m.get(1), m.get(2));
                if matches!(tag, "Link:" | "Closes:") {
                    if !val.has(r"^https?://") {
                        self.warn(
                            "COMMIT_LOG_WRONG_LINK",
                            format!("'{tag}' should be followed by a public http(s) link"),
                            &l.curr(),
                        );
                    }
                } else if val.starts_with("http") {
                    if tag.has(r"(?i)^v(?:ersion)?\d+") {
                        self.warn(
                            "COMMIT_LOG_VERSIONING",
                            "Patch version information should be after the --- line",
                            &l.curr(),
                        );
                    } else {
                        self.warn(
                            "COMMIT_LOG_USE_LINK",
                            format!(
                                "Unknown link reference '{tag}', use 'Link:' or 'Closes:' instead"
                            ),
                            &l.curr(),
                        );
                    }
                }
            }
            if s.starts_with('#')
                && self.warn(
                    "COMMIT_COMMENT_SYMBOL",
                    "Commit log lines starting with '#' are dropped by git as comments",
                    &l.curr(),
                )
            {
                self.edits.lines[i].insert(0, ' ');
            }
        }
        if (self.mail.header || self.mail.log) && raw.has(r"(?:SUBJECT|BLURB) HERE") {
            self.error("PLACEHOLDER_USE", "Placeholder text detected", &l.curr());
        }
        if self.mail.log && !self.mail.stack {
            self.commit_id(l);
        }
        if raw.contains("http") && raw.has(r"http.*\b$obsolete_archives") {
            self.warn("PREFER_LORE_ARCHIVE","Use lore.kernel.org archive links when possible - see https://lore.kernel.org/lists.html",&l.curr());
        }
        if !self.mail.changed_files&&!self.mail.log&&s.has(r"^(?:(?:new|deleted) file mode\s*\d+|rename (?:from|to) [\w/.\-]+)\s*$|\{\s*[\w/.\-]*\s*=>\s*[\w/.\-]*\s*\}"){
            self.is_patch=true;self.mail.changed_files=true;
            self.warn("FILE_PATH_CHANGES","added, moved or deleted file(s), does MAINTAINERS need updating?",&l.curr());
        }
        if !self.mail.log
            && s.has(r"^new file mode\s*\d+\s*$")
            && l.file.has(r"^Documentation/devicetree/bindings/.*\.txt$")
        {
            self.warn("DT_SCHEMA_BINDING_PATCH","DT bindings should be in DT schema format. See: Documentation/devicetree/bindings/writing-schema.rst","");
        }
        if l.remaining != 0 && !s.has(r"^(?:[+\- ]|\\ No newline|$)") && !self.run.corrupt {
            self.run.corrupt = true;
            self.error(
                "CORRUPTED_PATCH",
                "patch seems to be corrupt (line wrapped?)",
                &l.curr(),
            );
        }
        if (l.file.is_empty() || s.starts_with('+'))
            && self.reports.strict
            && let Some(pos) = invalid_offset(raw)
        {
            let spaces = blank(raw);
            self.check(
                "INVALID_UTF8",
                "Invalid UTF-8, patch and commit message should be encoded in UTF-8",
                &format!("{}{}^\n", l.curr(), &spaces[..pos]),
            );
        }
        if self.mail.header
            && l.file.is_empty()
            && !raw.has(r"(?i)^(?:\s+(?:\S|$)|commit\b|from\b|[\w-]+:)")
        {
            self.mail.header = false;
            self.mail.log = true;
            self.mail.has_log = true;
        }
        if self.mail.header
            && let Some(m) = raw.cap(r#"^Content-Type:.+charset="(.+)".*$"#)
            && !m[1].has("(?i)utf-8")
        {
            self.mail.charset = true;
        }
        if self.mail.log && self.mail.charset && l.file.is_empty() && !raw.is_ascii() {
            self.warn(
                "UTF8_BEFORE_PATCH",
                "8-bit UTF-8 used in possible commit log",
                &l.curr(),
            );
        }
        if self.mail.log
            && self.opt.tree
            && let Some(root) = &self.opt.root
        {
            for m in s.caps(r"(?:^|\s)(/\S*)") {
                let absolute = m[1].sub(r"(?::\d+)+:?$", "");
                let mut file = absolute.as_str();
                while let Some((_, tail)) = file.split_once('/') {
                    file = tail;
                    if std::path::Path::new(&os(root)).join(os(file)).is_file() {
                        self.warn(
                            "USE_RELATIVE_PATH",
                            "use relative pathname instead of absolute in changelog text",
                            &l.curr(),
                        );
                        break;
                    }
                }
            }
        }
        if self.mail.log || s.starts_with('+') || s.has(r"(?i)^Subject:") {
            self.spelling(l);
        }
        if self.mail.log
            && let Some(m) = s.cap(r"(?i)(^fixes:|\bcommit)\s+([0-9a-f]{6,40})\b")
            && commit_info(self.opt, &m[2], None, &mut self.run.err).is_none()
        {
            self.warn(
                "UNKNOWN_COMMIT_ID",
                format!(
                    "Unknown commit id '{}', maybe rebased or not pulled?",
                    &m[2]
                ),
                &l.curr(),
            );
        }
        if (raw.starts_with('+') || self.mail.log) && !raw.has(r"[bcCdDlMnpPs?\-][rwxsStT-]{9}") {
            self.repeated(l);
        }
    }

    fn fixes(&mut self, l: &Line<'_>) {
        let s = l.code;
        let Some(m) =
            s.cap(r"(?i)^\s*(fixes:?)\s*(?:commit\s*)?([0-9a-f]{5,40})(?:\s*($balanced_parens))?")
        else {
            return;
        };
        self.mail.fixes = true;
        let original = m.get(2);
        let title = inner(m.get(3), '(', ')').unwrap_or("commit title");
        let quoted = inner(title, '"', '"');
        let title = quoted.unwrap_or(title);
        if let Some((id, desc)) = commit_info(
            self.opt,
            original,
            Some(("0123456789ab", title)),
            &mut self.run.err,
        ) && (desc != title
            || m.get(1) != "Fixes:"
            || !s.has(r"(?i)^fixes:? [0-9a-f]{5,40} ($balanced_parens)")
            || !original.has(r"^[0-9a-f]{12,40}$")
            || quoted.is_none())
        {
            let fixed = format!("Fixes: {id} (\"{desc}\")");
            if self.warn("BAD_FIXES_TAG",format!("Please use correct Fixes: style 'Fixes: <12+ chars of sha1> (\"<title line>\")' - ie: '{fixed}'"),&l.curr()){
                self.edits.lines[l.i]=fixed;
            }
        }
    }

    fn commit_id(&mut self, l: &Line<'_>) {
        let s = l.code;
        if s.has(r"(?i)^\s*(?:Link|Patchwork|http|https|BugLink|base-commit):")
            || s.has(r"^This reverts commit [0-9a-f]{7,40}")
        {
            return;
        }
        let has_word = s.has(r"(?i)\bcommit\s+[0-9a-f]{5,}\b")
            || s.has(r"(?i)\bcommit\s*$") && l.next_raw.has(r"(?i)^\s*[0-9a-f]{5,}\b");
        if !has_word
            && (!s.has(r#"(?i)(?:\s|^)[0-9a-f]{12,40}(?:[\s"'(\[]|$)"#)
                || s.has(r"(?i)[<\[][0-9a-f]{12,40}[>\]]|\bfixes:\s*[0-9a-f]{12,40}"))
        {
            return;
        }
        let mut input = s.to_string();
        let mut ctx = l.curr();
        let mut desc = String::from("commit description");
        let mut quotes = false;
        let mut parens = false;
        if s.has(r"(?i)\bcommit(?:\s+[0-9a-f]{5,}|\s*$)") {
            for n in 1..=2 {
                if let Some(m) = input.cap(r"(?i)\bcommit\s+[0-9a-f]{5,}\s*($balanced_parens)") {
                    let title = inner(&m[1], '(', ')').unwrap_or("");
                    let quoted = inner(title, '"', '"');
                    parens = true;
                    quotes = quoted.is_some();
                    desc = quoted.unwrap_or(title).into();
                    break;
                }
                if let Some(next) = l.patch.raw.get(l.i + n) {
                    let _ = write!(input, " {}", next.trim_ascii());
                    let _ = writeln!(ctx, "{next}");
                } else {
                    break;
                }
            }
        }
        if !parens {
            ctx = l.curr();
        }
        let (initial, id, bad_style) =
            if let Some(m) = input.cap(r"(?i)\b(c)ommit\s+([0-9a-f]{5,})\b") {
                let bad = !(12..=40).contains(&m[2].len())
                    || !input.has(r"(?i)\bcommit [0-9a-f]")
                    || !input.has(r"\b[Cc]ommit\s+[0-9a-f]{5,40}[^A-F]");
                (m.get(1), m[2].to_ascii_lowercase(), bad)
            } else if let Some(m) = input.cap(r"(?i)\b([0-9a-f]{12,40})\b") {
                ("c", m[1].to_ascii_lowercase(), true)
            } else {
                return;
            };
        if let Some((id, title)) = commit_info(
            self.opt,
            &id,
            Some(("0123456789ab", &desc)),
            &mut self.run.err,
        ) && (bad_style || !quotes || title != desc)
            && self.mail.last_id != Some(l.i.wrapping_sub(1))
        {
            self.error("GIT_COMMIT_ID",format!("Please use git commit description style 'commit <12+ chars of sha1> (\"<title line>\")' - ie: '{initial}ommit {id} (\"{title}\")'"),&ctx);
        }
        if s.has(r"(?i)\bcommit\s*$") {
            self.mail.last_id = Some(l.i);
        }
    }

    pub(super) fn finish_mail(&mut self) {
        if !self.is_patch || !self.mail.has_log {
            return;
        }
        if self.opt.fixes_tag
            && !self.mail.needs_fixes.is_empty()
            && !self.mail.revert
            && !self.mail.fixes
        {
            self.warn(
                "MISSING_FIXES_TAG",
                format!(
                    "The commit message has '{}', perhaps it also needs a 'Fixes:' tag?",
                    self.mail.needs_fixes
                ),
                "",
            );
        }
        if !self.opt.signoff {
            return;
        }
        if self.mail.signoff == 0 {
            self.error("MISSING_SIGN_OFF", "Missing Signed-off-by: line(s)", "");
        } else if let Some(kind) = self.mail.mismatch {
            if !kind.is_empty() {
                let level = if kind == "email comments" {
                    Check
                } else {
                    Warning
                };
                self.emit(
                    level,
                    "FROM_SIGN_OFF_MISMATCH",
                    format!(
                        "From:/Signed-off-by: {kind} mismatch: 'From: {}' != 'Signed-off-by: {}'",
                        self.mail.author, self.mail.author_sob
                    ),
                    "",
                );
            }
        } else {
            self.error(
                "NO_AUTHOR_SIGN_OFF",
                format!(
                    "Missing Signed-off-by: line by nominal patch author '{}'",
                    self.mail.author
                ),
                "",
            );
        }
    }
}

fn inner(s: &str, start: char, end: char) -> Option<&str> {
    s.strip_prefix(start)?.strip_suffix(end)
}
