// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use crate::context::lines;

const ADVICE: &str = include_str!("../../data/macro-advice.txt");

// Replace the innermost paired groups first. The suffix u makes a call
// look like either an identifier or a number to the exception tests.
fn flatten(body: &str) -> String {
    let body = body.replace(COMMENT, "").gsub(r"\\\n.", "");
    let mut flat = body.trim_ascii().to_owned();
    for rules in [
        &[
            (r"\([^()]*\)", "1u"),
            (r"\{[^{}]*\}", "1u"),
            (r".\[[^\[\]]*\]", "1u"),
        ][..],
        &[(r"($String)\s*$Ident", "$1"), (r"$Ident\s*($String)", "$1")],
    ] {
        while let Some((p, r)) = rules.iter().find(|&&(p, _)| flat.has(p)) {
            let next = flat.sub(p, r);
            if next == flat {
                break;
            }
            flat = next;
        }
    }
    flat.gsub(r"\b_*asm_*\s+_*volatile_*\b", "asm_volatile")
}

fn simple_value(flat: &str) -> bool {
    flat.is_empty()
        || flat.has(r"^(?:$Ident|-?$Constant)[,;]$|^[!~-]?(?:$Lval|$Constant)$|^'XX?'$")
        || flat.has(r#"$Declare|module_param_named|MODULE_PARM_DESC|DECLARE_PER_CPU|DEFINE_PER_CPU|static_assert|__typeof__\(|union|struct|\.$Ident\s*=\s*|^"|"$|^\["#)
        || flat.has(r"^\.\s*$Ident\s*=|^#\s*(?:$Ident|$Constant)\s*$|^case\b|^do\s*$Constant\s*while\s*$Constant;?$|^while\s*$Constant\s*$Constant\s*$|^for\s*$Constant(?:\s+(?:$Ident|-?$Constant))?$|^do\s*\{|^\(\{")
}

impl Checker<'_> {
    pub(super) fn macros(&mut self, l: &Line<'_>) {
        let line = l.code;
        if line.has(r"#\s*define.*\\\s+$")
            && self.warn(
                "WHITESPACE_AFTER_LINE_CONTINUATION",
                r"Whitespace after \ makes next lines useless",
                &l.curr(),
            )
        {
            self.edits.sub(l.i, r"\s+$", "");
        }
        self.asm_include(l);
        if l.file.ends_with("/vmlinux.lds.h") {
            self.run
                .linker_symbols
                .extend(line.caps(r"\w+").iter().map(|m| m[0].to_owned()));
            return;
        }
        if !line.has(r"^.\s*#\s*define\s*$Ident") {
            if !l.prev.has(r"^..*\\$")
                && line.ends_with('\\')
                && !line.has(r"^\+\s*#|^\+.*\b(?:__asm__|asm)\b")
            {
                self.warn(
                    "LINE_CONTINUATIONS",
                    "Avoid unnecessary line continuations",
                    &l.curr(),
                );
            }
            return;
        }
        let statement = l.statement(0);
        let ctx = statement.text.trim_end_matches('\n');
        let here = l.context(lines(ctx));
        let (args, body) = ctx
            .cap(r"^.\s*#\s*define\s+$Ident(\([^)]*\))?\s*")
            .map_or(("", ctx), |m| (m.get(1), m.after()));
        let flat = flatten(body);
        if !simple_value(&flat)
            && !ctx.has(r"^.\s*#\s*define\s+TRACE_(?:SYSTEM|INCLUDE_FILE|INCLUDE_PATH)\b")
        {
            if flat.has(r"^\s*if\b") {
                self.error("MULTISTATEMENT_MACRO_USE_DO_WHILE","Macros starting with if should be enclosed by a do - while loop to avoid possible if/else logic defects",&here);
            } else if flat.contains(';') {
                self.warn("MULTISTATEMENT_MACRO_USE_DO_WHILE","Non-declarative macros with multiple statements should be enclosed in a do - while loop",&format!("{here}\nBUT SEE:\n{ADVICE}"));
            } else {
                self.error(
                    "COMPLEX_MACRO",
                    "Macros with complex values should be enclosed in parentheses",
                    &format!("{here}\nBUT SEE:\n{ADVICE}"),
                );
            }
        }
        if !args.is_empty() {
            let args = args[1..args.len() - 1].gsub(r"\s+", "").gsub(r"\\\+?", "");
            let body = body
                .gsub(r"\\?\n[+ ]", "")
                .replace(COMMENT, "")
                .gsub(r"\s+", " ");
            for arg in args
                .split(',')
                .filter(|s| s.has(r"^\w+$") && !s.eq_ignore_ascii_case("type"))
            {
                self.macro_arg(arg, body.trim_ascii(), &here);
            }
        }
        if ctx.has(r"\b(?:goto|return)\b")
            && (!ctx.contains("##") || ctx.has(r"##\s*(?:__VA_ARGS__|args)\b"))
        {
            self.warn(
                "MACRO_WITH_FLOW_CONTROL",
                "Macros with flow control statements should be avoided",
                &here,
            );
        }
        let joined = ctx.gsub(r"\\\n.", "").replace(COMMENT, " ");
        if let Some(m)=joined.cap(r"^\+\s*#\s*define\s+$Ident\s*$balanced_parens\s*do\s*\{(.*)\s*}\s*while\s*\(\s*0\s*\)\s*([;\s]*)\s*$"){
            if m[2].matches(';').count()==1&&!m[2].has(r"^\s*(?:if|while|for|switch)\b"){
                self.warn("SINGLE_STATEMENT_DO_WHILE_MACRO","Single statement macros should not use a do {} while (0) loop",&here);
            }
            if !m[3].is_empty(){
                self.warn("DO_WHILE_MACRO_WITH_TRAILING_SEMICOLON","do {} while (0) macros should not be semicolon terminated",&here);
            }
        }else if joined.has(r"^\+\s*#\s*define\s+$Ident.*;\s*$"){
            self.warn("TRAILING_SEMICOLON","macros should not use a trailing semicolon",&here);
        }
    }

    fn macro_arg(&mut self, arg: &str, body: &str, here: &str) {
        let Some(name) = self.types.bind(r"\b@\b", arg) else {
            return;
        };
        if !name.is_match(body) {
            if !matches!(body, "" | "0") {
                self.warn(
                    "MACRO_ARG_UNUSED",
                    format!("Argument '{arg}' is not used in function-like macro"),
                    here,
                );
            }
            return;
        }
        let mut tmp = body.to_owned();
        for p in [
            r"\b(?:__must_be_array|offsetof|sizeof|sizeof_field|__stringify|typeof|__typeof__|__builtin\w+|typecheck\s*\(\s*$Type\s*,|#+)\s*\(*\s*@\s*\)*\b",
            r"#+\s*@\b",
            r"\b@\s*##",
        ] {
            if let Some(re) = self.types.bind(p, arg) {
                tmp = re.replace(&tmp, "", true);
            }
        }
        if name.all(&tmp).nth(1).is_some() {
            self.check(
                "MACRO_ARG_REUSE",
                format!("Macro argument reuse '{arg}' - possible side-effects?"),
                here,
            );
        }
        if let Some(re) = self
            .types
            .bind(r"($Operators)?\s*\b@\b\s*($Operators)?", arg)
            && let Some(m) = re.find(&tmp)
            && [m.get(1), m.get(2)].iter().any(|v| !matches!(*v, "" | ","))
        {
            self.check(
                "MACRO_ARG_PRECEDENCE",
                format!(
                    "Macro argument '{arg}' may be better as '({arg})' to avoid precedence issues"
                ),
                here,
            );
        }
    }
}
