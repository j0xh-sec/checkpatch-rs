// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use crate::context::{Cursor, Statement, lines};

impl Checker<'_> {
    pub(super) fn kernel(&mut self, l: &Line<'_>, stmt: &Statement) {
        let line = l.code;
        if line.contains('(') && line.has(r"\b$logFunctions\s*\(") {
            self.log_usage(l, stmt);
        }

        if line.contains(">>")
            && line
                .cap(r"$LvalOrFunc\s*&\s*($LvalOrFunc)\s*>>")
                .is_some_and(|m| !m[4].starts_with('&'))
        {
            self.warn(
                "MASK_THEN_SHIFT",
                "Possible precedence defect with mask then right shift - may need parentheses",
                &l.curr(),
            );
        }
        if line.contains("NULL") {
            for m in line.caps(r"\b$LvalOrFunc\s*(==|!=)\s*NULL\b") {
                let val = m.get(1);
                let test = if &m[4] == "!=" { "" } else { "!" };
                if self.check(
                    "COMPARISON_TO_NULL",
                    format!("Comparison to NULL could be written \"{test}{val}\""),
                    &l.curr(),
                ) && let Some(re) = self.types.bind(r"\b@\s*(?:==|!=)\s*NULL\b", val)
                {
                    let edit = &mut self.edits.lines[l.i];
                    *edit = re.replace(edit, &format!("{test}{val}"), false);
                }
            }
        }
        if line.contains("init") && line.contains("__") {
            self.init_attribute(l);
        }
        if line.has(r"\b__read_mostly\b")
            && line
                .cap(r"($Type)\s*$Ident")
                .is_some_and(|m| !m[1].trim_ascii_end().ends_with('*') && m[1].has(r"\bconst\b"))
            && self.error(
                "CONST_READ_MOSTLY",
                "Invalid use of __read_mostly with const type",
                &l.curr(),
            )
        {
            self.edits.sub(l.i, r"\s+__read_mostly\b", "");
        }
        if !l.file.starts_with("include/uapi/")
            &&let Some(m)=line.cap(r"(__constant_(?:htons|ntohs|[bl]e(?:16|32|64)_to_cpu|cpu_to_[bl]e(?:16|32|64)))\s*\("){
            let old=m.get(1);
            let new=old.trim_start_matches("__constant_");
            if self.warn("CONSTANT_CONVERSION",format!("{old} should be {new}"),&l.curr())&&let Some(re)=self.types.bind(r"\b@\b",old){
                let edit=&mut self.edits.lines[l.i];
                *edit=re.replace(edit,new,true);
            }
        }
        if !self.userspace(l.file) {
            if let Some(m) = line.cap(r"\budelay\s*\(\s*(\d+)\s*\)") {
                let delay = m[1].parse::<u64>().unwrap_or(u64::MAX);
                if delay >= 10 {
                    self.check("USLEEP_RANGE","usleep_range is preferred over udelay; see function description of usleep_range() and udelay().",&l.curr());
                }
                if delay > 2000 {
                    self.warn(
                        "LONG_UDELAY",
                        "long udelay - prefer mdelay; see function description of mdelay().",
                        &l.curr(),
                    );
                }
            }
            if line
                .cap(r"\bmsleep\s*\((\d+)\);")
                .is_some_and(|m| m[1].parse::<u64>().is_ok_and(|n| n < 20))
            {
                self.warn(
                    "MSLEEP",
                    "msleep < 20ms can sleep for up to 20ms; see function description of msleep().",
                    &l.curr(),
                );
            }
        }
        if line.contains("jiffies") {
            if line.has(r"\bjiffies\s*$Compare|$Compare\s*jiffies\b") {
                self.warn("JIFFIES_COMPARISON","Comparing jiffies is almost always wrong; prefer time_after, time_before and friends",&l.curr());
            }
            if line
                .has(r"\bget_jiffies_64\s*\(\s*\)\s*$Compare|$Compare\s*get_jiffies_64\s*\(\s*\)")
            {
                self.warn("JIFFIES_COMPARISON","Comparing get_jiffies_64() is almost always wrong; prefer time_after64, time_before64 and friends",&l.curr());
            }
        }
        if let Some(m) = line.cap(r"^.\s*#\s*(ifdef|ifndef|elif)\s\s+")
            && self.error(
                "SPACING",
                format!("exactly one space required after that #{}", &m[1]),
                &l.curr(),
            )
        {
            self.edits
                .sub(l.i, r"^(.\s*#\s*(?:ifdef|ifndef|elif))\s{2,}", "$1 ");
        }
        self.concurrency(l);
        if line.has(r"^.\s*#\s*if.*\b(?:__i386__|__powerpc64__|__sun__|__s390x__)\b")
            && !l.file.contains("include/asm-")
        {
            self.check(
                "ARCH_DEFINES",
                "architecture specific defines should be avoided",
                &l.curr(),
            );
        }
    }
    fn log_usage(&mut self, l: &Line<'_>, stmt: &Statement) {
        let line = l.code;
        if l.i >= 3
            && let Some(cond) = l
                .prev
                .cap(r"^[ +]\s*if\s*\(\s*(!\s*|NULL\s*==\s*)?($Lval)(\s*==\s*NULL\s*)?\s*\)")
            && (!cond[1].is_empty() || !cond[3].is_empty())
        {
            let start = Cursor {
                index: l.i - 3,
                left: l.remaining,
                offset: 0,
            };
            let alloc = l.patch.statement(start);
            if !alloc.text.has(r"\b__GFP_NOWARN\b")
                &&self.types.bind(r"(?:^|\n)[ +]\s*(?:$Type\s*)?@\s*=\s*(?:\([^)]*\)\s*)?\s*$allocFunctions\s*\(",&cond[2]).is_some_and(|re|re.is_match(&alloc.text)){
                self.warn("OOM_MESSAGE","Possible unnecessary 'out of memory' message",&l.pair());
            }
        }
        if !line.has(r"printk(?:_ratelimited|_once)?\s*\(")
            && let Some(m) = line.cap(r"\b$logFunctions\s*\(.*\b(KERN_[A-Z]+)\b")
            && self.warn(
                "UNNECESSARY_KERN_LEVEL",
                format!("Possible unnecessary {}", &m[1]),
                &l.curr(),
            )
            && let Some(re) = self.types.bind(r"\s*@\s*", &m[1])
        {
            let edit = &mut self.edits.lines[l.i];
            *edit = re.replace(edit, "", false);
        }
        if line.has(r"\bprintk\s*\(\s*KERN_CONT\b|\bpr_cont\s*\(") {
            self.warn(
                "LOGGING_CONTINUATION",
                "Avoid logging continuation uses where feasible",
                &l.curr(),
            );
        }
        if stmt.text.contains('"') {
            if stmt.count() > l.patch.raw.len() - l.i {
                // get_stat_real requests one more raw line for a statement
                // that ends with a newline at the truncated end of a patch.
                let _ = writeln!(
                    self.run.err,
                    "Use of uninitialized value in concatenation (.) or string at {} line 2072.",
                    self.opt.program
                );
            }
            let raw = stmt.raw(l);
            for m in raw.caps(r"(%[#\d.*-]*(h+)[idux])") {
                if raw.find('"').is_none_or(|i| m.s(1) < i) {
                    continue;
                }
                let spec = m.get(1);
                let index = l.i + lines(m.before()) - 1;
                if self.warn(
                    "UNNECESSARY_MODIFIER",
                    format!(
                        "Integer promotion: Using '{}' in '{spec}' is unnecessary",
                        &m[2]
                    ),
                    &format!("{}\n{raw}\n", l.here),
                ) && self
                    .edits
                    .lines
                    .get(index)
                    .is_some_and(|s| s.starts_with('+'))
                {
                    self.edits.replace(index, spec, &spec.replace('h', ""));
                }
            }
        }
    }
    fn init_attribute(&mut self, l: &Line<'_>) {
        let line = l.code;
        if let Some(attr) = line.cap(r"\b$InitAttribute\b") {
            let name = attr.get(0);
            if let Some(re)=self.types.bind(r"^\+\s*(static\s+(?:const\s+)?)(?:@\s+)?($NonptrTypeWithAttr)\s+(?:@\s+)?($Ident(?:\[[^]]*\])?)\s*([=;])\s*",name)
                &&let Some(m)=re.find(line){
                let level=if self.types.bind(r"\b(?:union|struct)\s+@\b",name).is_some_and(|a|a.is_match(&m[2])){Error}else{Warning};
                if self.emit(level,"MISPLACED_INIT",format!("{name} should be placed after {}",&m[3]),&l.curr())
                    &&let Some(strip)=self.types.bind(r"\s*@\s*",name)
                    &&let Some(m)=re.find(&self.edits.lines[l.i]){
                    let ty=strip.replace(&m[2]," ",true);
                    let var=strip.replace(&m[3],"",true);
                    let end=if &m[4]==";"{";"}else{" = "};
                    let fixed=format!("{}{} {} {name}{end}",&m[1],ty.trim_ascii(),var.trim_ascii());
                    let range=m.s(1)..m.end();
                    self.edits.lines[l.i].replace_range(range,&fixed);
                }
            }
        }
        if line.has(r"\bconst\b") {
            if let Some(m) = line.cap(r"($InitAttributePrefix)initdata\b") {
                let attr = format!("{}initconst", &m[1]);
                if self.error(
                    "INIT_ATTRIBUTE",
                    format!("Use of const init definition must use {attr}"),
                    &l.curr(),
                ) {
                    self.edits.sub(l.i, r"$InitAttributeData", &attr);
                }
            }
        } else if let Some(m) = line.cap(r"$InitAttributeConst")
            && self.error(
                "INIT_ATTRIBUTE",
                format!("Use of {} requires a separate use of const", &m[0]),
                &l.curr(),
            )
        {
            self.edits.sub(l.i, r"^(\+\s*static)\s+", "$1 const ");
        }
    }
    fn concurrency(&mut self, l: &Line<'_>) {
        let line = l.code;
        if let Some(m) = line
            .cap(r"^.\s*(struct\s+mutex|spinlock_t)\s+\S+;")
            .or_else(|| line.cap(r"^.\s*(DEFINE_MUTEX)\s*\("))
            && self.near_comment(l).is_empty()
        {
            self.check(
                "UNCOMMENTED_DEFINITION",
                format!("{} definition without comment", &m[1]),
                &l.curr(),
            );
        }
        if line.has(r"\b(?:[rw]?mb|(?:smp|virt)_$barrier_stems)\s*\(")
            && self.near_comment(l).is_empty()
        {
            self.warn(
                "MEMORY_BARRIER",
                "memory barrier without comment",
                &l.curr(),
            );
        }
        if !l.file.starts_with("include/asm-generic/")
            && !l.file.ends_with("/barrier.h")
            && line.has(r"\b__smp_$barrier_stems\s*\(")
            && !line.has(r"^.\s*#\s*define\s+__smp_$barrier_stems\s*\(")
        {
            self.warn(
                "MEMORY_BARRIER",
                "__smp memory barriers shouldn't be used outside barrier.h and asm-generic",
                &l.curr(),
            );
        }
        for (p, kind, msg) in [
            (
                r"\bwaitqueue_active\s*\(",
                "WAITQUEUE_ACTIVE",
                "waitqueue_active without comment",
            ),
            (
                r"\bdata_race\s*\(",
                "DATA_RACE",
                "data_race without comment",
            ),
            (
                r"\bcontext_unsafe\b",
                "CONTEXT_UNSAFE",
                "context_unsafe without comment",
            ),
        ] {
            if line.has(p) && self.near_comment(l).is_empty() {
                self.warn(kind, msg, &l.curr());
            }
        }
    }
}
