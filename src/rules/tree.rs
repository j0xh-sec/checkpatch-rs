// SPDX-License-Identifier: GPL-2.0-only
//! Integrations with a trusted Linux checkout. Keep paths, license strings
//! and other patch contents out of the shell.
use super::*;
use crate::text::{decode, which};
use std::{
    io::Write as _,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::PathBuf,
    process::{Command, Stdio},
};

impl Checker<'_> {
    pub(super) fn obsolete(&mut self, file: &str) -> bool {
        if !self.opt.tree {
            return false;
        }
        let Some(root) = &self.opt.root else {
            return false;
        };
        let program = PathBuf::from(os(root)).join("scripts/get_maintainer.pl");
        if !program.is_file() {
            return false;
        }
        *self.run.obsolete.entry(file.into()).or_insert_with(|| {
            Command::new("perl")
                .arg(program)
                .args([
                    "--status",
                    "--nom",
                    "--nol",
                    "--nogit",
                    "--nogit-fallback",
                    "-f",
                ])
                .arg(os(file))
                .output()
                .is_ok_and(|p| {
                    decode(&p.stdout).has("(?i)obsolete") || decode(&p.stderr).has("(?i)obsolete")
                })
        })
    }
    pub(super) fn valid_license(&mut self, license: &str) -> bool {
        // Same short-circuit order as upstream, since which() can warn.
        if !self.opt.tree || !which("python3", &self.opt.program, &mut self.run.err) {
            return true;
        }
        let Some(root) = &self.opt.root else {
            return true;
        };
        let dir = PathBuf::from(os(root));
        let script = dir.join("scripts/spdxcheck.py");
        if !script
            .metadata()
            .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
            || !self.opt.gitroot.exists()
        {
            return true;
        }
        let Ok(mut proc) = Command::new("scripts/spdxcheck.py")
            .arg("-")
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        else {
            return true;
        };
        if let Some(mut stdin) = proc.stdin.take() {
            let _ = writeln!(stdin, "{license}");
        }
        let Ok(result) = proc.wait_with_output() else {
            return true;
        };
        self.run.err.push_str(&decode(&result.stderr));
        result.stdout.is_empty()
    }
    pub(super) fn bindings(&mut self, l: &Line<'_>) {
        let Some(root) = self.opt.root.as_deref() else {
            return;
        };
        let path = format!("{root}/Documentation/devicetree/bindings/");
        let vendor_file = format!("{path}vendor-prefixes.yaml");
        for m in l.raw.caps(r#""([a-zA-Z0-9\-,.+_]+)""#) {
            let name = m.get(1);
            if name.has(r"^(?:pciclass|pci[a-f0-9]{2,4}|usb(if)?[a-f0-9]{1,4}),") {
                continue;
            }
            let alt = name.sub(r",[a-zA-Z0-9]*-", ",<.*>-");
            let alt2 = name.sub(r",([a-z]*)[0-9]*-", ",$1<.*>-");
            if !self.grep("-Erq", &format!("{name}|{alt}|{alt2}"), &path) {
                self.warn(
                    "UNDOCUMENTED_DT_STRING",
                    format!(
                        "DT compatible string \"{name}\" appears un-documented -- check {path}"
                    ),
                    &l.curr(),
                );
            }
            if let Some(v) = name.cap(r"^([a-zA-Z0-9\-]+),") {
                let vendor = v.get(1);
                if !self.grep("-Eq", &format!("\"\\^{vendor},\\.\\*\":"), &vendor_file) {
                    self.warn("UNDOCUMENTED_DT_STRING",format!("DT compatible string vendor \"{vendor}\" appears un-documented -- check {vendor_file}"),&l.curr());
                }
            }
        }
    }
    fn grep(&mut self, flags: &str, pattern: &str, path: &str) -> bool {
        if let Ok(result) = Command::new("grep")
            .args([flags, "--", pattern])
            .arg(os(path))
            .output()
        {
            self.run.err.push_str(&decode(&result.stderr));
            result.status.success()
        } else {
            false
        }
    }
}
use std::{
    fs,
    path::{Component, Path},
};
/// Write a file in the working directory through a fresh temporary name
/// outside upstream's cache glob, then rename it into place. Concurrent runs
/// in one tree and a planted symlink can neither fail nor redirect the write.
/// Rename onto a directory or into a read-only folder reports the same error
/// as upstream's open. Like upstream, a failed write leaves what was written.
fn replace_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut attempt = 0u32;
    let (temp, mut file) = loop {
        let temp = PathBuf::from(format!(
            ".checkpatch-camelcase-{}-{attempt}.tmp",
            std::process::id()
        ));
        match fs::File::create_new(&temp) {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempt < 64 => {
                attempt += 1;
            }
            Err(e) => return Err(e),
        }
    };
    let _ = file.write_all(data);
    drop(file);
    fs::rename(&temp, path).inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}

