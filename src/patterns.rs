// SPDX-License-Identifier: GPL-2.0-only
//! Shared fragments for C declarations, expressions, mail and logging.
//! Expand them once per pattern. Enclose each fragment in a non-capturing
//! group, so that a caller can use alternation or a quantifier safely.
use std::collections::BTreeSet;

#[derive(Default, Clone, PartialEq, Eq)]
pub struct Types {
    pub extra: BTreeSet<String>,
    pub modifiers: BTreeSet<String>,
    pub typedefs: BTreeSet<String>,
}

const MISORDERED: &str = r"char\s+(?:un)?signed|int\s+(?:(?:un)?signed\s+)?short\s|int\s+short\s+(?:un)?signed|short\s+int\s+(?:un)?signed|(?:un)?signed\s+int\s+short|short\s+(?:un)?signed|long\s+int\s+(?:un)?signed|int\s+long\s+(?:un)?signed|long\s+(?:un)?signed\s+int|int\s+(?:un)?signed\s+long|int\s+(?:un)?signed|int\s+long\s+long\s+(?:un)?signed|long\s+long\s+int\s+(?:un)?signed|long\s+long\s+(?:un)?signed\s+int|long\s+long\s+(?:un)?signed|long\s+(?:un)?signed";
const TYPE_ROOT: &str = r"void|(?:(?:un)?signed\s+)?(?:char|short\s+int|short|int|long\s+int|long\s+long\s+int|long\s+long|long)|(?:un)?signed|float|double|bool|(?:struct|union|enum)\s+$Ident|$Ident(?:_t|_handler|_handler_fn)|$Misordered";
const TYPE_SUFFIX: &str = r"(?:(?:\s|\*|\[\])+\s*const|(?:\s|\*\s*(?:const\s*)?|\[\])+|(?:\s*\[\s*\])+){0,4}(?:\s+$Inline|\s+$Modifier)*";

impl Types {
    /// PCRE2 limits the size of compiled bytecode. Large external dictionaries
    /// can exceed that limit when a rule mentions several declarations. Keep
    /// only literals that occur in the subject, in the same alternation order.
    pub fn relevant(&self, text: &str) -> Self {
        fn present(words: &BTreeSet<String>, text: &str) -> BTreeSet<String> {
            words
                .iter()
                .filter(|w| text.contains(w.as_str()))
                .cloned()
                .collect()
        }
        Self {
            extra: present(&self.extra, text),
            modifiers: present(&self.modifiers, text),
            typedefs: present(&self.typedefs, text),
        }
    }

