// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use crate::context::Statement;

const MODE_FUNCTIONS: &[(&str, usize)] = &[
    (r"\bmodule_param\s*\(", 3),
    (r"\bmodule_param_(?:array|named|string)\s*\(", 4),
    (r"\bmodule_param_array_named\s*\(", 5),
    (
        r"\bdebugfs_create_(?:file|u8|u16|u32|u64|x8|x16|x32|x64|size_t|atomic_t|bool|blob|regset32|u32_array)\s*\(",
        2,
    ),
    (r"\bproc_create(?:_data)?\s*\(", 2),
    (
        r"\b(?:CLASS|DEVICE|SENSOR|SENSOR_DEVICE|IIO_DEVICE)_ATTR\s*\(",
        2,
    ),
    (r"\bIIO_DEV_ATTR_[A-Z_]+\s*\(", 1),
    (r"\bSENSOR_(?:DEVICE_)?ATTR_2\s*\(", 2),
    (r"\bSENSOR_TEMPLATE(?:_2)?\s*\(", 3),
    (r"\b__ATTR\s*\(", 2),
];

fn octal(mode: &str) -> String {
    let mode = mode.trim_ascii();
    if mode.has(r"^0[0-7]{3}$") {
        return mode.to_owned();
    }
    let mut value = 0;
    for flag in mode.split('|').map(str::trim_ascii) {
        value |= match flag {
            "S_IRWXU" => 0o700,
            "S_IRUSR" => 0o400,
            "S_IWUSR" => 0o200,
            "S_IXUSR" => 0o100,
            "S_IRWXG" => 0o070,
            "S_IRGRP" => 0o040,
            "S_IWGRP" => 0o020,
            "S_IXGRP" => 0o010,
            "S_IRWXO" => 0o007,
            "S_IROTH" => 0o004,
            "S_IWOTH" => 0o002,
            "S_IXOTH" => 0o001,
            "S_IRWXUGO" => 0o777,
            "S_IRUGO" => 0o444,
            "S_IWUGO" => 0o222,
            "S_IXUGO" => 0o111,
            _ => 0,
        };
    }
    format!("{value:04o}")
}

fn mode_arg(mut args: &str, pos: usize) -> Option<&str> {
    // Keep each match small even for five-argument calls. A $FuncArg
    // includes balanced nested calls, so splitting on commas is incorrect.
    for _ in 1..pos {
        args = args.cap(r"^\s*$FuncArg\s*,\s*")?.after();
    }
    Some(args.cap(r"^($FuncArg(?:\|\s*$FuncArg)*)\s*[,)]")?.get(1))
}