fn safe_relative(path: &Path) -> bool {
    path.components()
        .all(|p| matches!(p, Component::Normal(_) | Component::CurDir))
}

fn headers(dir: &Path, paths: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for item in entries.flatten() {
        if let Ok(ty) = item.file_type() {
            if ty.is_dir() {
                headers(&item.path(), paths);
            } else if ty.is_file() && item.path().extension().is_some_and(|e| e == "h") {
                paths.push(item.path());
            }
        }
    }
}

impl Checker<'_> {
    pub(super) fn camelcase(&mut self, l: &Line<'_>) {
        if !l.code.has("[A-Z][a-z]|[a-z][A-Z]") {
            return;
        }
        // The preceding global case-label check consumes the label on
        // success. The variable scan resumes after it, including on returns.
        let rest = l
            .code
            .cap(r"^.\s*(?:case\s*.*|default\s*):")
            .and_then(|m| {
                m.after()
                    .cap(r"^(?:(?:\s*$;*)(?:\s*\{)?(?:\s*$;*)(?:\s*\\)?\s*$|\s*return\s+)")
            })
            .map_or(l.code, |m| m.after());
        for m in rest.caps(r"($Constant|$Lval)") {
            let var = m.get(1);
            if !var.has("[A-Z][a-z]|[a-z][A-Z]")||var.has(r"^$Constant$|^_Generic$|^(?:[A-Z]+_){1,5}[A-Z]{1,3}[a-z]|^(?:Clear|Set|TestClear|TestSet|)Page[A-Z]|^ETHTOOL_LINK_MODE_")
               ||var.has(r"^(?:[a-z0-9_]*|[A-Z0-9_]*)?_?[a-z][A-Z](?:_[a-z0-9_]+|_[A-Z0-9_]+)?$|^(?:[a-z_]*?)_?(?:[KMGT]iB|[KMGT]?Hz)(?:_[a-z_]+)?$")
               ||self.userspace(l.file)&&var.has(r"^(?:PRI|SCN)[dioux][A-Z0-9]+$"){continue;}
            for part in var.caps(r"\b($Ident)") {
                let word = part.get(1);
                if !word.has("[A-Z][a-z]|[a-z][A-Z]") {
                    continue;
                }
                if self.reports.strict {
                    if !self.run.seeded {
                        self.seed_includes();
                    }
                    if !self.input.file && !self.file_seeded {
                        let path = PathBuf::from(os(l.file));
                        if safe_relative(&path) {
                            self.seed_file(&path);
                        }
                        self.file_seeded = true;
                    }
                }
                if self.run.camel.insert(word.into()) {
                    self.check("CAMELCASE", format!("Avoid CamelCase: <{word}>"), &l.curr());
                }
            }
        }
    }
    fn seed_file(&mut self, path: &Path) {
        if !path.is_file() {
            return;
        }
        let Ok(bytes) = fs::read(path) else {
            return;
        };
        for line in decode(&bytes).split('\n') {
            if !line.has("[A-Z][a-z]|[a-z][A-Z]") {
                continue;
            }
            if let Some(m) = line
                .cap(
                    r"^[ \t]*(?:#[ \t]*define|typedef\s+$Type)\s+(\w*(?:[A-Z][a-z]|[a-z][A-Z])\w*)",
                )
                .or_else(|| line.cap(r"^\s*$Declare\s+(\w*(?:[A-Z][a-z]|[a-z][A-Z])\w*)\s*[(\[,;]"))
                .or_else(|| {
                    line.cap(
                        r"^\s*(?:union|struct|enum)\s+(\w*(?:[A-Z][a-z]|[a-z][A-Z])\w*)\s*[;{]",
                    )
                })
            {
                self.run.camel.insert(m[1].into());
            }
        }
    }
    fn seed_includes(&mut self) {
        self.run.seeded = true;
        let mut files = vec![];
        let git = self.opt.gitroot.exists();
        let cache = if git {
            let Ok(result) = Command::new("git")
                .env("LANGUAGE", "en_US.UTF-8")
                .args([
                    "log",
                    "--no-merges",
                    "--pretty=format:%h%n",
                    "-1",
                    "--",
                    "include",
                ])
                .output()
            else {
                return;
            };
            self.run.err.push_str(&decode(&result.stderr));
            let id = decode(&result.stdout);
            let id = id.trim_end_matches('\n');
            if !id.bytes().all(|c| c.is_ascii_hexdigit()) {
                return;
            }
            format!(".checkpatch-camelcase.git.{id}")
        } else if let Some(root) = &self.opt.root {
            headers(&Path::new(&os(root)).join("include"), &mut files);
            let modified = files
                .iter()
                .filter_map(|p| p.metadata().ok()?.modified().ok())
                .max()
                .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok());
            let stamp = modified
                .and_then(|time| {
                    let p = Command::new("date")
                        .args(["-d", &format!("@{}", time.as_secs()), "+%Y%m%d%H%M"])
                        .output()
                        .ok()?;
                    let stamp = decode(&p.stdout).trim_ascii().to_owned();
                    (p.status.success() && stamp.has(r"^\d+$")).then_some(stamp)
                })
                .unwrap_or_else(|| "0".into());
            format!(".checkpatch-camelcase.date.{stamp}")
        } else {
            return;
        };
        // Upstream: if (-f $cache) { open '<' or warn; read lines; return; }
        // An existing but unreadable cache is reported and left untouched.
        if Path::new(&cache).is_file() {
            match fs::read(&cache) {
                Ok(data) => self
                    .run
                    .camel
                    .extend(decode(&data).split_terminator('\n').map(String::from)),
                Err(e) => {
                    let program = &self.opt.program;
                    let _ = writeln!(
                        self.run.err,
                        "{program}: Can't read '{cache}' {}",
                        crate::text::error_message(&e)
                    );
                    let _ = writeln!(
                        self.run.err,
                        "readline() on closed filehandle $camelcase_file at {program} line 1228."
                    );
                }
            }
            return;
        }
        if git
            && let Ok(result) = Command::new("git")
                .args(["ls-files", "include/*.h"])
                .output()
        {
            self.run.err.push_str(&decode(&result.stderr));
            files.extend(
                decode(&result.stdout)
                    .lines()
                    .map(|s| PathBuf::from(os(s)))
                    .filter(|p| safe_relative(p)),
            );
        }
        for path in files {
            self.seed_file(&path);
        }
        let mut words: Vec<_> = self.run.camel.iter().collect();
        words.sort_by_cached_key(|s| (s.to_ascii_lowercase(), *s));
        let mut content = String::new();
        for word in words {
            let _ = writeln!(content, "{word}");
        }
        // Upstream unlinks glob ".checkpatch-camelcase.*", then opens the
        // cache for writing and prints each word, warning per word when the
        // open failed. unlink removes links, never their targets or folders.
        if let Ok(entries) = fs::read_dir(".") {
            for entry in entries.flatten() {
                if entry
                    .file_name()
                    .as_bytes()
                    .starts_with(b".checkpatch-camelcase.")
                {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        if let Err(e) = replace_file(Path::new(&cache), &crate::text::encode(&content)) {
            let _ = writeln!(
                self.run.err,
                "{}: Can't write '{cache}' {}",
                self.opt.program,
                crate::text::error_message(&e)
            );
            for _ in 0..self.run.camel.len() {
                let _ = writeln!(
                    self.run.err,
                    "print() on closed filehandle $camelcase_file at {} line 1251.",
                    self.opt.program
                );
            }
        }
    }
    pub(super) fn asm_include(&mut self, l: &Line<'_>) {
        if !self.opt.tree {
            return;
        }
        let Some(root) = self.opt.root.as_deref() else {
            return;
        };
        let Some(m) = l.raw.cap(r"^.\s*#\s*include\s*<asm/(.*)\.h>") else {
            return;
        };
        let file = format!("{}.h", &m[1]);
        let check = format!("include/linux/{file}");
        if check == l.file
            || m[1].has("irq|memory|time|reboot")
            || !safe_relative(Path::new(&check))
        {
            return;
        }
        let Ok(bytes) = fs::read(Path::new(&os(root)).join(os(&check))) else {
            return;
        };
        if decode(&bytes).lines().any(|row| {
            row.cap(r"#include\s+<asm/([^>]+)>")
                .is_some_and(|name| name.get(1) == file)
        }) {
            if l.file.starts_with("arch/") {
                self.check(
                    "ARCH_INCLUDE_LINUX",
                    format!("Consider using #include <linux/{file}> instead of <asm/{file}>"),
                    &l.curr(),
                );
            } else {
                self.warn(
                    "INCLUDE_LINUX",
                    format!("Use #include <linux/{file}> instead of <asm/{file}>"),
                    &l.curr(),
                );
            }
        }
    }
}
