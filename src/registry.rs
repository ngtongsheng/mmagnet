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

#[allow(
    clippy::disallowed_methods,
    reason = "the one start of reg.exe, with CREATE_NO_WINDOW"
)]
pub(crate) fn reg(args: &[&str]) -> io::Result<Output> {
    Command::new(system_program("reg.exe")?)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
}

/// Writes a `REG_SZ` value and the keys above it. `None` names the default value.
pub(crate) fn set_value(key: &str, name: Option<&str>, data: &str) -> io::Result<()> {
    let mut args = vec!["add", key];
    match name {
        Some(name) => args.extend(["/v", name]),
        None => args.push("/ve"),
    }
    args.extend(["/t", "REG_SZ", "/d", data, "/f"]);
    let output = reg(&args)?;
    if output.status.success() {
        return Ok(());
    }
    Err(failure(&format!("cannot write {key}"), &output))
}

/// Succeeds if there is no such value.
pub(crate) fn delete_value(key: &str, name: &str) -> io::Result<()> {
    if !exists(&["query", key, "/v", name])? {
        return Ok(());
    }
    delete(&["delete", key, "/v", name, "/f"])
}

/// The value must be set: `reg.exe` cannot tell whether a default value is.
pub(crate) fn delete_default_value(key: &str) -> io::Result<()> {
    delete(&["delete", key, "/ve", "/f"])
}

/// Deletes a key with everything below it. Succeeds if there is no such key.
pub(crate) fn delete_key(key: &str) -> io::Result<()> {
    if !exists(&["query", key])? {
        return Ok(());
    }
    delete(&["delete", key, "/f"])
}

/// reg.exe exits with 1 for what is missing, and explains it only in the user's language.
fn exists(query: &[&str]) -> io::Result<bool> {
    let output = reg(query)?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(failure("cannot read the registry", &output)),
    }
}

fn delete(args: &[&str]) -> io::Result<()> {
    let output = reg(args)?;
    if output.status.success() {
        return Ok(());
    }
    Err(failure("cannot delete from the registry", &output))
}

/// Runs a script in a hidden Windows PowerShell and returns what it printed. Text from outside goes
/// in through `variables`, so that none of it is read as code.
#[allow(
    clippy::disallowed_methods,
    reason = "the one start of PowerShell for scripts, with CREATE_NO_WINDOW"
)]
pub(crate) fn powershell(script: &str, variables: &[(&str, &str)]) -> io::Result<String> {
    let output = Command::new(system_program(r"WindowsPowerShell\v1.0\powershell.exe")?)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .envs(variables.iter().copied())
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    Err(failure("PowerShell failed", &output))
}

/// What `reg.exe` said when it did not do what it was asked to.
pub(crate) fn failure(what: &str, output: &Output) -> io::Error {
    let problem = String::from_utf8_lossy(&output.stderr);
    io::Error::other(format!("{what}: {}", problem.trim()))
}
