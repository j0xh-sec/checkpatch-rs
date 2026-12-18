// SPDX-License-Identifier: GPL-2.0-only
//! Small, byte-oriented PCRE2 interface. Match state belongs to a single
//! thread and only copied offsets escape a call into the native library.
use crate::patterns::Types;
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    ops::Index,
    ptr::{self, NonNull},
    rc::Rc,
};

type Handle = *mut c_void;
const PCRE2_ERROR_JIT_STACKLIMIT: i32 = -46;
const PCRE2_ERROR_MATCHLIMIT: i32 = -47;
const PCRE2_ERROR_DEPTHLIMIT: i32 = -53;
const PCRE2_ERROR_HEAPLIMIT: i32 = -63;
const PCRE2_NO_JIT: u32 = 0x00002000;
/// Backtracking budget for a retry after PCRE2's default limit (10 million).
/// Perl has no such limit, so a limit error must not silently mean no match.
const RETRY_LIMIT: u32 = 1_000_000_000;
#[link(name = "pcre2-8")]
unsafe extern "C" {
    fn pcre2_compile_8(
        pattern: *const u8,
        length: usize,
        options: u32,
        error: *mut i32,
        offset: *mut usize,
        ctx: Handle,
    ) -> Handle;
    fn pcre2_code_free_8(code: Handle);
    fn pcre2_match_data_create_from_pattern_8(code: Handle, ctx: Handle) -> Handle;
    fn pcre2_match_data_free_8(data: Handle);
    fn pcre2_match_8(
        code: Handle,
        s: *const u8,
        n: usize,
        start: usize,
        flags: u32,
        data: Handle,
        ctx: Handle,
    ) -> i32;
    fn pcre2_get_ovector_pointer_8(data: Handle) -> *const usize;
    fn pcre2_match_context_create_8(general: Handle) -> Handle;
    fn pcre2_match_context_free_8(context: Handle);
    fn pcre2_set_match_limit_8(context: Handle, limit: u32) -> i32;
    fn pcre2_set_depth_limit_8(context: Handle, limit: u32) -> i32;
    fn pcre2_get_error_message_8(error: i32, buffer: *mut u8, n: usize) -> i32;
    fn pcre2_jit_compile_8(code: Handle, options: u32) -> i32;
}

/// A match context with raised backtracking limits, created on first use.
struct RetryContext(Handle);

impl RetryContext {
    fn new() -> Self {
        // SAFETY: A null general context selects PCRE2's default allocator.
        let context = unsafe { pcre2_match_context_create_8(ptr::null_mut()) };
        if !context.is_null() {
            // SAFETY: context is a live match context owned by this value.
            unsafe {
                pcre2_set_match_limit_8(context, RETRY_LIMIT);
                pcre2_set_depth_limit_8(context, RETRY_LIMIT);
            }
        }
        Self(context)
    }
}

impl Drop for RetryContext {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: The context is exclusively owned and freed only here.
            unsafe { pcre2_match_context_free_8(self.0) };
        }
    }
}

thread_local! {static RETRY: RetryContext = RetryContext::new();}

pub struct Regex {
    code: NonNull<c_void>,
    data: NonNull<c_void>,
    calls: std::cell::Cell<u16>,
}

impl Drop for Regex {
    fn drop(&mut self) {
        // SAFETY: These allocations are exclusively owned by this instance.
        unsafe {
            pcre2_match_data_free_8(self.data.as_ptr());
            pcre2_code_free_8(self.code.as_ptr());
        }
    }
}

