// SPDX-License-Identifier: GPL-2.0-only
fn main() -> std::process::ExitCode {
    checkpatch::run(std::env::args_os()).into()
}