    /// Bind a literal value at the @ markers of a rule without treating input as code.
    pub fn bind(&self, pattern: &str, value: &str) -> Option<crate::regex::Regex> {
        let literal = format!(r"\Q{}\E", value.replace(r"\E", r"\E\\E\Q"));
        crate::regex::Regex::new(&self.expand(pattern).0.replace('@', &literal)).ok()
    }
    pub fn expand(&self, pattern: &str) -> (String, bool) {
        let mut out = String::with_capacity(pattern.len());
        let mut dependent = false;
        self.expand_into(pattern, &mut out, &mut dependent);
        (out, dependent)
    }
    fn expand_into(&self, mut s: &str, out: &mut String, dependent: &mut bool) {
        while let Some((before, rest)) = s.split_once('$') {
            out.push_str(before);
            if let Some(tail) = rest.strip_prefix(';') {
                out.push_str(r"\x1c");
                s = tail;
                continue;
            }
            let len = rest
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .count();
            if len == 0 || before.ends_with('\\') {
                out.push('$');
                s = rest;
                continue;
            }
            let name = &rest[..len];
            s = &rest[len..];
            let fragment = match name {
                "Ident" => r"[A-Za-z_][A-Za-z\d_]*(?:\s*##\s*[A-Za-z_][A-Za-z\d_]*)*",
                "Storage" => r"extern|static|asmlinkage",
                "Sparse" => {
                    r"__(?:user|kernel|force|iomem|must_check|kprobes|ref|refconst|refdata|rcu|private)"
                }
                "InitAttributePrefix" => r"__(?:mem|cpu|dev|net_|)",
                "InitAttribute" => r"$InitAttributePrefix(?:initdata|initconst|init)\b",
                "InitAttributeData" => r"$InitAttributePrefix(?:initdata\b)",
                "InitAttributeConst" => r"$InitAttributePrefix(?:initconst\b)",
                "InitAttributeInit" => r"$InitAttributePrefix(?:init\b)",
                "Attribute" => {
                    r"const|volatile|__(?:percpu|nocast|safe|bitwise|packed__|packed2__|naked|maybe_unused|always_unused|noreturn|used|cold|pure|noclone|deprecated|read_mostly|ro_after_init|kprobes|aligned\s*\(.*\)|__cacheline_(?:aligned|aligned_in_smp|internodealigned_in_smp)|weak|alloc_size\s*\(\s*\d+\s*(?:,\s*\d+\s*)?\))|$InitAttribute"
                }
                "Inline" => r"inline|__always_inline|noinline|__inline|__inline__",
                "Member" => r"->$Ident|\.$Ident|\[[^]]*\]",
                "Lval" => r"$Ident(?:$Member)*",
                "Int_type" => r"(?i)llu|ull|ll|lu|ul|l|u",
                "Binary" => r"(?i)0b[01]+$Int_type?",
                "Hex" => r"(?i)0x[0-9a-f]+$Int_type?",
                "Int" => r"[0-9]+$Int_type?",
                "Octal" => r"0[0-7]+$Int_type?",
                "String" => r#"(?:\b[Lu])?"[X\t]*""#,
                "Float" => {
                    r"(?i)(?:0x[0-9a-f]+p-?[0-9]+|(?:[0-9]+\.[0-9]*|[0-9]*\.[0-9]+)(?:e-?[0-9]+)?|[0-9]+e-?[0-9]+)[fl]?"
                }
                "Constant" => r"$Float|$Binary|$Octal|$Hex|$Int",
                "Assignment" => r"\*=|/=|%=|\+=|-=|<<=|>>=|&=|\^=|\|=|=",
                "barrier_stems" => {
                    r"mb__before_atomic|mb__after_atomic|store_release|load_acquire|store_mb|mb|rmb|wmb"
                }
                "Compare" => r"<=|>=|==|!=|<|(?<!-)>",
                "Arithmetic" => r"\+|-|\*|/|%",
                "mode_bit" => r"S_I(?:RWX(?:UGO|[UGO])|[RWX](?:USR|GRP|OTH|UGO))",
                "mode_string" => r"$mode_bit(?:\s*\|\s*$mode_bit)*",
                "Operators" => {
                    r"<=|>=|==|!=|=>|->|<<|>>|<|>|!|~|&&|\|\||,|\^|\+\+|--|&|\||$Arithmetic"
                }
                "c90_Keywords" => {
                    r"do|for|while|if|else|return|goto|continue|switch|default|case|break"
                }
                "typeC99Typedefs" => r"(?:__)?(?:[us]_?)?int_?(?:8|16|32|64)_t",
                "typeOtherOSTypedefs" => r"u_(?:char|short|int|long)|u(?:nchar|short|int|long)",
                "typeKernelTypedefs" => r"(?:__)?(?:u|s|be|le)(?:8|16|32|64)|atomic_t",
                "typeTypedefs" => {
                    r"$typeC99Typedefs\b|$typeOtherOSTypedefs\b|$typeKernelTypedefs\b|FILE\b"
                }
                "zero_initializer" => r"(?:(?:0[xX])?0+$Int_type?|NULL|false)\b",
                "logFunctions" => {
                    r"printk(?:_ratelimited|_once|_deferred_once|_deferred|)|(?:[a-z0-9]+_){1,2}(?:printk|emerg|alert|crit|err|warning|warn|notice|info|debug|dbg|vdbg|devel|cont|WARN)(?:_ratelimited|_once|)|TP_printk|WARN(?:_RATELIMIT|_ONCE|)|panic|MODULE_[A-Z_]+|seq_vprintf|seq_printf|seq_puts"
                }
                "allocFunctions" => {
                    r"(?:devm_)?(?:kv|k|v)[czm]alloc(?:_array)?(?:_node)?|kstrdup(?:_const)?|kmemdup(?:_nul)?|(?:\w+)?alloc_skb(?:_ip_align)?|dma_alloc_coherent"
                }
                "signature_tags" => {
                    r"(?i:Signed-off-by:|Co-developed-by:|Acked-by:|Tested-by:|Reviewed-by:|Reported-by:|Suggested-by:|To:|Cc:)"
                }
                "tracing_logging_tags" => {
                    r"(?i:[=-]*>|<[=-]*|\[|\]|start|called|entered|entry|enter|in|inside|here|begin|exit|end|done|leave|completed|out|return|[.!:\s]*)"
                }
                "dev_id_types" => r"\b[a-z]\w*_device_id\b",
                "obsolete_archives" => {
                    r"(?i:freedesktop\.org/archives/dri-devel|lists\.infradead\.org|lkml\.org|mail-archive\.com|mailman\.alsa-project\.org/pipermail|marc\.info|ozlabs\.org/pipermail|spinics\.net)"
                }
                "balanced_parens" => r"(\((?:[^()]++|(?-1))*\))",
                "Modifier" => r"$Attribute|$Sparse|fastcall",
                "All" => TYPE_ROOT,
                "Misordered" => MISORDERED,
                "WithAttr" => r"$All|(?:struct|union)\s+$InitAttribute\s+$Ident",
                "BasicType" => r"$typeTypedefs\b|$All\b",
                "NonptrType" => {
                    r"(?:$Modifier\s+|const\s+)*(?:(?:typeof|__typeof__)\s*\([^)]*\)|$BasicType)(?:\s+$Modifier|\s+const)*"
                }
                "NonptrTypeMisordered" => {
                    r"(?:$Modifier\s+|const\s+)*$Misordered\b(?:\s+$Modifier|\s+const)*"
                }
                "NonptrTypeWithAttr" => {
                    r"(?:$Modifier\s+|const\s+)*(?:(?:typeof|__typeof__)\s*\([^)]*\)|$typeTypedefs\b|$WithAttr\b)(?:\s+$Modifier|\s+const)*"
                }
                "TypeSuffix" => TYPE_SUFFIX,
                "Type" => r"$NonptrType$TypeSuffix",
                "TypeMisordered" => r"$NonptrTypeMisordered$TypeSuffix",
                "Declare" => r"(?:$Storage\s+(?:$Inline\s+)?)?$Type",
                "DeclareMisordered" => r"(?:$Storage\s+(?:$Inline\s+)?)?$TypeMisordered",
                "Typecast" => r"\s*(\(\s*$NonptrType\s*\)){0,1}\s*",
                "LvalOrFunc" => r"((?:[&*]\s*)?$Lval)\s*($balanced_parens{0,1})\s*",
                "FuncArg" => r"$Typecast{0,1}($LvalOrFunc|$Constant|$String)",
                "declaration_macros" => {
                    r"(?:$Storage\s+)?(?:[A-Z_][A-Z0-9]*_){0,2}(?:DEFINE|DECLARE)(?:_[A-Z0-9]+){1,6}\s*\(|(?:$Storage\s+)?[HLP]?LIST_HEAD\s*\(|(?:SKCIPHER_REQUEST|SHASH_DESC|AHASH_REQUEST)_ON_STACK\s*\(|(?:$Storage\s+)?(?:XA_STATE|XA_STATE_ORDER)\s*\(|__cacheline_group_(?:begin|end)(?:_aligned)?\s*\(|__dma_from_device_group_(?:begin|end)\s*\("
                }
                "C90_int_types" => {
                    r"long\s+long\s+int\s+(?:un)?signed|long\s+long\s+(?:un)?signed\s+int|long\s+long\s+(?:un)?signed|(?:(?:un)?signed\s+)?long\s+long(?:\s+int)?|int\s+long\s+long\s+(?:un)?signed|int\s+(?:(?:un)?signed\s+)?long\s+long|long\s+int\s+(?:un)?signed|long\s+(?:un)?signed\s+int|long\s+(?:un)?signed|(?:(?:un)?signed\s+)?long(?:\s+int)?|int\s+long\s+(?:un)?signed|int\s+(?:(?:un)?signed\s+)?long|int\s+(?:un)?signed|(?:(?:un)?signed\s+)?int"
                }
                _ => panic!("unknown checkpatch pattern fragment {name}"),
            };
            out.push_str("(?:");
            self.expand_into(fragment, out, dependent);
            let extra = match name {
                "Modifier" => Some(&self.modifiers),
                "typeTypedefs" => Some(&self.typedefs),
                "All" => Some(&self.extra),
                _ => None,
            };
            if let Some(extra) = extra {
                *dependent = true;
                for item in extra {
                    out.push_str(r"|\Q");
                    out.push_str(&item.replace(r"\E", r"\E\\E\Q"));
                    out.push_str(r"\E");
                }
            }
            out.push(')');
        }
        out.push_str(s);
    }
}

#[cfg(test)]
mod tests {
    use crate::regex::Match;
    #[test]
    fn fragments() {
        assert!("f((x), g(a))".has(r"^$Ident$balanced_parens$"));
        assert!("static const struct device *dev;".has(r"^$Declare\s*$Ident;"));
        assert!("123ULL".has(r"^$Constant$"));
        assert!("a[i]->j".has(r"^$Lval$"));
        assert!("(int)f(x)".has(r"^$FuncArg$"));
    }
}