impl Regex {
    pub fn new(pattern: &str) -> Result<Self, String> {
        let (mut err, mut offset) = (0, 0);
        // SAFETY: The input slice has the supplied length. PCRE2 copies
        // its compiled representation. The two out parameters are live.
        let code = unsafe {
            pcre2_compile_8(
                pattern.as_ptr(),
                pattern.len(),
                0,
                &mut err,
                &mut offset,
                ptr::null_mut(),
            )
        };
        let Some(code) = NonNull::new(code) else {
            let mut buf = [0u8; 256];
            // SAFETY: Writable buffer of exactly the stated capacity.
            let n = unsafe { pcre2_get_error_message_8(err, buf.as_mut_ptr(), buf.len()) };
            return Err(format!(
                "{} at {offset}",
                String::from_utf8_lossy(&buf[..n.max(0) as usize])
            ));
        };
        // SAFETY: code is a live compiled pattern, using the default allocator.
        let data =
            unsafe { pcre2_match_data_create_from_pattern_8(code.as_ptr(), ptr::null_mut()) };
        let Some(data) = NonNull::new(data) else {
            // SAFETY: Ownership of code has not yet been transferred.
            unsafe { pcre2_code_free_8(code.as_ptr()) };
            return Err("could not allocate match data".into());
        };
        Ok(Self {
            code,
            data,
            calls: Default::default(),
        })
    }
    fn execute(&self, text: &str, start: usize) -> i32 {
        if start > text.len() {
            return -1;
        }
        // Avoid JIT startup costs for cold rules and short patches.
        let calls = self.calls.get();
        if calls <= 64 {
            self.calls.set(calls + 1);
            if calls == 64 {
                // SAFETY: code is live and confined to this thread. A JIT
                // failure simply leaves the interpreter in use.
                unsafe { pcre2_jit_compile_8(self.code.as_ptr(), 1) };
            }
        }
        // SAFETY: PCRE2 receives a valid byte slice, its matching allocation
        // and either no match context or the live thread-local one. No
        // callback or concurrent access to data is possible.
        let run = |options, context: Handle| unsafe {
            pcre2_match_8(
                self.code.as_ptr(),
                text.as_ptr(),
                text.len(),
                start,
                options,
                self.data.as_ptr(),
                context,
            )
        };
        let attempt = |context| match run(0, context) {
            PCRE2_ERROR_JIT_STACKLIMIT => run(PCRE2_NO_JIT, context),
            result => result,
        };
        match attempt(ptr::null_mut()) {
            PCRE2_ERROR_MATCHLIMIT | PCRE2_ERROR_DEPTHLIMIT | PCRE2_ERROR_HEAPLIMIT => {
                RETRY.with(|retry| attempt(retry.0))
            }
            result => result,
        }
    }
    pub fn is_match(&self, text: &str) -> bool {
        self.execute(text, 0) >= 0
    }
    pub fn find_at<'s>(&self, text: &'s str, start: usize) -> Option<Captures<'s>> {
        let count = self.execute(text, start);
        if count <= 0 {
            return None;
        }
        // SAFETY: PCRE2 reports the number of populated pairs. Match data
        // was allocated for this pattern. Copy before another execution.
        let ranges = unsafe {
            std::slice::from_raw_parts(
                pcre2_get_ovector_pointer_8(self.data.as_ptr()),
                2 * count as usize,
            )
            .to_vec()
        };
        Some(Captures { text, ranges })
    }
    pub fn find<'s>(&self, text: &'s str) -> Option<Captures<'s>> {
        self.find_at(text, 0)
    }
    pub fn all<'s>(&self, text: &'s str) -> impl Iterator<Item = Captures<'s>> {
        let mut at = 0;
        std::iter::from_fn(move || {
            let m = self.find_at(text, at)?;
            at = m.end().saturating_add(usize::from(m.start() == m.end()));
            Some(m)
        })
    }
    pub fn replace(&self, text: &str, replacement: &str, global: bool) -> String {
        let mut output = String::with_capacity(text.len());
        let mut at = 0;
        for cap in self.all(text) {
            if !text.is_char_boundary(cap.start()) || !text.is_char_boundary(cap.end()) {
                continue;
            }
            output.push_str(&text[at..cap.start()]);
            let mut rest = replacement;
            while let Some((before, after)) = rest.split_once('$') {
                output.push_str(before);
                if let Some(b @ b'0'..=b'9') = after.as_bytes().first() {
                    output.push_str(cap.get((b - b'0') as usize));
                    rest = &after[1..];
                } else {
                    output.push('$');
                    rest = after;
                }
            }
            output.push_str(rest);
            at = cap.end();
            if !global {
                break;
            }
        }
        output.push_str(&text[at..]);
        output
    }
}

#[derive(Debug)]
pub struct Captures<'s> {
    text: &'s str,
    ranges: Vec<usize>,
}
impl<'s> Captures<'s> {
    pub fn s(&self, n: usize) -> usize {
        self.ranges
            .get(n * 2)
            .copied()
            .filter(|&i| i != usize::MAX)
            .unwrap_or(0)
    }
    pub fn e(&self, n: usize) -> usize {
        self.ranges
            .get(n * 2 + 1)
            .copied()
            .filter(|&i| i != usize::MAX)
            .unwrap_or(0)
    }
    pub fn start(&self) -> usize {
        self.s(0)
    }
    pub fn end(&self) -> usize {
        self.e(0)
    }
    pub fn get(&self, n: usize) -> &'s str {
        self.text.get(self.s(n)..self.e(n)).unwrap_or("")
    }
    pub fn before(&self) -> &'s str {
        self.text.get(..self.start()).unwrap_or("")
    }
    pub fn after(&self) -> &'s str {
        self.text.get(self.end()..).unwrap_or("")
    }
}
impl Index<usize> for Captures<'_> {
    type Output = str;
    fn index(&self, n: usize) -> &str {
        self.get(n)
    }
}

#[derive(Default)]
struct Cache {
    fixed: HashMap<&'static str, Rc<Regex>>,
    context: HashMap<&'static str, Rc<Regex>>,
    scoped: HashMap<&'static str, (Types, Rc<Regex>)>,
    types: Types,
}
thread_local! {static CACHE: RefCell<Cache>=RefCell::new(Cache::default());}

pub fn set_types(types: Types) {
    CACHE.with_borrow_mut(|cache| {
        if cache.types != types {
            cache.types = types;
            cache.context.clear();
            cache.scoped.clear();
        }
    });
}

