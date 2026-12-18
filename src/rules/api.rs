// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use crate::context::Statement;

const FALLTHROUGH: &str = r"fallthrough|@fallthrough@|lint -fallthrough[ \t]*|intentional(?:ly)?[ \t]*fall(?:(?:s | |-)[Tt]|t)hr(?:ough|u|ew)|(?:else,?\s*)?FALL(?:S | |-)?THR(?:OUGH|U|EW)[ \t.!]*(?:-[^\n\r]*)?|Fall(?:(?:s | |-)[Tt]|t)hr(?:ough|u|ew)[ \t.!]*(?:-[^\n\r]*)?|fall(?:s | |-)?thr(?:ough|u|ew)[ \t.!]*(?:-[^\n\r]*)?";
impl Checker<'_> {
    pub(super) fn api(&mut self, l: &Line<'_>, stmt: &Statement) {
        let line = l.code;
        if line.has(r";\s*;\s*$")
            && self.warn(
                "ONE_SEMICOLON",
                "Statements terminations use 1 semicolon",
                &l.curr(),
            )
        {
            self.edits.sub(l.i, r"(\s*;\s*){2,}$", ";");
        }
        if line.contains("<<")
            && !l.file.starts_with("include/uapi/")
            && !self.userspace(l.file)
            && let Some(m) =
                line.cap(r"#\s*define\s+\w+\s+\(?\s*1\s*([ulUL]*)\s*<<\s*(?:\d+|$Ident)\s*\)?")
        {
            let name = if m[1].has("(?i)ll") { "BIT_ULL" } else { "BIT" };
            if self.check(
                "BIT_MACRO",
                format!("Prefer using the {name} macro"),
                &l.curr(),
            ) {
                self.edits.sub(
                    l.i,
                    r"\(?\s*1\s*[ulUL]*\s*<<\s*(\d+|$Ident)\s*\)?",
                    &format!("{name}($1)"),
                );
            }
        }
        let prefix = &self.opt.config;
        if let Some(m) = l.raw.cap(r"\bIS_ENABLED\s*\(\s*(\w+)\s*\)")
            && !m[1].starts_with(prefix)
        {
            self.warn(
                "IS_ENABLED_CONFIG",
                format!(
                    "IS_ENABLED({0}) is normally used as IS_ENABLED({prefix}{0})",
                    &m[1]
                ),
                &l.curr(),
            );
        }
        if line.contains("defined")
            &&let Some(re)=self.types.bind(r"^\+\s*#\s*if\s+defined\s*\(?\s*(@[A-Z_]+)\s*\)?\s*\|\|\s*defined\s*\(?\s*\1_MODULE\s*\)?\s*$",prefix)
            &&let Some(m)=re.find(line)
            &&self.warn("PREFER_IS_ENABLED",format!("Prefer IS_ENABLED(<FOO>) to {prefix}<FOO> || {prefix}<FOO>_MODULE"),&l.curr()){
            self.edits.lines[l.i]=format!("+#if IS_ENABLED({})",&m[1]);
        }
        if line.contains(COMMENT) && l.raw_comment().has(FALLTHROUGH) {
            self.emit(
                self.file_level(Warning),
                "PREFER_FALLTHROUGH",
                "Prefer 'fallthrough;' over fallthrough comment",
                &l.curr(),
            );
        }
        if stmt.text.contains("default")
            && stmt.text.has(
                r"^\+[$;\s]*(?:case[$;\s]+\w+[$;\s]*:[$;\s]*)*[$;\s]*\bdefault[$;\s]*:[$;\s]*;",
            )
        {
            self.warn(
                "DEFAULT_NO_BREAK",
                "switch default: should use break",
                &l.context(stmt.count()),
            );
        }
        if line.has(r"\b__FUNCTION__\b")
            && self.warn(
                "USE_FUNC",
                "__func__ should be used instead of gcc specific __FUNCTION__",
                &l.curr(),
            )
        {
            self.edits.lines[l.i] = self.edits.lines[l.i].gsub(r"\b__FUNCTION__\b", "__func__");
        }
        for m in line.caps(r"\b__(?:DATE|TIME|TIMESTAMP)__\b") {
            self.error(
                "DATE_TIME",
                format!(
                    "Use of the '{}' macro makes the build non-deterministic",
                    &m[0]
                ),
                &l.curr(),
            );
        }
        if line.has(r"\byield\s*\(\s*\)") {
            self.warn(
                "YIELD",
                "Using yield() is generally wrong. See yield() kernel-doc (sched/core.c)",
                &l.curr(),
            );
        }
        if (line.contains("==") || line.contains("!="))
            && let Some(m) =
                line.cap(r"(?i)\+\s*.*?\b(true|false|$Lval)\s*(?:==|!=)\s*(true|false|$Lval)\b.*$")
        {
            let arg = if m[1].has(r"(?i)^(?:true|false)$") {
                m.get(1)
            } else {
                m.get(2)
            };
            if arg.has(r"(?i)^(?:true|false)$") {
                self.check(
                    "BOOL_COMPARISON",
                    format!("Using comparison to {arg} is error prone"),
                    &l.curr(),
                );
            }
        }
        if line.has(r"^.\s*sema_init.+,\W?0\W?\)") {
            self.warn(
                "CONSIDER_COMPLETION",
                "consider using a completion",
                &l.curr(),
            );
        }
        if let Some(m) = line.cap(r"\b((?:simple|strict)_(strto(?:l|ll|ul|ull)))\s*\(") {
            self.warn(
                "CONSIDER_KSTRTO",
                format!("{} is obsolete, use k{} instead", &m[1], &m[2]),
                &l.curr(),
            );
        }
        if line.has(r"^.\s*__initcall\s*\(") {
            self.warn("USE_DEVICE_INITCALL","please use device_initcall() or more appropriate function instead of __initcall() (see include/linux/init.h)",&l.curr());
        }
        if line.has(r"\bspin_is_locked\(") {
            self.warn("USE_LOCKDEP","Where possible, use lockdep_assert_held instead of assertions based on spin_is_locked",&l.curr());
        }
        if let Some(m) = line.cap(
            r"\b(kmap|kunmap|kmap_atomic|kunmap_atomic|DEFINE_IDR|idr_init|idr_init_base)\b\s*\(",
        ) {
            let old = m.get(1);
            let new = match old {
                "kmap" | "kmap_atomic" => "kmap_local_page",
                "kunmap" | "kunmap_atomic" => "kunmap_local",
                "DEFINE_IDR" => "DEFINE_XARRAY",
                "idr_init" => "xa_init",
                _ => "xa_init_flags",
            };
            self.warn(
                "DEPRECATED_API",
                format!("Deprecated use of '{old}', prefer '{new}' instead"),
                &l.curr(),
            );
        }
        if line.contains("struct")
            && !line.has(r"\bconst\b")
            && let Some(m) = line
                .caps(r"\bstruct\s+(\w+)\b(?!\s*[{;])")
                .iter()
                .find(|m| self.res.const_structs.contains(&m[1]))
        {
            self.warn(
                "CONST_STRUCT",
                format!("struct {} should normally be const", &m[1]),
                &l.curr(),
            );
        }
        if line.has(r"\bNR_CPUS\b")
            &&!line.has(r"^.\s*#\s*(?:if|define)\b.*\bNR_CPUS\b|^.\s*$Declare\s.*\[[^\]]*NR_CPUS[^\]]*\]|\[[^\]]*\.\.\.[^\]]*NR_CPUS[^\]]*\]|\[[^\]]*NR_CPUS[^\]]*\.\.\.[^\]]*\]|^.\s*\.\w+\s*=\s*.*\bNR_CPUS\b"){
            self.warn("NR_CPUS","usage of NR_CPUS is often wrong - consider using cpu_possible(), num_possible_cpus(), for_each_possible_cpu(), etc",&l.curr());
        }
        if let Some(m) = line.cap(r"\+\s*#\s*define\s+((?:__)?ARCH_(?:HAS|HAVE)\w*)\b") {
            self.error(
                "DEFINE_ARCH_HAS",
                format!(
                    "#define of '{}' is wrong - use Kconfig variables or standard guards instead",
                    &m[1]
                ),
                &l.curr(),
            );
        }
        if line.contains("likely")
            && let Some(m) = line.cap(r"\b((?:un)?likely)\s*\(\s*$FuncArg\s*\)\s*$Compare")
        {
            self.warn(
                "LIKELY_MISUSE",
                format!(
                    "Using {} should generally have parentheses around the comparison",
                    &m[1]
                ),
                &l.curr(),
            );
        }
        if line.contains("sysfs_emit")
            && let Some(m) = line.cap(r"\breturn\s+sysfs_emit\s*\(\s*$FuncArg\s*,\s*($String)")
            && !l
                .raw
                .get(m.s(6)..m.e(6))
                .is_some_and(|s| s.ends_with("\\n\""))
            && self.warn(
                "SYSFS_EMIT",
                "return sysfs_emit(...) formats should include a terminating newline",
                &l.curr(),
            )
        {
            let edit = &mut self.edits.lines[l.i];
            let offset = m.e(6) - 1;
            if edit.is_char_boundary(offset) {
                edit.insert_str(offset, r"\n");
            }
        }
        if l.plain.has(r"^[+ ]\s*\}(?:\s*__packed)?\s*;\s*$")
            &&let Some(m)=l.prev.cap(r"^\+\s*(?:\}(?:\s*__packed\s*)?|$Type)\s*$Ident\s*\[\s*(0|1)\s*\]\s*;\s*$")
            &&self.error("FLEXIBLE_ARRAY","Use C99 flexible arrays - see https://docs.kernel.org/process/deprecated.html#zero-length-and-one-element-arrays",&l.pair())
            &&&m[1]=="0"&&l.i>0{
            self.edits.sub(l.i-1,r"\[\s*0\s*\]","[]");
        }
        if let Some(m) = line.cap(r"\b(?:un)?likely\s*\(\s*!?\s*(IS_ERR(?:_OR_NULL|_VALUE)?|WARN)")
        {
            self.warn(
                "LIKELY_MISUSE",
                format!(
                    "nested (un)?likely() calls, {} already uses unlikely() internally",
                    &m[1]
                ),
                &l.curr(),
            );
        }
        if line.has(r"\bin_atomic\s*\(") {
            if l.file.starts_with("drivers/") {
                self.error("IN_ATOMIC", "do not use in_atomic in drivers", &l.curr());
            } else if !l.file.starts_with("kernel/") {
                self.warn(
                    "IN_ATOMIC",
                    "use of in_atomic() is incorrect outside core kernel code",
                    &l.curr(),
                );
            }
        }
        if line.has(r"\b(?:rcu_read_lock_tasks_trace|rcu_read_lock_trace|rcu_read_lock_trace_held|rcu_read_unlock_trace|rcu_read_unlock_tasks_trace|call_rcu_tasks_trace|synchronize_rcu_tasks_trace|rcu_barrier_tasks_trace|rcu_tasks_trace_expedite_current|rcu_request_urgent_qs_task)\s*\(")
            &&!l.file.has(r"^(?:kernel/bpf/|include/linux/bpf|net/bpf/|kernel/rcu/|include/linux/rcu)"){
            self.warn("RCU_TASKS_TRACE","use of RCU tasks trace is incorrect outside BPF or core RCU code",&l.curr());
        }
        if line.has(r"^.\s*lockdep_set_novalidate_class\s*\(|__lockdep_no_validate__\s*\)")
            && !l
                .file
                .has(r"^(?:kernel/lockdep|include/linux/lockdep|drivers/base/core)")
        {
            self.error(
                "LOCKDEP",
                "lockdep_no_validate class is reserved for device->mutex.",
                &l.curr(),
            );
        }
    }
}
