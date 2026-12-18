// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use crate::context::Statement;

const SIZEOF: &str = r"^sizeof\s*\S\(?([^)]*)\)?$";

impl Checker<'_> {
    pub(super) fn allocation(&mut self, l: &Line<'_>, stmt: &Statement) {
        let (line, stat) = (l.code, &stmt.text);
        if line.has(r"\*\s*\)\s*$allocFunctions\b") {
            self.warn(
                "UNNECESSARY_CASTS",
                "unnecessary cast may hide bugs, see http://c-faq.com/malloc/mallocnocast.html",
                &l.curr(),
            );
        }
        if line.contains("alloc")&&let Some(m)=line.cap(r"\b($Lval)\s*=\s*$balanced_parens?\s*((?:kv|k|v)[mz]alloc(?:_node)?)\s*\(\s*(sizeof\s*\(\s*struct\s+$Lval\s*\))"){
            self.check("ALLOC_SIZEOF_STRUCT",format!("Prefer {0}(sizeof(*{1})...) over {0}({2}...)",&m[3],&m[1],&m[4]),&l.curr());
        }
        if stat.contains("alloc") && stat.contains("sizeof") {
            if let Some(m)=stat.cap(r"^\+\s*($Lval)\s*=\s*$balanced_parens?\s*((?:kv|k)[mz]alloc)\s*\(\s*($FuncArg)\s*,")
                &&let Some(size)=m[4].cap(SIZEOF){
                let old=m.get(3);
                let new=format!("{old}_obj");
                if self.warn("ALLOC_WITH_SIZEOF",format!("Prefer {new} over {old} with sizeof"),&l.context(stmt.count()))
                    &&stmt.count()==1{
                    self.edits.sub(l.i,r"\b($Lval)\s*=\s*$balanced_parens?\s*((?:kv|k)[mz]alloc)\s*\(\s*($FuncArg)\s*,",&format!("$1 = {new}({},",&size[1]));
                }
            }
            if let Some(m)=stat.cap(r"^\+\s*($Lval)\s*=\s*$balanced_parens?\s*((?:kv|k)[mz]alloc)\s*\(\s*($FuncArg)\s*\*\s*($FuncArg)\s*,"){
                let old=m.get(3);
                let new=format!("{old}_objs");
                let (count,size)=if m[4].has(r"^sizeof\s*\S"){(m.get(10),m.get(4))}else{(m.get(4),m.get(10))};
                if !count.has(r"^sizeof\b|^$Constant$|^[A-Z_][A-Z0-9_]*$")&&size.has(r"^sizeof\s*\S")
                    &&self.warn("ALLOC_WITH_MULTIPLY",format!("Prefer {new} over {old} with multiply"),&l.context(stmt.count()))
                    &&stmt.count()==1{
                    let size=size.trim_ascii().sub(SIZEOF,"$1");
                    self.edits.sub(l.i,r"\b($Lval)\s*=\s*$balanced_parens?\s*((?:kv|k)[mz]alloc)\s*\(\s*($FuncArg)\s*\*\s*($FuncArg)",&format!("$1 = {new}({size}, {}",count.trim_ascii()));
                }
            }
        }
        if line.contains("krealloc")
            && line
                .cap(r"\b($Lval)\s*=\s*$balanced_parens?\s*krealloc\s*\(\s*($Lval)\s*,")
                .is_some_and(|m| m[1] == m[3])
        {
            self.warn(
                "KREALLOC_ARG_REUSE",
                "Reusing the krealloc arg is almost always a bug",
                &l.curr(),
            );
        }
        if let Some(m) =
            line.cap(r"\b((?:devm_)?(?:k|kv)?(?:calloc|malloc_array)(?:_node)?)\s*\(\s*sizeof\b")
        {
            self.warn(
                "ALLOC_ARRAY_ARGS",
                format!(
                    "{} uses number as first arg, sizeof is generally wrong",
                    &m[1]
                ),
                &l.curr(),
            );
        }
    }
}
