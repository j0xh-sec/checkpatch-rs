// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use crate::context::Statement;
use crate::context::deparenthesize;

impl Checker<'_> {
    pub(super) fn calls(&mut self, l: &Line<'_>, statement: &Statement) {
        let (line, stat) = (l.code, &statement.text);
        if stat.contains('"')
            && stat
                .cap(r"(?s)^\+(?![^{]*\{\s*).*\b(\w+)\s*\(.*$String\s*,")
                .is_some_and(|m| !m[1].has(r"^_*volatile_*$"))
        {
            self.pointer_formats(l, statement);
        }
        if line.contains("memset")
            && let Some(m) =
                stat.cap(r"^\+.*?\bmemset\s*\(\s*$FuncArg\s*,\s*$FuncArg\s*,\s*$FuncArg\s*\)")
        {
            if m[12].has("(?i)^(?:0x)?0$") {
                self.error(
                    "MEMSET",
                    "memset to 0's uses 0 as the 2nd argument, not the 3rd",
                    &format!("{}\n{stat}\n", l.here),
                );
            } else if m[12].has("(?i)^(?:0x)?1$") {
                self.warn(
                    "MEMSET",
                    "single byte memset is suspicious. Swapped 2nd/3rd argument?",
                    &format!("{}\n{stat}\n", l.here),
                );
            }
        }
        if !self.userspace(l.file) && line.contains("cpy") {
            for (p, kind, msg) in [
                (
                    r"\bstrcpy\s*\(",
                    "STRCPY",
                    "Prefer strscpy over strcpy - see: https://github.com/KSPP/linux/issues/88",
                ),
                (
                    r"\bstrlcpy\s*\(",
                    "STRLCPY",
                    "Prefer strscpy over strlcpy - see: https://github.com/KSPP/linux/issues/89",
                ),
                (
                    r"\bstrncpy\s*\(",
                    "STRNCPY",
                    "Prefer strscpy, strscpy_pad, or __nonstring over strncpy - see: https://github.com/KSPP/linux/issues/90",
                ),
            ] {
                if line.has(p) {
                    self.warn(kind, msg, &l.curr());
                }
            }
        }
        if l.raw.contains("ethtool_sprintf") {
            if line.has(r"\bethtool_sprintf\s*\(\s*$FuncArg\s*,\s*$FuncArg\s*\)")
                && self.warn(
                    "PREFER_ETHTOOL_PUTS",
                    "Prefer ethtool_puts over ethtool_sprintf with only two arguments",
                    &l.curr(),
                )
            {
                self.edits.sub(
                    l.i,
                    r"\bethtool_sprintf\s*\(\s*($FuncArg)\s*,\s*($FuncArg)",
                    "ethtool_puts($1, $7)",
                );
            }
            if l.raw
                .has(r#"\bethtool_sprintf\s*\(\s*$FuncArg\s*,\s*"%s"\s*,\s*$FuncArg\s*\)"#)
                && self.warn(
                    "PREFER_ETHTOOL_PUTS",
                    "Prefer ethtool_puts over ethtool_sprintf with standalone \"%s\" specifier",
                    &l.curr(),
                )
            {
                self.edits.sub(
                    l.i,
                    r#"\bethtool_sprintf\s*\(\s*($FuncArg)\s*,\s*"%s"\s*,\s*($FuncArg)"#,
                    "ethtool_puts($1, $7)",
                );
            }
        }
        if stat.is_empty() {
            return;
        }
        if (line.contains("min") || line.contains("max"))
            && let Some(m) = stat.cap(r"^\+.*?\b(min|max)\s*\(\s*$FuncArg\s*,\s*$FuncArg\s*\)")
            && (!m[2].is_empty() || !m[7].is_empty())
        {
            let (a, b) = (deparenthesize(&m[2]), deparenthesize(&m[7]));
            let cast = if a.is_empty() {
                b
            } else if b.is_empty() || a == b {
                a
            } else {
                format!("{a} or {b}")
            };
            self.warn(
                "MINMAX",
                format!(
                    "{0}() should probably be {0}_t({cast}, {1}, {2})",
                    &m[1], &m[3], &m[8]
                ),
                &format!("{}\n{stat}\n", l.here),
            );
        }
        if line.contains("usleep_range")
            && !self.userspace(l.file)
            && let Some(m) =
                stat.cap(r"^\+.*?\busleep_range\s*\(\s*($FuncArg)\s*,\s*($FuncArg)\s*\)")
        {
            if m[1] == m[7] {
                self.warn("USLEEP_RANGE","usleep_range should not use min == max args;  see function description of usleep_range().",&format!("{}\n{stat}\n",l.here));
            } else if m[1].has(r"^\d+$")
                && m[7].has(r"^\d+$")
                && m[1].parse::<f64>().ok() > m[7].parse::<f64>().ok()
            {
                self.warn("USLEEP_RANGE","usleep_range args reversed, use min then max;  see function description of usleep_range().",&format!("{}\n{stat}\n",l.here));
            }
        }
        if line.has(r"\bsscanf\b") {
            let raw = statement.raw(l);
            let here = format!("{}\n{raw}\n", l.here);
            if !stat.has(r"$Ident\s*=\s*sscanf\s*$balanced_parens|\bsscanf\s*$balanced_parens\s*$Compare|$Compare\s*\bsscanf\s*$balanced_parens"){
                self.warn("NAKED_SSCANF","unchecked sscanf return value",&here);
            }
            if raw.has(r#"\bsscanf\b\s*\(\s*$FuncArg\s*,\s*"%(?i:ll[udxi]|[udxi]ll|ll|[hl]h?[udxi]|[udxi][hl]h?|[hl]h?|[udxi])""#){
                self.warn("SSCANF_TO_KSTRTO","Prefer kstrto<type> to single variable sscanf",&here);
            }
        }
    }
    fn pointer_formats(&mut self, l: &Line<'_>, stmt: &Statement) {
        let mut px = false;
        for i in l.i..(l.i + stmt.count()).min(l.patch.code.len()) {
            let Some(m) = l.patch.code(i).cap(r"$String") else {
                continue;
            };
            let fmt = l
                .patch
                .lines_from(i)
                .next()
                .unwrap_or("")
                .get(m.start()..m.end())
                .unwrap_or("")
                .replace("%%", "");
            for m in fmt.caps(r"(%[*\d.]*p(\w)(\w*))") {
                let (spec, ext, qualifier) = (m.get(1), m.get(2), m.get(3));
                if !"4SsBKRraEehMmIiUDdgVCbGNOxtf".contains(ext)
                    || ext == "f" && !qualifier.starts_with('w')
                    || ext == "4" && !qualifier.has(r"^c(?:[hlbc]|hR)$")
                {
                    let (level, usage) = if spec.contains("pf") {
                        (Warning, " - use %ps instead")
                    } else if spec.contains("pF") {
                        (Warning, " - use %pS instead")
                    } else if spec.contains("pA") {
                        (Error, " - '%pA' is only intended to be used from Rust code")
                    } else {
                        (Warning, "")
                    };
                    self.emit(
                        level,
                        "VSPRINTF_POINTER_EXTENSION",
                        format!("Invalid vsprintf pointer extension '{spec}'{usage}"),
                        &format!("{}\n{}\n", l.here, stmt.raw(l)),
                    );
                    break;
                }
                if ext == "x" && !px {
                    self.warn("VSPRINTF_SPECIFIER_PX","Using vsprintf specifier '%px' potentially exposes the kernel memory layout, if you don't really need the address please consider using '%p'.",&format!("{}\n{}\n",l.here,stmt.raw(l)));
                    px = true;
                }
            }
        }
    }
}
