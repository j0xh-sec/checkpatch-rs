// SPDX-License-Identifier: GPL-2.0-only
use super::*;

fn attribute_name(name: &str, params: &str) -> Option<String> {
    let base = match name {
        "alias"
        | "aligned"
        | "always_inline"
        | "assume_aligned"
        | "cold"
        | "copy"
        | "designated_init"
        | "gnu_inline"
        | "malloc"
        | "mode"
        | "no_caller_saved_registers"
        | "noclone"
        | "nonstring"
        | "noreturn"
        | "packed"
        | "pure"
        | "section"
        | "used"
        | "weak" => return Some(format!("__{name}{params}")),
        "const" => "__attribute_const__",
        "externally_visible" => "__visible",
        "format" => {
            if let Some(m) = params.cap(r"^\s*\(\s*(\w+)\s*,\s*(.*)") {
                return Some(format!("__{}({}", &m[1], &m[2]));
            }
            "printf|scanf"
        }
        "noinline" => "noinline",
        _ => return None,
    };
    Some(format!("{base}{params}"))
}
impl Checker<'_> {
    pub(super) fn attributes(&mut self, l: &Line<'_>) {
        let line = l.code;
        let uapi = l.file.has(r"\binclude/uapi/");
        if line.has(r"\b$Storage\b") {
            if let Some(m) = line.cap(r"\b($Type)\s+($Storage)\b") {
                self.warn(
                    "STORAGE_CLASS",
                    format!(
                        "storage class '{}' should be located before type '{}'",
                        &m[2], &m[1]
                    ),
                    &l.curr(),
                );
            }
            // The dollar sign before Storage is literal in the pinned checker.
            if !line.has(r"^.\s*$Storage")
                && line
                    .cap(r"^.\s*(.+?)\$Storage\s")
                    .is_some_and(|m| !m[1].has(r"[,)]\s*$"))
            {
                self.warn(
                    "STORAGE_CLASS",
                    "storage class should be at the beginning of the declaration",
                    &l.curr(),
                );
            }
        }
        if line.contains("inline") && line.has(r"\b$Type\s+$Inline\b|\b$Inline\s+$Storage\b") {
            self.error(
                "INLINE_LOCATION",
                "inline keyword should sit between storage class and type",
                &l.curr(),
            );
        }
        if !uapi {
            if let Some(m) = line.cap(r"\b(__inline__|__inline)\b")
                && self.warn(
                    "INLINE",
                    format!("plain inline is preferred over {}", &m[1]),
                    &l.curr(),
                )
            {
                self.edits
                    .sub(l.i, r"\b(?:__inline__|__inline)\b", "inline");
            }
            if let Some(m) = l.raw.cap(r"\b__attribute__\s*\(\s*$balanced_parens\s*\)") {
                let attr = m[1][1..m[1].len() - 1].trim_ascii_start();
                self.compiler_attributes(l, attr);
            }
        }
        if line.contains("weak")&&line.has(r"(?:$Declare|$DeclareMisordered)\s*$Ident\s*$balanced_parens\s*(?:$Attribute)?\s*;")
            &&line.has(r"\b__attribute__\s*\(\s*\(.*\bweak\b|\b__weak\b"){
            self.error("WEAK_DECLARATION","Using weak declarations can have unintended link defects",&l.curr());
        }
        if !uapi
            && !self.userspace(l.file)
            && line.contains("_t")
            && let Some(m) = line.cap(r"\b($Declare)\s*$Ident\s*[=;,\[]")
            && let Some(ty) = m[1].cap(r"\b$typeC99Typedefs\b")
        {
            let ty = ty.get(0);
            let sign = if ty.has(r"^_*[si]") { "s" } else { "u" };
            let bits = ty.cap(r"\d+").map_or("", |d| d.get(0));
            let kernel = format!("{sign}{bits}");
            if self.check(
                "PREFER_KERNEL_TYPES",
                format!("Prefer kernel type '{kernel}' over '{ty}'"),
                &l.curr(),
            ) && let Some(re) = self.types.bind(r"\b@\b", ty)
            {
                let edit = &mut self.edits.lines[l.i];
                *edit = re.replace(edit, &kernel, false);
            }
        }
        if line.contains('(')
            && let Some(m) = line.cap(r"(\(\s*$C90_int_types\s*\)\s*)($Constant)\b")
        {
            let (cast, value) = (m.get(1), m.get(2));
            let mut suffix = String::new();
            if cast.has(r"\bunsigned\b") {
                suffix.push('U');
            }
            if cast.has(r"\blong\s+long\b") {
                suffix.push_str("LL");
            } else if cast.has(r"\blong\b") {
                suffix.push('L');
            }
            if self.warn("TYPECAST_INT_CONSTANT",format!("Unnecessary typecast of c90 int constant - '{cast}{value}' could be '{value}{suffix}'"),&l.curr()){
                let new=value.sub(r"$Int_type$","");
                self.edits.replace(l.i,&m[0],&format!("{new}{suffix}"));
            }
        }
        if line.contains("sizeof") {
            if line.has(r"\bsizeof\s*\(\s*&") {
                self.warn("SIZEOF_ADDRESS", "sizeof(& should be avoided", &l.curr());
            }
            const UNWRAPPED: &str = r"\bsizeof\s+((?:\*\s*)?$Lval|$Type(?:\s+$Lval)?)";
            if let Some(m) = line.cap(UNWRAPPED)
                && self.warn(
                    "SIZEOF_PARENTHESIS",
                    format!("sizeof {0} should be sizeof({0})", &m[1]),
                    &l.curr(),
                )
                && let Some(fixed) = self.edits.lines[l.i].cap(UNWRAPPED)
            {
                let replacement = format!("sizeof({})", fixed[1].trim_ascii());
                let range = fixed.start()..fixed.end();
                self.edits.lines[l.i].replace_range(range, &replacement);
            }
        }
        if line.has(r"^.\s*\bstruct\s+spinlock\s+\w+\s*;") {
            self.warn(
                "USE_SPINLOCK_T",
                "struct spinlock should be spinlock_t",
                &l.curr(),
            );
        }
        if l.plain.has(r#"\bseq_printf\s*\(.*"\s*\)\s*;\s*$"#)
            && !l.quoted().replace("%%", "").contains('%')
            && self.warn(
                "PREFER_SEQ_PUTS",
                "Prefer seq_puts to seq_printf",
                &l.curr(),
            )
        {
            self.edits.sub(l.i, r"\bseq_printf\b", "seq_puts");
        }
    }
    fn compiler_attributes(&mut self, l: &Line<'_>, attr: &str) {
        for m in attr.caps(r"\s*(\w+)\s*($balanced_parens)?") {
            let (original, params) = (m.get(1), m.get(2));
            let Some(new) = attribute_name(original.trim_matches('_'), params) else {
                continue;
            };
            if self.warn(
                "PREFER_DEFINED_ATTRIBUTE_MACRO",
                format!("Prefer {new} over __attribute__(({original}{params}))"),
                &l.curr(),
            ) {
                let edit = &mut self.edits.lines[l.i];
                if let Some((start, tail)) = edit.match_indices(original).find_map(|(index, _)| {
                    let rest = edit[index + original.len()..].trim_ascii_start();
                    let tail = rest.strip_prefix(params)?;
                    let tail = tail
                        .trim_ascii_start()
                        .strip_prefix(',')
                        .map_or(tail, str::trim_ascii_start);
                    Some((index, edit.len() - tail.len()))
                }) {
                    edit.replace_range(start..tail, "");
                }
                if let Some(m) = edit.cap(r"\b__attribute__") {
                    edit.insert_str(m.start(), &format!("{new} "));
                }
                *edit = edit
                    .replacen(&format!("}}{new}"), &format!("}} {new}"), 1)
                    .sub(r" __attribute__\s*\(\s*\(\s*\)\s*\)", "");
            }
        }
        if attr.has("^_*unused") {
            self.warn(
                "PREFER_DEFINED_ATTRIBUTE_MACRO",
                "__always_unused or __maybe_unused is preferred over __attribute__((__unused__))",
                &l.curr(),
            );
        }
    }
}
