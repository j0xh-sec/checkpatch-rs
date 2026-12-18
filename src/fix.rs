// SPDX-License-Identifier: GPL-2.0-only
//! Collect edits against original patch indices. A replacement made by one
//! rule is visible to later fixes but never changes the text being checked.
use crate::{
    cli::Options,
    regex::Match,
    text::{encode, os},
};
use std::{fmt::Write, fs};

#[derive(Default)]
pub struct Edits {
    pub lines: Vec<String>,
    inserted: Vec<(usize, String)>,
    deleted: Vec<usize>,
}
impl Edits {
    pub fn new(raw: &[String], enabled: bool) -> Self {
        Self {
            lines: if enabled { raw.to_vec() } else { vec![] },
            ..Default::default()
        }
    }
    pub fn insert(&mut self, at: usize, text: impl Into<String>) {
        self.inserted.push((at, text.into()));
    }
    pub fn delete(&mut self, at: usize) {
        self.deleted.push(at);
    }
    pub fn sub(&mut self, at: usize, pattern: &'static str, replacement: &str) {
        if let Some(line) = self.lines.get_mut(at) {
            *line = line.sub(pattern, replacement);
        }
    }
    pub fn replace(&mut self, at: usize, old: &str, new: &str) {
        if let Some(line) = self.lines.get_mut(at) {
            *line = line.replacen(old, new, 1);
        }
    }
    fn reconstruct(&self, file: bool) -> String {
        let mut lines: Vec<String> = Vec::new();
        let mut header = 0;
        let mut delta = 0;
        let mut inserts = self.inserted.iter().peekable();
        let mut deletes = self.deleted.iter().peekable();
        for (i, orig) in self.lines.iter().enumerate() {
            let mut line = orig.clone();
            if line.has(r"^(?:\+\+\+|---)\s+\S+") {
                delta = 0;
            } else if line.has(r"^@@ -\d+,\d+ \+\d+,\d+ @@") {
                header = lines.len();
                adjust(&mut line, delta, 0);
            }
            let mut keep = true;
            // Upstream adjusts the current start by the *previous* running
            // delta at each operation, even for a delete/insert pair.
            while deletes.next_if(|&&idx| idx == i).is_some() {
                keep = false;
                if let Some(h) = lines.get_mut(header) {
                    adjust(h, delta, -1);
                }
                delta -= 1;
            }
            while let Some((_, value)) = inserts.next_if(|(idx, _)| *idx == i) {
                lines.push(value.clone());
                if let Some(h) = lines.get_mut(header) {
                    adjust(h, delta, 1);
                }
                delta += 1;
            }
            if keep {
                lines.push(line);
            }
        }
        let mut result = String::new();
        for line in lines.iter().skip(if file { 3 } else { 0 }) {
            let text = if file {
                line.strip_prefix('+').unwrap_or(line)
            } else {
                line
            };
            result.push_str(text);
            result.push('\n');
        }
        result
    }
    pub fn save(
        &self,
        raw: &[String],
        opt: &Options,
        name: &str,
        file: bool,
        out: &mut String,
        err: &mut String,
    ) -> Result<(), u8> {
        if !opt.fix || (self.lines == raw && self.inserted.is_empty() && self.deleted.is_empty()) {
            return Ok(());
        }
        let path = if opt.inplace {
            name.into()
        } else {
            format!("{name}.EXPERIMENTAL-checkpatch-fixes")
        };
        let bytes = encode(&self.reconstruct(file));
        if let Err(e) = fs::write(os(&path), bytes) {
            let _ = writeln!(err, "{}: Can't open {path} for write", opt.program);
            return Err(e.raw_os_error().unwrap_or(2) as u8);
        }
        if opt.quiet == 0 {
            let _ = writeln!(
                out,
                "\nWrote EXPERIMENTAL --fix correction(s) to '{path}'\n\nDo _NOT_ trust the results written to this file.\nDo _NOT_ submit these changes without inspecting them for correctness.\n\nThis EXPERIMENTAL file is simply a convenience to help rewrite patches.\nNo warranties, expressed or implied..."
            );
        }
        Ok(())
    }
}
fn adjust(line: &mut String, offset: i64, length: i64) {
    if let Some(m) = line.cap(r"^@@ -\d+,\d+ \+(\d+),(\d+) @@")
        && let (Ok(start), Ok(len)) = (m[1].parse::<i64>(), m[2].parse::<i64>())
    {
        line.replace_range(
            m.s(1)..m.e(2),
            &format!(
                "{},{}",
                start.saturating_add(offset),
                len.saturating_add(length)
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reconstruction() {
        let input = "@@ -1,1 +2,2 @@\n+x\n+y\n@@ -4,1 +5,1 @@\n z\n+++ b/new\n@@ -1,1 +1,1 @@\n b";
        let mut edits = Edits::new(&input.lines().map(String::from).collect::<Vec<_>>(), true);
        edits.delete(1);
        assert_eq!(
            edits.reconstruct(false),
            "@@ -1,1 +2,1 @@\n+y\n@@ -4,1 +4,1 @@\n z\n+++ b/new\n@@ -1,1 +1,1 @@\n b\n"
        );
    }
}