fn compiled(pattern: &'static str, text: &str) -> Rc<Regex> {
    CACHE.with_borrow_mut(|cache| {
        if let Some(re) = cache
            .fixed
            .get(pattern)
            .or_else(|| cache.context.get(pattern))
        {
            return Rc::clone(re);
        }
        if !cache.scoped.contains_key(pattern) {
            let (expanded, dependent) = cache.types.expand(pattern);
            match Regex::new(&expanded) {
                Ok(re) => {
                    let re = Rc::new(re);
                    let map = if dependent {
                        &mut cache.context
                    } else {
                        &mut cache.fixed
                    };
                    map.insert(pattern, Rc::clone(&re));
                    return re;
                }
                Err(err) if !dependent => panic!("invalid built-in pattern {pattern:?}: {err}"),
                Err(_) => {}
            }
        }
        // Type names are literal data. Limit an oversized alternation to
        // the current subject and remember one specialization per rule.
        let types = cache.types.relevant(text);
        if let Some((prev, re)) = cache.scoped.get(pattern)
            && *prev == types
        {
            return Rc::clone(re);
        }
        let re = Rc::new(
            Regex::new(&types.expand(pattern).0)
                .or_else(|_| Regex::new(&Types::default().expand(pattern).0))
                .unwrap_or_else(|err| panic!("invalid built-in pattern {pattern:?}: {err}")),
        );
        cache.scoped.insert(pattern, (types, Rc::clone(&re)));
        re
    })
}
pub trait Match {
    fn has(&self, p: &'static str) -> bool;
    fn cap(&self, p: &'static str) -> Option<Captures<'_>>;
    fn caps(&self, p: &'static str) -> Vec<Captures<'_>>;
    fn sub(&self, p: &'static str, r: &str) -> String;
    fn gsub(&self, p: &'static str, r: &str) -> String;
}
impl Match for str {
    fn has(&self, p: &'static str) -> bool {
        compiled(p, self).is_match(self)
    }
    fn cap(&self, p: &'static str) -> Option<Captures<'_>> {
        compiled(p, self).find(self)
    }
    fn caps(&self, p: &'static str) -> Vec<Captures<'_>> {
        compiled(p, self).all(self).collect()
    }
    fn sub(&self, p: &'static str, r: &str) -> String {
        compiled(p, self).replace(self, r, false)
    }
    fn gsub(&self, p: &'static str, r: &str) -> String {
        compiled(p, self).replace(self, r, true)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rule_patterns_compile_even_on_rare_branches() {
        // Rules use raw strings for patterns, including constants and tables.
        // Check them without relying on a crafted input reaching every use.
        let literal = Regex::new(r##"(?s)\br(#{0,4})"(.*?)"\1"##).unwrap();
        let mut checked = 0;
        for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src/rules")).unwrap() {
            let file = entry.unwrap().path();
            if file.extension().is_none_or(|ext| ext != "rs") {
                continue;
            }
            let source = std::fs::read_to_string(&file).unwrap();
            for item in literal.all(source.split("#[cfg(test)]").next().unwrap()) {
                let pattern = item.get(2);
                if pattern.starts_with("$1") {
                    continue; // replacement text
                }
                let expanded = Types::default().expand(pattern).0;
                Regex::new(&expanded)
                    .unwrap_or_else(|err| panic!("{}: {pattern:?}: {err}", file.display()));
                checked += 1;
            }
        }
        assert!(checked > 500, "unexpectedly few rule patterns: {checked}");
    }

    #[test]
    fn large_typedef_lists_still_recognize_late_entries() {
        let mut types = Types::default();
        types
            .typedefs
            .extend((0..10_000).map(|i| format!("my_typename_{i:04}")));
        set_types(types);
        let rule = r"^$Declare\s+$Ident;$";
        assert!("my_typename_9999 var;".has(rule));
        assert!("my_typename_1733 var;".has(rule));
        assert!(!"my_typename_10000 var;".has(rule));
        assert!("int var;".has(rule));
        set_types(Types::default());
        assert!(!"my_typename_1733 var;".has(rule));
    }
    #[test]
    fn captures_and_replacement() {
        let text = "X 00 ab";
        let m = text.cap(r"(\d)(\1)(foo)?").unwrap();
        assert_eq!(
            (m.before(), m.get(1), m.get(3), m.after()),
            ("X ", "0", "", " ab")
        );
        assert_eq!(text.gsub(r"(\w+)", "[$1]"), "[X] [00] [ab]");
        assert!(Regex::new("[").is_err());
        assert_eq!("ab".caps(r"(?=.)").len(), 2);
    }

    #[test]
    fn limit_errors_retry_instead_of_failing() {
        // The first alternative backtracks Fibonacci-many times, beyond
        // PCRE2's default limit of 10 million, before the second matches.
        let re = Regex::new(r"^(?:(?:a|aa)*c|(a+)b)").unwrap();
        let text = format!("{}b", "a".repeat(38));
        let m = re.find(&text).expect("a match beyond the default limit");
        assert_eq!(m.get(1).len(), 38);
    }
}
