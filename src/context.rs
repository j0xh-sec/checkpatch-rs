// SPDX-License-Identifier: GPL-2.0-only
//! Local statement analysis. A patch hunk may start inside a declaration,
//! function or comment, so scans are bounded by the available new-side lines.
use crate::{
    patch::{Line, Patch},
    regex::Match,
};

/// Drop outer pairs using the reference's single-line heuristic. These can
/// be incomplete fragments, so a full expression parse would be too strict.
pub fn deparenthesize(mut text: &str) -> String {
    while let Some(inner) = text
        .trim_ascii()
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
    {
        if inner.contains('\n') {
            break;
        }
        text = inner.trim_ascii();
    }
    text.gsub(r"\s+", " ")
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub index: usize,
    pub left: usize,
    pub offset: usize,
}

#[derive(Default, Debug)]
pub struct Statement {
    pub text: String,
    pub cond: String,
    pub next: Cursor,
    pub level: usize,
}
impl Statement {
    pub fn body(&self) -> &str {
        self.text.get(self.cond.len()..).unwrap_or("")
    }
    pub fn count(&self) -> usize {
        lines(&self.text)
    }
    pub fn raw(&self, l: &Line<'_>) -> String {
        l.patch.raw_range(l.i, l.i + self.count() - 1)
    }
    pub fn normalize(&mut self) {
        self.text = self.text.gsub(r"\n.", "\n ");
        self.cond = self.cond.gsub(r"\n.", "\n ");
    }
    pub fn following_line(&self, patch: &Patch) -> usize {
        self.next.index
            + usize::from(
                patch
                    .code(self.next.index)
                    .get(self.next.offset..)
                    .is_none_or(|s| s.trim_ascii().is_empty()),
            )
    }
}
pub fn lines(s: &str) -> usize {
    s.bytes().filter(|&b| b == b'\n').count() + 1
}
pub fn statement_lines(s: &str) -> usize {
    lines(s.gsub(r"(?m)^.", "").trim_ascii())
}
pub fn block_size(s: &str) -> usize {
    let content = s.gsub(r"(?m)^.", "").sub(r"^\s*\{", "").sub(r"\}\s*$", "");
    let block = content.trim_ascii();
    lines(block).max(block.matches(';').count())
}

impl Patch {
    pub fn statement(&self, start: Cursor) -> Statement {
        let mut left = start.left;
        let mut i = start.index;
        let mut block = String::new();
        let mut off = start.offset;
        let mut condition = None;
        let mut state = 0u8;
        let mut depth = 0usize;
        let mut stack = vec![(0u8, 0usize)];
        let mut base = 0;
        loop {
            if off >= block.len() {
                while i < self.code.len() && self.code[i].starts_with('-') {
                    i += 1;
                }
                if left == 0 || i >= self.code.len() {
                    break;
                }
                left -= 1;
                base = block.len();
                let line = self.code(i);
                block.push_str(line);
                block.push('\n');
                i += 1;
                if off >= block.len() {
                    break;
                }
                if depth == 0 && block.get(off..).is_some_and(|s| s.has(r"^.\s*#\s*define")) {
                    state = b'#';
                    depth = 1;
                }
            }
            let bytes = block.as_bytes();
            let ch = bytes[off];
            let prev = bytes.get(off.wrapping_sub(1)).copied().unwrap_or(b' ');
            if ch == b'#' {
                let rest = &block[off..];
                if rest.has(r"^#\s*(?:ifndef|ifdef|if)\s") {
                    stack.push((state, depth));
                } else if rest.has(r"^#\s*(?:else|elif)\b") {
                    (state, depth) = stack
                        .get(stack.len().saturating_sub(2))
                        .copied()
                        .unwrap_or_default();
                } else if rest.has(r"^#\s*endif\b") {
                    (state, depth) = stack.pop().unwrap_or_default();
                }
            }
            if depth == 0 && ch == b';' {
                off += 1;
                break;
            }
            if depth == 0
                && ch == b'e'
                && condition.is_none()
                && (prev.is_ascii_whitespace() || matches!(prev, b'}' | b'+'))
                && block[off..].has(r"^else(?:\s|\{)")
                && !block[off..].has(r"^else\s+if\b")
            {
                condition = Some(off + 4);
            }
            match (state, ch) {
                (0 | b'(', b'(') | (0 | b'{', b'{') => {
                    depth += 1;
                    state = ch;
                }
                (b'(', b')') => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        state = 0;
                        condition.get_or_insert(off + 1);
                    }
                }
                (b'{', b'}') => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        off += 1 + usize::from(bytes.get(off + 1) == Some(&b';'));
                        break;
                    }
                }
                (b'#', b'\n') if prev != b'\\' => {
                    depth = 0;
                    off += 1;
                    break;
                }
                _ => {}
            }
            off += 1;
        }
        let next = if off >= block.len() {
            Cursor {
                index: i,
                left,
                offset: 0,
            }
        } else {
            Cursor {
                index: i.saturating_sub(1),
                left: left.saturating_add(1),
                offset: off.saturating_sub(base),
            }
        };
        let text = block.get(start.offset..off).unwrap_or("").to_owned();
        let cond = condition
            .and_then(|n| block.get(start.offset..n))
            .unwrap_or("")
            .to_owned();
        Statement {
            text,
            cond,
            next,
            level: depth,
        }
    }
}

