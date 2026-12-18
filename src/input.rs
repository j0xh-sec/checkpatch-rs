// SPDX-License-Identifier: GPL-2.0-only
use crate::{
    cli::Options,
    regex::{Match, Regex},
    text::{decode, error_message, os, which},
};
use std::{
    fmt::Write,
    fs,
    io::{self, Read},
    process::{Command, Stdio},
};

pub struct Input {
    pub name: String,
    pub title: String,
    pub file: bool,
    pub bytes: Vec<u8>,
}

fn git() -> Command {
    let mut cmd = Command::new("git");
    cmd.env("LANGUAGE", "en_US.UTF-8");
    cmd
}

pub fn commit_info(
    opt: &Options,
    id: &str,
    default: Option<(&str, &str)>,
    err: &mut String,
) -> Option<(String, String)> {
    let fallback = || default.map(|(id, title)| (id.to_owned(), title.to_owned()));
    if !which("git", &opt.program, err) || !opt.gitroot.exists() || !id.has(r"(?i)^[a-f\d]+$") {
        return fallback();
    }
    let Ok(result) = git()
        .args(["log", "--no-color", "--format=%H %s", "-1", id])
        .output()
    else {
        return fallback();
    };
    if !result.status.success() {
        if decode(&result.stderr).starts_with("error: short SHA1") {
            return fallback();
        }
        return None;
    }
    let line = decode(&result.stdout);
    let Some((hash, subject)) = line
        .lines()
        .next()
        .and_then(|s| s.trim_ascii().split_once(' '))
    else {
        return fallback();
    };
    Some((hash.chars().take(12).collect(), subject.into()))
}

pub fn expand(opt: &Options, err: &mut String) -> Result<Vec<(String, String)>, u8> {
    if !opt.git {
        return Ok(opt
            .inputs
            .iter()
            .map(|n| {
                (
                    n.clone(),
                    if n == "-" {
                        "Your patch".into()
                    } else {
                        n.clone()
                    },
                )
            })
            .collect());
    }
    if !opt.gitroot.exists() {
        let _ = writeln!(err, "{}: No git repository found", opt.program);
        return Err(2);
    }
    let mut commits = vec![];
    let mut status = 0;
    for arg in &opt.inputs {
        let mut cmd = git();
        cmd.args(["log", "--no-color", "--no-merges", "--pretty=format:%H %s"]);
        let revision = if let Some(m) = arg.cap(r"^(.*)-(\d+)$") {
            cmd.arg(format!("-{}", &m[2]));
            m.get(1)
        } else {
            if !arg.contains("..") {
                cmd.arg("-1");
            }
            arg
        };
        if revision.starts_with('-') && revision != "-" {
            let _ = writeln!(err, "{}: invalid git revision: {revision}", opt.program);
            return Err(2);
        }
        if !revision.is_empty() {
            cmd.arg(os(revision));
        }
        match cmd.output() {
            Ok(o) => {
                status = o.status.code().unwrap_or(1) as u8;
                err.push_str(&decode(&o.stderr));
                for line in decode(&o.stdout).lines() {
                    if let Some(m) = line.cap(r"^([a-fA-F\d]{40}) (.*)$") {
                        commits.push((
                            m[1].to_string(),
                            format!("Commit {} (\"{}\")", &m[1][..12], &m[2]),
                        ));
                    }
                }
            }
            Err(e) => {
                let _ = writeln!(
                    err,
                    "{}: git log failed - {}",
                    opt.program,
                    error_message(&e)
                );
                return Err(2);
            }
        }
    }
    if commits.is_empty() {
        let _ = writeln!(err, "{}: no git commits after extraction!", opt.program);
        return Err(if status == 0 { 255 } else { status });
    }
    commits.reverse();
    Ok(commits)
}

/// Upstream's git_is_single_file(), which runs for every input in every mode.
fn tracked(opt: &Options, name: &str, err: &mut String) -> bool {
    which("git", &opt.program, err)
        && opt.gitroot.exists()
        && git()
            .args(["ls-files", "--"])
            .args(name.split_ascii_whitespace().map(os))
            .output()
            .is_ok_and(|out| {
                // Upstream counts lines, then interpolates the name into
                // m{^$filename$}, so metacharacters keep their meaning.
                let listed = decode(&out.stdout);
                listed.matches('\n').count() == 1
                    && Regex::new(&format!("^{name}$")).is_ok_and(|re| re.is_match(&listed))
            })
}

pub fn read(opt: &Options, name: String, mut title: String, err: &mut String) -> Result<Input, u8> {
    let tracked = tracked(opt, &name, err);
    // A tracked path switches this input to file mode. Git mode still reads
    // the commit first, exactly as upstream orders its branches.
    let file = opt.file || tracked;
    let failure = |e: io::Error, op: &str, err: &mut String| {
        let _ = writeln!(
            err,
            "{}: {name}: {op} failed - {}",
            opt.program,
            error_message(&e)
        );
        e.raw_os_error().unwrap_or(2) as u8
    };
    let bytes = if opt.git || file {
        let (mut cmd, op) = if opt.git {
            let mut cmd = git();
            cmd.args(["format-patch", "-M", "--stdout", "-1"])
                .arg(os(&name));
            (cmd, "git format-patch")
        } else {
            let mut cmd = Command::new("diff");
            // Upstream splits unquoted filenames on ASCII whitespace.
            // Preserve that argument boundary without invoking a shell.
            cmd.args(["-u", "--", "/dev/null"])
                .args(name.split_ascii_whitespace().map(os))
                .stdin(Stdio::inherit());
            (cmd, "diff")
        };
        let output = cmd.output().map_err(|e| failure(e, op, err))?;
        err.push_str(&decode(&output.stderr));
        output.stdout
    } else if name == "-" {
        let mut bytes = vec![];
        io::stdin()
            .read_to_end(&mut bytes)
            .map_err(|e| failure(e, "read", err))?;
        bytes
    } else {
        fs::read(os(&name)).map_err(|e| failure(e, "open", err))?
    };
    if name == "-" {
        for line in decode(&bytes).split('\n') {
            if let Some(m) = line.cap(r"(?i)^Subject:\s+(.+)") {
                title = format!("\"{}\"", &m[1]);
            }
        }
    }
    Ok(Input {
        name,
        title,
        file,
        bytes,
    })
}