impl Checker<'_> {
    pub(super) fn permissions(&mut self, l: &Line<'_>, stmt: &Statement) {
        let line = l.code;
        if line.has(r"(?:debugfs_create_\w+|DEVICE_ATTR).*\b(?:S_IWUGO|S_IWOTH|S_IRWXUGO|S_IALLUGO|0[0-7][0-7][2367])\b"){
            self.warn("EXPORTED_WORLD_WRITABLE","Exporting world writable files is usually an error. Consider more restrictive permissions.",&l.curr());
        }
        if stmt.text.contains("DEVICE_ATTR") {
            self.device_attr(l, &stmt.text);
        }
        if !stmt.text.is_empty()
            && line.has(r"module_param|debugfs_create_|proc_create|_ATTR|SENSOR_TEMPLATE")
        {
            for &(p, pos) in MODE_FUNCTIONS {
                let Some((name, val)) = stmt
                    .text
                    .caps(p)
                    .into_iter()
                    .find_map(|m| Some((m.get(0), mode_arg(m.after(), pos)?)))
                else {
                    continue;
                };
                let is_octal = val.has(r"^$Octal$");
                let allow_zero = val == "0"
                    && (name.starts_with("module_param") || name.starts_with("proc_create"));
                if !allow_zero && (val.has(r"^$Int$") && !is_octal || is_octal && val.len() != 4) {
                    self.error(
                        "NON_OCTAL_PERMISSIONS",
                        "Use 4 digit octal (0777) not decimal permissions",
                        &format!("{}\n{}", l.here, stmt.raw(l)),
                    );
                }
                if is_octal
                    && val
                        .trim_end_matches(['u', 'l', 'U', 'L'])
                        .as_bytes()
                        .last()
                        .is_some_and(|c| c & 2 != 0)
                {
                    self.error("EXPORTED_WORLD_WRITABLE","Exporting writable files is usually an error. Consider more restrictive permissions.",&format!("{}\n{}",l.here,stmt.raw(l)));
                }
            }
        }
        if line.contains("S_I") {
            for m in line.caps(r"\b$mode_string\b") {
                let mode = m.get(0);
                let number = octal(mode);
                if self.warn("SYMBOLIC_PERMS",format!("Symbolic permissions '{mode}' are not preferred. Consider using octal permissions '{number}'."),&l.curr()){
                    self.edits.replace(l.i,mode,&number);
                }
            }
        }
        if line.has(r"\bMODULE_LICENSE\s*\(\s*$String\s*\)") {
            let value = l.quoted();
            if !value.has(r#"^"(?:GPL|GPL v2|GPL and additional rights|Dual (?:BSD|MIT|MPL)/GPL|Proprietary)"$"#){
                self.warn("MODULE_LICENSE",format!("unknown module license {value}"),&l.curr());
            }
            if !self.input.file&&value=="\"GPL v2\""&&self.warn("MODULE_LICENSE",r#"Prefer "GPL" over "GPL v2" - see commit bf7fbeeae6db ("module: Cure the MODULE_LICENSE "GPL" vs. "GPL v2" bogosity")"#,&l.curr()){
                self.edits.sub(l.i,r#"\bMODULE_LICENSE\s*\(\s*"GPL v2"\s*\)"#,r#"MODULE_LICENSE("GPL")"#);
            }
        }
        if let Some(m) = line.cap(r"\.extra[12]\s*=\s*&(zero|one|int_max)\b") {
            self.warn("DUPLICATED_SYSCTL_CONST",format!("duplicated sysctl range checking value '{}', consider using the shared one in include/linux/sysctl.h",&m[1]),&l.curr());
        }
        if !stmt.text.is_empty() && line.has(r"struct\s+$dev_id_types\s+\w+\s*\[\s*\]\s*=\s*\{") {
            let stripped = stmt
                .text
                .gsub(r"(?m)^.", "")
                .replace("\\\n", "\n")
                .replace("\"\"", "")
                .replace("0x0", "")
                .gsub(r"[\s$;,0]", "")
                .gsub(r"\.$Ident=", "");
            if ![
                "{}};",
                "{{}}};",
                "ISAPNP_DEVICE_SINGLE_END}};",
                "ISAPNP_CARD_END}};",
                "NULL};",
            ]
            .iter()
            .any(|s| stripped.ends_with(s))
            {
                self.error(
                    "MISSING_SENTINEL",
                    "missing sentinel in ID array",
                    &format!("{}\n{}\n", l.here, stmt.text),
                );
            }
        }
        for m in line.caps(r"\*\s*($Ident)\s+__free\s*\(\s*$Ident\s*\)\s*[,;]") {
            self.error(
                "UNINITIALIZED_PTR_WITH_FREE",
                format!(
                    "pointer '{}' with __free attribute should be initialized",
                    &m[1]
                ),
                &l.curr(),
            );
        }
    }
    fn device_attr(&mut self, l: &Line<'_>, stat: &str) {
        let Some(m)=stat.cap(r"\bDEVICE_ATTR\s*\(\s*(\w+)\s*,\s*\(?\s*(\s*(?:$mode_string|0[0-7]{3})\s*)\s*\)?\s*,\s*(\w+)\s*,\s*(\w+)\s*\)")else{return;};
        let (name, mode, show, store) = (m.get(1), m.get(2), m.get(3), m.get(4));
        let read = format!("{name}_show");
        let write = format!("{name}_store");
        let attr = match octal(mode).as_str() {
            "0644" if show == read && store == write => "DEVICE_ATTR_RW",
            "0444" if show == read && store == "NULL" => "DEVICE_ATTR_RO",
            "0200" if show == "NULL" && store == write => "DEVICE_ATTR_WO",
            "0644" | "0444" | "0200" => {
                let mut rename = String::new();
                for (old, new) in [(show, read), (store, write)] {
                    if old != "NULL" && old != new {
                        let _ = write!(rename, " '{old}' to '{new}'");
                    }
                }
                self.warn(
                    "DEVICE_ATTR_FUNCTIONS",
                    format!("Consider renaming function(s){rename}"),
                    &l.curr(),
                );
                return;
            }
            _ => {
                self.warn(
                    "DEVICE_ATTR_PERMS",
                    format!("DEVICE_ATTR unusual permissions '{mode}' used"),
                    &l.curr(),
                );
                return;
            }
        };
        if self.warn(attr, format!("Use {attr}"), &l.curr())
            && let Some(re) = self.types.bind(
                &format!(r"\bDEVICE_ATTR\s*\(\s*{name}\s*,\s*@\s*,\s*{show}\s*,\s*{store}\s*\)"),
                mode,
            )
        {
            let edit = &mut self.edits.lines[l.i];
            *edit = re.replace(edit, &format!("{attr}({name})"), false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn symbolic_permissions() {
        assert_eq!(octal("S_IRUGO | S_IWUSR"), "0644");
        assert_eq!(octal(" S_IRWXUGO | S_IRUSR "), "0777");
        assert_eq!(mode_arg("foo(a, b), 0666, c)", 2), Some("0666"));
    }
}