pub struct Block<'a> {
    pub level: usize,
    pub raw: Vec<&'a str>,
    pub after: usize,
}
impl<'p> Line<'p> {
    pub fn statement(&self, offset: usize) -> Statement {
        self.patch.statement(Cursor {
            index: self.i,
            left: self.remaining,
            offset,
        })
    }
    pub fn full_statement(&self, offset: usize) -> (usize, Vec<Statement>) {
        let first = self.statement(offset);
        let mut cursor = first.next;
        let mut level = first.level;
        let extend = cursor.left > 0 && first.cond.has(r"^\s*(?:\n[+-])?\s*(?:if|else|do)\b");
        let mut chunks = vec![first];
        if extend {
            loop {
                let next = self.patch.statement(cursor);
                level = next.level;
                if next.next.left == 0
                    || next.next == cursor
                    || !next.cond.has(r"^(?:\s*\n[+-])*\s*(?:else|do)\b")
                {
                    break;
                }
                cursor = next.next;
                chunks.push(next);
            }
        }
        (level, chunks)
    }
    pub fn block(&self, open: u8, outer: bool, mut skip: usize) -> Block<'p> {
        let close = if open == b'{' { b'}' } else { b')' };
        let mut raw = Vec::new();
        let mut level = 0usize;
        let mut stack = vec![0];
        let mut after = self.i;
        for i in (self.i..self.patch.code.len())
            .filter(|&n| !self.patch.raw(n).starts_with('-'))
            .take(self.remaining)
        {
            let line = self.patch.code(i);
            after = i + 1;
            if line.contains('#') {
                if line.has(r"^.\s*#\s*(?:ifndef|ifdef|if)\s") {
                    stack.push(level);
                } else if line.has(r"^.\s*#\s*(?:else|elif)\b") {
                    level = stack
                        .get(stack.len().saturating_sub(2))
                        .copied()
                        .unwrap_or(0);
                } else if line.has(r"^.\s*#\s*endif\b") {
                    level = stack.pop().unwrap_or(0);
                }
            }
            for b in line.bytes() {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                if b == close && level != 0 {
                    level -= 1;
                    if level == 0 {
                        break;
                    }
                } else if b == open {
                    level += 1;
                }
            }
            if !outer || level <= 1 {
                raw.push(self.patch.raw(i));
            }
            if level == 0 {
                break;
            }
        }
        while self.patch.code(after).starts_with('-') {
            after += 1;
        }
        Block { level, raw, after }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn balanced_statements_skip_deleted_lines() {
        let patch = Patch::parse(
            b"@@ -1,1 +1,4 @@\n+if (a(b)) {\n- x\n+  call(\"}\");\n+} else\n+  x++;",
            true,
        );
        let a = patch.statement(Cursor {
            index: 1,
            left: 4,
            offset: 1,
        });
        assert_eq!(a.cond, "if (a(b))");
        assert_eq!(a.body(), " {\n+  call(\"X\");\n+}");
        let b = patch.statement(a.next);
        assert_eq!(b.cond, " else");
        assert_eq!(b.body(), "\n+  x++;");
    }
    #[test]
    fn escaped_directive() {
        let patch = Patch::parse(b"@@ -0,0 +1,3 @@\n+#define X \\\n+  f()\n+g();", true);
        let stmt = patch.statement(Cursor {
            index: 1,
            left: 3,
            offset: 0,
        });
        assert_eq!(stmt.text, "+#define X \\\n+  f()\n");
        assert_eq!(stmt.next.index, 3);
    }
}
