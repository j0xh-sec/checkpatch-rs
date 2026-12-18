// SPDX-License-Identifier: GPL-2.0-only
//! Installation-level tests that require neither Perl nor a reference checkout.
use std::{
    ffi::OsString,
    fs,
    io::Write,
    os::unix::{ffi::OsStringExt, fs::PermissionsExt},
    path::PathBuf,
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

const BIN: &str = env!("CARGO_BIN_EXE_checkpatch-rs");
const PATCH: &[u8] = include_bytes!("compat/hidden.patch");
const OPTIONS: &[&str] = &["--no-tree", "--show-types", "-q", "--no-summary"];

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("checkpatch-test-{}-{id}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn cmd(&self) -> Command {
        let mut cmd = Command::new(BIN);
        cmd.current_dir(&self.0)
            .env_clear()
            .env("HOME", &self.0)
            .env("LC_ALL", "C")
            // A patch and its fixes must work without external interpreters.
            .env("PATH", &self.0)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd
    }
    fn run(&self, flags: &[&str], data: &[u8], code: i32) -> Output {
        let mut child = self
            .cmd()
            .args(OPTIONS)
            .args(flags)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(data).unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.code(), Some(code), "{result:?}");
        assert!(result.stderr.is_empty(), "{result:?}");
        result
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn stdin_order_and_line_anchors() {
    let dir = Scratch::new();
    let out = dir.run(&[], PATCH, 1);
    assert_eq!(out.stdout, b"WARNING:SPLIT_STRING: quoted string split across lines\n#7: FILE: kernel/demo.c:20:\n+\tpr_info(\"foo\"\n+\t\t\"bar\");\n\nWARNING:MISSING_SPACE: break quoted strings at a space character\n#7: FILE: kernel/demo.c:20:\n+\tpr_info(\"foo\"\n+\t\t\"bar\");\n\nWARNING:NEEDLESS_IF: kfree(NULL) is safe and this check is probably not required\n#9: FILE: kernel/demo.c:22:\n+\tif (p)\n+\t\tkfree(p);\n\n");
    assert_eq!(dir.0.read_dir().unwrap().count(), 0);
}

#[test]
fn filters_gate_hunk_edits_and_preserve_modes() {
    let dir = Scratch::new();
    let original = dir.0.join("data.patch");
    let sidecar = dir.0.join("data.patch.EXPERIMENTAL-checkpatch-fixes");
    fs::write(&original, PATCH).unwrap();
    fs::set_permissions(&original, fs::Permissions::from_mode(0o751)).unwrap();
    dir.run(
        &["--ignore=NEEDLESS_IF,SPLIT_STRING", "--fix", "data.patch"],
        b"",
        1,
    );
    assert!(!sidecar.exists());
    dir.run(
        &[
            "--types=NEEDLESS_IF",
            "--ignore=NEEDLESS_IF",
            "--fix",
            "data.patch",
        ],
        b"",
        1,
    );
    let expected = std::str::from_utf8(PATCH)
        .unwrap()
        .replace("+18,6", "+18,5")
        .replace("+\tif (p)\n+\t\tkfree(p);", "+\tkfree(p);");
    assert_eq!(fs::read(&original).unwrap(), PATCH);
    assert_eq!(fs::read(&sidecar).unwrap(), expected.as_bytes());
    dir.run(
        &["--types=NEEDLESS_IF", "--fix-inplace", "data.patch"],
        b"",
        1,
    );
    assert_eq!(fs::read(&original).unwrap(), expected.as_bytes());
    assert_eq!(
        original.metadata().unwrap().permissions().mode() & 0o777,
        0o751
    );
    assert!(
        dir.run(&["--types=NEEDLESS_IF", "data.patch"], b"", 0)
            .stdout
            .is_empty()
    );
}

#[test]
fn list_is_not_the_reporting_inventory() {
    let dir = Scratch::new();
    let result = dir.run(&["--list-types", "--color=never"], b"", 0);
    let text = String::from_utf8(result.stdout).unwrap();
    let names: Vec<_> = text.lines().skip(2).collect();
    assert_eq!(names.len(), 232);
    assert_eq!(names[0], "1\tALLOC_ARRAY_ARGS");
    assert_eq!(names[231], "232\tYIELD");
    for name in [
        "MULTIPLE_DECLARATION",
        "PREFER_ETH_ZERO_ADDR",
        "PREFER_ETH_BROADCAST_ADDR",
        "PREFER_ETHER_ADDR_COPY",
        "PREFER_ETHER_ADDR_EQUAL",
    ] {
        assert!(names.iter().any(|row| row.ends_with(name)));
    }
    assert!(!text.contains("MISSING_SPACE") && !text.contains("NEEDLESS_IF"));
}

#[test]
fn non_utf8_bytes_survive_a_sidecar_edit() {
    let dir = Scratch::new();
    let data = b"--- a/demo.c\n+++ b/demo.c\n@@ -0,0 +10 @@\n+/* \xff */  \n";
    dir.run(&["--types=TRAILING_WHITESPACE", "--fix", "-"], data, 1);
    assert_eq!(
        fs::read(dir.0.join("-.EXPERIMENTAL-checkpatch-fixes")).unwrap(),
        b"--- a/demo.c\n+++ b/demo.c\n@@ -0,0 +10 @@\n+/* \xff */\n"
    );
}

#[test]
fn arbitrary_input_names_are_not_command_strings() {
    let dir = Scratch::new();
    let name = OsString::from_vec(b"patch-$(touch unexpected)-\xff.patch".to_vec());
    fs::write(dir.0.join(&name), PATCH).unwrap();
    let output = dir.cmd().args(OPTIONS).arg(&name).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    assert_eq!(output.stdout, dir.run(&["-"], PATCH, 1).stdout);
    assert_eq!(dir.0.read_dir().unwrap().count(), 1);
}

#[test]
fn empty_input_stops_processing_the_rest() {
    let dir = Scratch::new();
    fs::write(dir.0.join("sample.patch"), PATCH).unwrap();
    fs::write(dir.0.join("empty.patch"), b"").unwrap();
    let result = dir.run(&["sample.patch", "empty.patch", "absent.patch"], b"", 0);
    assert_eq!(result.stdout, dir.run(&["-"], PATCH, 1).stdout);
}

#[test]
fn bundled_spelling_and_const_structs_work_outside_a_tree() {
    let dir = Scratch::new();
    let out=dir.run(&["--types=CONST_STRUCT,TYPO_SPELLING"],b"--- a/test.c\n+++ b/test.c\n@@ -0,0 +10,2 @@\n+/* teh adress */\n+struct file_operations ops;\n",1);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("WARNING:CONST_STRUCT:"));
    assert!(text.contains("WARNING:TYPO_SPELLING:"));
}

