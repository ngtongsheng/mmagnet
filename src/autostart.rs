//! The optional per-user entry that sweeps the quarantine at logon. It needs no admin rights.

use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const LOGON_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "rsmagnet";
/// Windows ignores longer entries.
const MAX_COMMAND_UTF16: usize = 260;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Points the entry at the running program, also if it pointed elsewhere before.
pub fn enable() -> io::Result<()> {
    enable_in(LOGON_KEY, &std::env::current_exe()?)
}

/// Succeeds if there is no entry.
pub fn disable() -> io::Result<()> {
    disable_in(LOGON_KEY)
}

pub fn is_enabled() -> io::Result<bool> {
    is_enabled_in(LOGON_KEY)
}

fn enable_in(key: &str, program: &Path) -> io::Result<()> {
    let command = sweep_command(program)?;
    let args = [
        "add", key, "/v", VALUE, "/t", "REG_SZ", "/d", &command, "/f",
    ];
    let output = reg(&args)?;
    if output.status.success() && is_enabled_in(key)? {
        return Ok(());
    }
    Err(failure("not enabled", &output))
}

fn disable_in(key: &str) -> io::Result<()> {
    if !is_enabled_in(key)? {
        return Ok(());
    }
    let output = reg(&["delete", key, "/v", VALUE, "/f"])?;
    if is_enabled_in(key)? {
        return Err(failure("not disabled", &output));
    }
    Ok(())
}

/// reg.exe exits with 1 for a missing value, and explains it only in the user's language.
fn is_enabled_in(key: &str) -> io::Result<bool> {
    let output = reg(&["query", key, "/v", VALUE])?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(failure("cannot read the registry", &output)),
    }
}

/// Without a headless console host, Windows would open a terminal window at every logon.
fn sweep_command(program: &Path) -> io::Result<String> {
    let console_host = system_program("conhost.exe")?;
    let (Some(console_host), Some(program)) = (console_host.to_str(), program.to_str()) else {
        return Err(io::Error::other("the program's path is not valid Unicode"));
    };
    let command = format!("\"{console_host}\" --headless \"{program}\" sweep");
    if command.encode_utf16().count() > MAX_COMMAND_UTF16 {
        return Err(io::Error::other(format!(
            "the program's path is too long: Windows allows {MAX_COMMAND_UTF16} characters for \
             the whole command"
        )));
    }
    Ok(command)
}

fn system_program(name: &str) -> io::Result<PathBuf> {
    let root = std::env::var_os("SystemRoot")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "%SystemRoot% is not set"))?;
    Ok(PathBuf::from(root).join("System32").join(name))
}

fn reg(args: &[&str]) -> io::Result<Output> {
    Command::new(system_program("reg.exe")?)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
}

fn failure(what: &str, output: &Output) -> io::Error {
    let problem = String::from_utf8_lossy(&output.stderr);
    io::Error::other(format!("{what}: {}", problem.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key of its own, so the test never touches the user's real logon entries.
    struct TestKey(String);

    impl TestKey {
        fn new() -> Self {
            Self(format!(
                r"HKCU\Software\rsmagnet-test-{}",
                std::process::id()
            ))
        }
    }

    impl Drop for TestKey {
        fn drop(&mut self) {
            // Fails if the test never created it.
            let _ = reg(&["delete", &self.0, "/f"]);
        }
    }

    #[test]
    fn the_entry_can_be_added_replaced_and_removed() {
        let key = TestKey::new();
        let entry = || {
            let output = reg(&["query", &key.0, "/v", VALUE]).expect("reg");
            String::from_utf8_lossy(&output.stdout).into_owned()
        };
        assert!(!is_enabled_in(&key.0).expect("read"));
        disable_in(&key.0).expect("nothing to disable");

        for folder in ["Old Folder", "New Folder"] {
            let program = PathBuf::from(format!(r"C:\{folder}\rsmagnet.exe"));
            enable_in(&key.0, &program).expect("enable");
            assert!(is_enabled_in(&key.0).expect("read"));
            let expected = format!("--headless \"C:\\{folder}\\rsmagnet.exe\" sweep");
            assert!(entry().contains(&expected), "{}", entry());
        }

        disable_in(&key.0).expect("disable");
        assert!(!is_enabled_in(&key.0).expect("read"));
    }

    #[test]
    fn a_command_that_windows_would_ignore_is_refused() {
        let long = PathBuf::from(format!(r"C:\{}\rsmagnet.exe", "a".repeat(250)));
        assert!(sweep_command(&long).is_err());
    }
}
