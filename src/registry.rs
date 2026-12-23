//! The per-user registry, changed through `reg.exe` without a console window.

use std::io;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) fn system_program(name: &str) -> io::Result<PathBuf> {
    let root = std::env::var_os("SystemRoot")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "%SystemRoot% is not set"))?;
    Ok(PathBuf::from(root).join("System32").join(name))
}

pub(crate) fn reg(args: &[&str]) -> io::Result<Output> {
    Command::new(system_program("reg.exe")?)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
}

/// What `reg.exe` said when it did not do what it was asked to.
pub(crate) fn failure(what: &str, output: &Output) -> io::Error {
    let problem = String::from_utf8_lossy(&output.stderr);
    io::Error::other(format!("{what}: {}", problem.trim()))
}
