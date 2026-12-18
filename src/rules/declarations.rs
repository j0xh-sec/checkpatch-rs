// SPDX-License-Identifier: GPL-2.0-only
use super::*;

impl Checker<'_> {
    pub(super) fn declarations(&mut self, l: &Line<'_>) {
        let (line, s, i) = (l.code, l.plain.as_ref(), l.i);
        if line.contains('=') {
            if let Some(m)=line.cap(r"^\+$Type\s*$Ident(?:\s+$Modifier)*\s*=\s*($zero_initializer)\s*;")
                &&!l.file.has(r"^tools/testing/selftests/bpf/progs/.*\.c$|^samples/bpf/.*_kern\.c$|/bpf/.*\.bpf\.c$")
                &&self.error("GLOBAL_INITIALISERS",format!("do not initialise globals to {}",&m[1]),&l.curr()){
                self.edits.sub(i,r"(^.$Type\s*$Ident(?:\s+$Modifier)*)\s*=\s*$zero_initializer\s*;","$1;");
            }
            if let Some(m) = line.cap(r"^\+.*\bstatic\s.*=\s*($zero_initializer)\s*;")
                && self.error(
                    "INITIALISED_STATIC",
                    format!("do not initialise statics to {}", &m[1]),
                    &l.curr(),
                )
            {
                self.edits
                    .sub(i, r"(\bstatic\s.*?)\s*=\s*$zero_initializer\s*;", "$1;");
            }
        }
        if s.contains("signed") || s.contains("int") {
            for m in s.caps(r"\b$TypeMisordered\b") {
                self.warn("MISORDERED_TYPE",format!("type '{}' should be specified in [[un]signed] [short|int|long|long long] order",m[0].trim_ascii()),&l.curr());
            }
            for m in s.caps(r"\b($TypeMisordered(\s*\*)*|$C90_int_types)\b") {
                let ty = m[1].trim_ascii();
                if !ty.has(r"\bint\b") || !ty.has(r"\b(?:short|long\s+long|long)\b") {
                    continue;
                }
                let mut new = ty
                    .sub(r"\b\s*int\s*\b", " ")
                    .sub(r"\b\s*(?:un)?signed\b\s*", " ")
                    .sub(r"^const\s+", "");
                if ty.has(r"\bunsigned\b") {
                    new.insert_str(0, "unsigned ");
                }
                if ty.has(r"^const\b") {
                    new.insert_str(0, "const ");
                }
                let new = new.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
                if self.warn(
                    "UNNECESSARY_INT",
                    format!("Prefer '{new}' over '{ty}' as the int is unnecessary"),
                    &l.curr(),
                ) {
                    self.edits.replace(i, ty, &new);
                }
            }
        }
        if line.has(r"\bstatic\s+const\s+char\s*\*\s*(\w+)\s*\[\s*\]\s*=\s*") {
            self.warn(
                "STATIC_CONST_CHAR_ARRAY",
                "static const char * array should probably be static const char * const",
                &l.curr(),
            );
        }
        if line.has(r#"^\+\s*const\s+(char|unsigned\s+char|_*u8|(?:[us]_)?int8_t)\s+\w+\s*\[\s*(?:\w+\s*)?\]\s*=\s*""#)
            && self.warn("STATIC_CONST_CHAR_ARRAY","const array should probably be static const",&l.curr()){
            self.edits.sub(i,r"(^.\s*)const\b","$1static const");
        }
        if line.has(r#"\bstatic\s+char\s+(\w+)\s*\[\s*\]\s*=\s*""#) {
            self.warn(
                "STATIC_CONST_CHAR_ARRAY",
                "static char array declaration should probably be static const char",
                &l.curr(),
            );
        }
        if s.contains("const") {
            if let Some(m) = s.cap(r"\bconst\s+($BasicType)\s+const\b") {
                let found = m.get(1);
                if m.after().has(r"^\s*\*") {
                    self.warn(
                        "CONST_CONST",
                        format!(
                            "'const {found} const *' should probably be 'const {found} * const'"
                        ),
                        &l.curr(),
                    );
                } else if !m.after().has(r"^\s+\w+\s*\[") {
                    self.warn(
                        "CONST_CONST",
                        format!("'const {found} const' should probably be 'const {found}'"),
                        &l.curr(),
                    );
                }
            }
            if let Some(m) = s
                .cap(r"^\+\s*const\s+static\s+($Type)\b")
                .or_else(|| s.cap(r"^\+\s*static\s+($BasicType)\s+const\b"))
                && self.warn(
                    "STATIC_CONST",
                    format!("Move const after static - use 'static const {}'", &m[1]),
                    &l.curr(),
                )
            {
                self.edits.sub(i, r"\bconst\s+static\b", "static const");
                self.edits
                    .sub(i, r"\bstatic\s+($BasicType)\s+const\b", "static const $1");
            }
        }
        if line.has(r"^.\s+(?:static\s+|const\s+)?char\s+\*\s*\w+\s*\[\s*\]\s*=\s*\{") {
            self.warn(
                "STATIC_CONST_CHAR_ARRAY",
                "char * array declaration might be better as static const",
                &l.curr(),
            );
        }
        if let Some(m) =
            line.cap(r"\bsizeof\s*\(\s*($Lval)\s*\)\s*/\s*sizeof\s*\(\s*\1\s*\[\s*0\s*\]\s*\)")
            && self.warn(
                "ARRAY_SIZE",
                format!("Prefer ARRAY_SIZE({})", &m[1]),
                &l.curr(),
            )
        {
            self.edits
                .replace(i, &m[0], &format!("ARRAY_SIZE({})", &m[1]));
        }
        if line.contains('(')
            && let Some(m) = line.cap(r"(\b$Type\s*$Ident)\s*\(\s*\)")
            && self.error(
                "FUNCTION_WITHOUT_ARGS",
                format!(
                    "Bad function definition - {0}() should probably be {0}(void)",
                    &m[1]
                ),
                &l.curr(),
            )
        {
            self.edits
                .sub(i, r"(\b($Type)\s+($Ident))\s*\(\s*\)", "$2 $3(void)");
        }
        if line.has(r"\btypedef\s")
            && !line.has(r"\btypedef\s+$Type\s*\(\s*\*?$Ident\s*\)\s*\(")
            && !line.has(r"\btypedef\s+$Type\s+$Ident\s*\(|\b$typeTypedefs\b|\b__bitwise\b")
        {
            self.warn("NEW_TYPEDEFS", "do not add new typedefs", &l.curr());
        }
        if line.contains('*') || line.has(r"\b$Modifier\b") {
            for (pattern, cast) in [
                (r"(\($NonptrType(\s*(?:$Modifier\b\s*|\*\s*)+)\))", true),
                (
                    r"(\b$NonptrType(\s*(?:$Modifier\b\s*|\*\s*)+)($Ident))",
                    false,
                ),
            ] {
                for m in line.caps(pattern) {
                    let from = m.get(2);
                    let mut to = from.sub(r"^(\S)", " $1").sub(r"\s+$", "");
                    while to.has(r"\*\s+\*") {
                        to = to.sub(r"\*\s+\*", "**");
                    }
                    if !cast {
                        to = to.sub(r"(\b$Modifier$)", "$1 ");
                    }
                    if from == to || !cast && m[3].has(r"^$Modifier$") {
                        continue;
                    }
                    let msg = if cast {
                        format!("\"(foo{from})\" should be \"(foo{to})\"")
                    } else {
                        format!("\"foo{from}bar\" should be \"foo{to}bar\"")
                    };
                    if self.error("POINTER_LOCATION", msg, &l.curr()) {
                        self.edits.replace(i, &m[1], &m[1].replacen(from, &to, 1));
                    }
                }
            }
        }
    }

    pub(super) fn printk(&mut self, l: &Line<'_>) {
        let line = l.code;
        if line.has(r"\b(?!AA_|BUILD_|IDA_|KVM_|RWLOCK_|snd_|SPIN_)(?:[a-zA-Z_]*_)?BUG(?:_ON)?(?:_[A-Z_]+)?\s*\("){
            self.emit(self.file_level(Warning),"AVOID_BUG","Do not crash the kernel unless it is absolutely unavoidable--use WARN_ON_ONCE() plus recovery code (if feasible) instead of BUG() or variants",&l.curr());
        }
        if line.has(r"\bLINUX_VERSION_CODE\b") {
            self.warn("LINUX_VERSION_CODE","LINUX_VERSION_CODE should be avoided, code should be for the version to which it is merged",&l.curr());
        }
        if line.has(r"\bprintk_ratelimit\s*\(") {
            self.warn(
                "PRINTK_RATELIMITED",
                "Prefer printk_ratelimited or pr_<level>_ratelimited to printk_ratelimit",
                &l.curr(),
            );
        }
        if line.has(r"\bprintk\s*\(\s*(?!KERN_[A-Z]+\b)") {
            self.warn(
                "PRINTK_WITHOUT_KERN_LEVEL",
                "printk() should include KERN_<LEVEL> facility level",
                &l.curr(),
            );
        }
        if let Some(m) = line.cap(r"\b(printk(_once|_ratelimited)?)\s*\(\s*KERN_([A-Z]+)") {
            let (func, suffix, orig) = (m.get(1), m.get(2), m.get(3));
            let level = if orig == "WARNING" {
                "warn".into()
            } else {
                orig.to_ascii_lowercase()
            };
            let dev = if level == "debug" { "dbg" } else { &level };
            self.warn("PREFER_PR_LEVEL",format!("Prefer [subsystem eg: netdev]_{dev}{suffix}([subsystem]dev, ... then dev_{dev}{suffix}(dev, ... then pr_{level}{suffix}(...  to {func}(KERN_{orig} ..."),&l.curr());
        }
        if let Some(m) = line.cap(r"\bdev_printk\s*\(\s*KERN_([A-Z]+)") {
            let level = match m.get(1) {
                "WARNING" => "warn".into(),
                "DEBUG" => "dbg".into(),
                s => s.to_ascii_lowercase(),
            };
            self.warn(
                "PREFER_DEV_LEVEL",
                format!("Prefer dev_{level}(... to dev_printk(KERN_{}, ...", &m[1]),
                &l.curr(),
            );
        }
        if let Some(m) = line.cap(r"\b(trace_printk|trace_puts|ftrace_vprintk)\s*\(") {
            self.warn("TRACE_PRINTK",format!("Do not use {}() in production code (this can be ignored if built only with a debug config option)",&m[1]),&l.curr());
        }
        if line.has(r"\bENOSYS\b") {
            self.warn(
                "ENOSYS",
                "ENOSYS means 'invalid syscall nr' and nothing else",
                &l.curr(),
            );
        }
        if !self.input.file
            && line.has(r"\bENOTSUPP\b")
            && self.warn(
                "ENOTSUPP",
                "ENOTSUPP is not a SUSV4 error code, prefer EOPNOTSUPP",
                &l.curr(),
            )
        {
            self.edits.sub(l.i, r"\bENOTSUPP\b", "EOPNOTSUPP");
        }
    }

    pub(super) fn definition_spacing(&mut self, l: &Line<'_>) {
        let (line, s, i) = (l.code, l.plain.as_ref(), l.i);
        if s.contains('{')
            && !s.contains('}')
            && s.has(r"$Type\s*$Ident\s*$balanced_parens\s*\{")
            && !s.has(r"#\s*define\b.*do\s*\{")
            && self.error(
                "OPEN_BRACE",
                "open brace '{' following function definitions go on the next line",
                &l.curr(),
            )
        {
            self.edits.delete(i);
            if let Some(m) = l.raw.cap(r"(^..*$Type\s*$Ident\(.*\)\s*)\{(.*)$") {
                self.edits.insert(i, m[1].trim_ascii_start());
                self.edits.insert(i, "+{");
                if !m[2].trim_ascii().is_empty() {
                    self.edits.insert(i, format!("+\t{}", m[2].trim_ascii()));
                }
            } else {
                self.edits.insert(i, "");
                self.edits.insert(i, "+{");
            }
        }
        if line.has(r"^.\s*\{")
            && let Some(m) = l
                .prev
                .cap(r"^.\s*(?:typedef\s+)?(enum|union|struct)(?:\s+$Ident)?\s*$")
            && self.error(
                "OPEN_BRACE",
                format!("open brace '{{' following {} go on the same line", &m[1]),
                &l.pair(),
            )
            && l.prev.starts_with('+')
            && i > 0
        {
            self.edits.delete(i - 1);
            self.edits.delete(i);
            self.edits
                .insert(i, format!("{} {{", l.prev_raw.trim_ascii_end()));
            let rest = l.raw.sub(r"^(.\s*)\{\s*", "$1\t");
            if !rest.has(r"^\+\s*$") {
                self.edits.insert(i, rest);
            }
        }
        if let Some(m) = line.cap(r"^.\s*(?:typedef\s+)?(enum|union|struct)(?:\s+$Ident){1,2}[={]")
            && self.warn(
                "SPACING",
                format!("missing space after {} definition", &m[1]),
                &l.curr(),
            )
        {
            self.edits.sub(
                i,
                r"^(.\s*(?:typedef\s+)?(?:enum|union|struct)(?:\s+$Ident){1,2})([={])",
                "$1 $2",
            );
        }
        if line.contains('(')
            && let Some(m) = line.cap(r"^.\s*($Declare)\((\s*)\*(\s*)($Ident)(\s*)\)(\s*)\(")
        {
            let ty = m.get(1);
            let mut fixed = ty.to_string();
            if !ty.ends_with('*') && !ty.ends_with(|c: char| c.is_ascii_whitespace()) {
                self.warn("SPACING", "missing space after return type", &l.curr());
                fixed.push(' ');
            }
            for (group, desc) in [
                (2, "after function pointer open parenthesis"),
                (3, "before function pointer name"),
                (5, "after function pointer name"),
                (6, "before function pointer arguments"),
            ] {
                if !m[group].is_empty() {
                    self.warn("SPACING", format!("Unnecessary space {desc}"), &l.curr());
                }
            }
            // Upstream reconstructs the entire declaration whenever SPACING
            // is enabled, including correctly spaced function pointers.
            if self.opt.visible("SPACING") && self.opt.fix {
                self.edits.sub(
                    i,
                    r"^(.\s*)$Declare\s*\(\s*\*\s*$Ident\s*\)\s*\(",
                    &format!("$1{fixed}(*{})(", &m[4]),
                );
            }
        }
    }
}
