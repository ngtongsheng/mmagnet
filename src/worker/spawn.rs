//! Starts the worker as a process that outlives the client and shares nothing with it. Returns its
//! process id.

use std::ffi::OsStr;
use std::io;
use std::path::Path;

/// Rust's own `spawn` lets the child inherit every inheritable handle. A program that captures the
/// client's output would then wait until the worker exits. `Start-Process` inherits none. Replace
/// this once `CommandExt::inherit_handles` is stable.
#[cfg(windows)]
#[allow(
    clippy::disallowed_methods,
    reason = "starts a hidden PowerShell with CREATE_NO_WINDOW, which starts the worker hidden too"
)]
pub fn detached(program: &Path, environment: &[(&str, &OsStr)]) -> io::Result<u32> {
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // The path travels in a variable, so nothing in it is read as PowerShell code. The working
    // folder is one that nobody wants to delete or unmount.
    const SCRIPT: &str = "$ErrorActionPreference = 'Stop'; \
        (Start-Process -PassThru -WindowStyle Hidden -WorkingDirectory $env:SystemRoot \
        -FilePath $env:MMAGNET_WORKER_PROGRAM -ArgumentList worker).Id";

    let system_root = std::env::var_os("SystemRoot")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "%SystemRoot% is not set"))?;
    let powershell =
        PathBuf::from(system_root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let output = Command::new(powershell)
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("MMAGNET_WORKER_PROGRAM", program)
        .envs(environment.iter().copied())
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()?;
    let id = String::from_utf8_lossy(&output.stdout).trim().parse();
    if let (true, Ok(id)) = (output.status.success(), id) {
        return Ok(id);
    }
    Err(io::Error::other(format!(
        "the background worker did not start: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    )))
}

#[cfg(not(windows))]
pub fn detached(_program: &Path, _environment: &[(&str, &OsStr)]) -> io::Result<u32> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "the background worker only runs on Windows so far",
    ))
}