#[test]
fn concurrent_runs_share_one_camelcase_cache() {
    let dir = Scratch::new();
    for name in [
        "COPYING",
        "CREDITS",
        "Kbuild",
        "MAINTAINERS",
        "Makefile",
        "README",
    ] {
        fs::write(dir.0.join(name), b"").unwrap();
    }
    for folder in "arch include drivers fs init ipc kernel lib scripts Documentation".split(' ') {
        fs::create_dir_all(dir.0.join(folder)).unwrap();
    }
    fs::create_dir_all(dir.0.join("include/linux")).unwrap();
    let mut header = String::new();
    for i in 0..2000 {
        header.push_str(&format!("#define KnownName{i} {i}\n"));
    }
    fs::write(dir.0.join("include/linux/names.h"), header).unwrap();
    let patch =
        b"--- a/kernel/demo.c\n+++ b/kernel/demo.c\n@@ -10,1 +10,2 @@\n int a;\n+int NewName;\n";
    let children: Vec<_> = (0..8)
        .map(|_| {
            let mut child = dir
                .cmd()
                .args(["--strict", "--show-types", "-q", "--no-summary", "-"])
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(patch).unwrap();
            child
        })
        .collect();
    for child in children {
        let out = child.wait_with_output().unwrap();
        // Tree mode also requires a sign-off, so the patch fails overall.
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("CHECK:CAMELCASE:"));
    }
    let leftovers: Vec<_> = dir
        .0
        .read_dir()
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with(".checkpatch-camelcase"))
        .collect();
    assert_eq!(leftovers.len(), 1, "{leftovers:?}");
    assert!(leftovers[0].starts_with(".checkpatch-camelcase.date."));
    let cache = fs::read_to_string(dir.0.join(&leftovers[0])).unwrap();
    assert!(cache.lines().any(|w| w == "KnownName1999"));
}
