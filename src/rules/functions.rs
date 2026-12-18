// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use crate::context::Statement;

impl Checker<'_> {
    pub(super) fn functions(&mut self, l: &Line<'_>, stmt: &Statement) {
        if l.file.ends_with(".h")
            && l.code.contains("extern")
            && l.code.has(r"^\+\s*extern\s+$Type\s*$Ident\s*\(")
            && self.check(
                "AVOID_EXTERNS",
                "extern prototypes should be avoided in .h files",
                &l.curr(),
            )
        {
            self.edits.sub(l.i, r"(.*)\bextern\b\s*(.*)", "$1$2");
        }
        let stat = &stmt.text;
        if l.file.ends_with(".c") && !stat.is_empty() {
            if let Some(m) = stat.cap(r"(?s)^.\s*(?:extern\s+)?$Type\s+($Ident)(\s*)\(") {
                if stmt.body().has(r"^\s*;") {
                    self.warn(
                        "AVOID_EXTERNS",
                        "externs should be avoided in .c files",
                        &l.curr(),
                    );
                }
                if m[2].contains('\n') {
                    self.warn(
                        "FUNCTION_ARGUMENTS",
                        "arguments for function declarations should follow identifier",
                        &l.curr(),
                    );
                }
            } else if let Some(m) = stat.cap(r"^\+extern struct\s+(\w+)\s+(\w+)\[\];") {
                if !self.run.linker_symbols.iter().any(|s| m[2].contains(s)) {
                    self.warn("AVOID_EXTERNS",format!("found a file-scoped extern type:{} name:{} in .c file\nis this a linker symbol ?",&m[1],&m[2]),&l.curr());
                }
            } else if stat.has(r"^.\s*extern\s+") {
                self.warn(
                    "AVOID_EXTERNS",
                    "externs should be avoided in .c files",
                    &l.curr(),
                );
            }
        }
        if stat.contains('(') {
            if let Some(m)=stat.cap(r"(?s)^.\s*(?:extern\s+)?$Type\s*(?:$Ident|\(\s*\*\s*$Ident\s*\))\s*\(\s*([^{]+)\s*\)\s*;")
                &&&m[1]!="void"{
                for a in m[1].trim_ascii().caps(r"\s*($Type\s*(?:$Ident|\(\s*\*\s*$Ident?\s*\)\s*$balanced_parens)?)"){
                    let arg=a[1].trim_ascii();
                    if arg.has(r"^$Type$")&&!arg.has(r"enum\s+$Ident$"){
                        self.warn("FUNCTION_ARGUMENTS",format!("function definition argument '{arg}' should also have an identifier name"),&l.curr());
                    }
                }
            }
            if stat.contains('{')
                && let Some(m) =
                    stat.cap(r"(?s)^.\s*(?:$Storage\s+)?$Type\s*($Ident)\s*$balanced_parens\s*\{")
            {
                self.function = Some(m[1].to_owned());
                let mut here = format!("{}\n", l.here);
                let mut ok = false;
                for (n, line) in l.patch.lines_from(l.i).take(stmt.count()).enumerate() {
                    let _ = writeln!(here, "{line}");
                    if line.has(r"^[ +]\{") || n == 0 && line.contains('{') {
                        ok = true;
                    }
                    if line.has(r"^[ +].*\{") {
                        break;
                    }
                }
                if !ok {
                    self.error(
                        "OPEN_BRACE",
                        "open brace '{' following function definitions go on the next line",
                        &here,
                    );
                }
            }
        }
        if let Some(m) = l.raw.cap(r#"\b__setup\("([^"]*)""#)
            && !l.patch.setup.iter().any(|row| row.contains(&m[1]))
        {
            self.check("UNDOCUMENTED_SETUP","__setup appears un-documented -- check Documentation/admin-guide/kernel-parameters.txt",&l.curr());
        }
    }
}
