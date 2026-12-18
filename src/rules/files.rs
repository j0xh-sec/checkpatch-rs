// SPDX-License-Identifier: GPL-2.0-only
use super::*;

pub(super) fn contains_word(haystack: &str, word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    haystack.match_indices(word).any(|(i, _)| {
        let before = &haystack[..i];
        let after = &haystack[i + word.len()..];
        before.ends_with(ident) != word.starts_with(ident)
            && after.starts_with(ident) != word.ends_with(ident)
    })
}

impl Checker<'_> {
    pub(super) fn general(&mut self, l: &Line<'_>) {
        if l.code.has(r"^\+.*\r") {
            if self.error("DOS_LINE_ENDINGS", "DOS line endings", &l.vet()) {
                self.edits.sub(l.i, r"\s+$", "");
            }
        } else if l.raw.has(r"^\+.*\s$") {
            if self.error("TRAILING_WHITESPACE", "trailing whitespace", &l.vet()) {
                self.edits.sub(l.i, r"\s+$", "");
            }
            self.reports.cleaners = true;
        }
        if l.raw.has(
            r"(?i)\b(?:write to the Free|675\s+Mass\s+Ave|59\s+Temple\s+Pl|51\s+Franklin\s+St)",
        ) {
            self.emit(self.file_level(Error),"FSF_MAILING_ADDRESS","Do not include the paragraph about writing to the Free Software Foundation's mailing address from the sample GPL notice. The FSF has changed addresses in the past, and may do so again. Linux already includes a copy of the GPL.",&l.vet());
        }
        if l.file.contains("Kconfig") && l.code.has(r"^\+\s*(?:config|menuconfig|choice)\b") {
            self.kconfig(l);
        }
        if l.file == "MAINTAINERS" {
            self.maintainers(l);
        }
        if self.opt.root.is_some()
            && ((l.file.has(r"\.dtsi?$") && l.code.has(r#"^\+\s*compatible\s*=\s*""#))
                || (l.file.has(r"\.[ch]$") && l.code.has(r#"^\+.*\.compatible\s*=\s*""#)))
        {
            self.bindings(l);
        }
        if l.file.has(r"\.(?:dts|dtsi|dtso)$")
            && let Some(m) = l
                .code
                .cap(r#"^\+\s*(phy-mode|phy-connection-type)\s*=\s*""#)
            && self.near_comment(l).is_empty()
        {
            let mode = l.quoted();
            if mode.has(r#"^"rgmii(?:|-rxid|-txid)"$"#) {
                self.warn("UNCOMMENTED_RGMII_MODE",format!("{} {mode} without comment -- delays on the PCB should be described, otherwise use \"rgmii-id\"",&m[1]),&l.curr());
            }
        }
        if l.number == self.license_line {
            if l.raw.has(r"^[ +]\s*#!\s*/") {
                self.license_line = 2;
            } else if l.raw.starts_with('+') {
                self.license(l);
            }
        }
        if l.raw.starts_with('+') && contains_word(l.raw, l.file) {
            self.warn(
                "EMBEDDED_FILENAME",
                "It's generally not useful to have the filename in the file",
                &l.curr(),
            );
        }
    }
    fn kconfig(&mut self, l: &Line<'_>) {
        let mut needed = false;
        let mut help = false;
        let mut length = 0;
        let mut pos = l.i + 1;
        while let Some(line) = l.patch.code.get(pos) {
            pos += 1;
            if line.starts_with('-') {
                continue;
            }
            if !line.starts_with(['+', ' ']) {
                break;
            }
            if line.has(r#"^\+\s*(?:bool|tristate|prompt)\s*["']"#) {
                needed = true;
                continue;
            }
            if line.has(r"^\+\s*help\s*$") {
                help = true;
                continue;
            }
            let content = line[1..].split('#').next().unwrap_or("").trim_ascii_start();
            if content.is_empty() {
                continue;
            }
            if content
                .has(r"^(?:config|menuconfig|choice|endchoice|if|endif|menu|endmenu|source)\b")
            {
                break;
            }
            if help {
                length += 1;
            }
        }
        if needed && length < self.opt.min_conf {
            let ctx = format!(
                "{}\n{}\n",
                l.here,
                l.patch.raw_range(l.i, pos.saturating_sub(2).max(l.i))
            );
            self.warn("CONFIG_DESCRIPTION",format!("please write a help paragraph that fully describes the config symbol with at least {} lines",self.opt.min_conf),&ctx);
        }
    }
    fn maintainers(&mut self, l: &Line<'_>) {
        let Some(cur) = l.raw.cap(r"^\+([A-Z]):\s*(.*)") else {
            return;
        };
        if !l.raw.has(r"^\+[A-Z]:\t\S")
            && self.warn(
                "MAINTAINERS_STYLE",
                "MAINTAINERS entries use one tab after TYPE:",
                &l.curr(),
            )
        {
            self.edits.sub(l.i, r"^(\+[A-Z]):\s*", "$1:\t");
        }
        let Some(prev) = l.prev_raw.cap(r"^[+ ]([A-Z]):\s*(.*)") else {
            return;
        };
        let (a, b) = (cur.get(1), prev.get(1));
        const ORDER: &str = "MRLSWQBCPTFXNK";
        if !ORDER.contains(a) {
            self.warn(
                "MAINTAINERS_STYLE",
                format!("Unknown MAINTAINERS entry type: '{a}'"),
                &l.curr(),
            );
        } else if ORDER.find(a) < ORDER.find(b) {
            self.warn(
                "MAINTAINERS_STYLE",
                format!("Misordered MAINTAINERS entry - list '{a}:' before '{b}:'"),
                &l.pair(),
            );
        } else if a == b && matches!(a, "F" | "X") && prev[2] > cur[2] {
            self.warn(
                "MAINTAINERS_STYLE",
                "Misordered MAINTAINERS entry - list file patterns in alphabetic order",
                &l.pair(),
            );
        }
    }
    fn license(&mut self, l: &Line<'_>) {
        let file = l.file;
        let header = file.has(r"\.[hsS]$");
        let comment = if header {
            if self.opt.spdx_cxx { "// or /*" } else { "/*" }
        } else if file.has(r"\.(c|rs|dts|dtsi)$") {
            "//"
        } else if self.license_line == 2 || file.has(r"\.(sh|pl|py|awk|tc|yaml)$") {
            "#"
        } else if file.ends_with(".rst") {
            ".."
        } else {
            ""
        };
        let body = &l.raw[1..];
        let allowed = |text: &str| {
            if header && self.opt.spdx_cxx {
                text.starts_with("//") || text.starts_with("/*")
            } else {
                text.starts_with(comment)
            }
        };
        if file.has(r"\.[chsS]$")
            && l.raw.contains("SPDX-License-Identifier:")
            && !allowed(body.trim_ascii_start())
        {
            self.warn(
                "SPDX_LICENSE_TAG",
                format!("Improper SPDX comment style for '{file}', please use '{comment}' instead"),
                &l.curr(),
            );
        }
        let proper = if header && self.opt.spdx_cxx {
            body.starts_with("//") || body.contains("/* SPDX-License-Identifier: ")
        } else {
            body.strip_prefix(comment)
                .is_some_and(|t| t.starts_with(" SPDX-License-Identifier: "))
        };
        if !comment.is_empty() && !proper {
            self.warn(
                "SPDX_LICENSE_TAG",
                format!(
                    "Missing or malformed SPDX-License-Identifier tag in line {}",
                    self.license_line
                ),
                &l.curr(),
            );
        } else if let Some((_, rest)) = l.raw.split_once("SPDX-License-Identifier: ") {
            let license = format!("SPDX-License-Identifier: {rest}");
            if !self.valid_license(&license) {
                self.warn(
                    "SPDX_LICENSE_TAG",
                    format!("'{license}' is not supported in LICENSES/..."),
                    &l.curr(),
                );
            }
            if file.starts_with("Documentation/devicetree/bindings/")
                && !license.has(r"GPL-2\.0(?:-only)? OR BSD-2-Clause")
                && self.emit(
                    self.file_level(Warning),
                    "SPDX_LICENSE_TAG",
                    "DT binding documents should be licensed (GPL-2.0-only OR BSD-2-Clause)",
                    &l.curr(),
                )
            {
                self.edits.sub(
                    l.i,
                    "SPDX-License-Identifier: .*",
                    "SPDX-License-Identifier: (GPL-2.0-only OR BSD-2-Clause)",
                );
            }
            if file.starts_with("include/dt-bindings/")
                && !license.has(r"GPL-2\.0(?:-only)? OR \S+")
            {
                self.warn(
                    "SPDX_LICENSE_TAG",
                    "DT binding headers should be licensed (GPL-2.0-only OR .*)",
                    &l.curr(),
                );
            }
        }
    }
}
