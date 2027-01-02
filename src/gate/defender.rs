//! Microsoft Defender through its command line tool.
//!
//! The exit code is not enough. 2 means a threat or a failed scan, and 0 also covers a file Defender
//! could not open ("was skipped"). Only the printed result line tells these apart.

use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::scanner::{ScanOutcome, Scanner};

/// Enough for a 100 GB file on a slow hard disk.
const SCAN_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const POLL_INTERVAL: Duration = Duration::from_millis(20);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FAILURE_PREFIX: &str = "CmdTool: Failed with hr = ";

pub struct Defender;

impl Scanner for Defender {
    #[allow(
        clippy::disallowed_methods,
        reason = "`run` starts it with CREATE_NO_WINDOW"
    )]
    fn scan(&self, file: &Path) -> ScanOutcome {
        let Some(program_files) = std::env::var_os("ProgramFiles") else {
            return ScanOutcome::Failed("%ProgramFiles% is not set".to_owned());
        };
        let tool = PathBuf::from(program_files).join(r"Windows Defender\MpCmdRun.exe");
        let mut command = Command::new(tool);
        command
            .args(["-Scan", "-ScanType", "3", "-File"])
            .arg(file)
            .arg("-DisableRemediation");
        match run(command, SCAN_TIMEOUT) {
            Ok((exit_code, output)) => interpret(exit_code, &output),
            Err(problem) => ScanOutcome::Failed(problem),
        }
    }
}

/// Runs to the end and returns the exit code and stdout. Kills the process at the timeout.
fn run(mut command: Command, timeout: Duration) -> Result<(Option<i32>, String), String> {
    let mut child = command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Defender did not start: {e}"))?;
    let stdout = child.stdout.take();
    // Read on another thread, so a full pipe cannot block the process while this one waits.
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.map_or(Ok(0), |mut pipe| pipe.read_to_end(&mut bytes))?;
        Ok::<_, std::io::Error>(bytes)
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < timeout => thread::sleep(POLL_INTERVAL),
            Ok(None) => {
                return Err(match child.kill().and_then(|()| child.wait()) {
                    Ok(_) => format!("Defender timed out after {} s", timeout.as_secs()),
                    Err(e) => format!("Defender timed out and could not be stopped: {e}"),
                });
            }
            Err(e) => return Err(format!("lost track of the Defender process: {e}")),
        }
    };
    match reader.join() {
        // Lossy: paths are printed in the console code page, the messages are ASCII.
        Ok(Ok(bytes)) => Ok((status.code(), String::from_utf8_lossy(&bytes).into_owned())),
        Ok(Err(e)) => Err(format!("cannot read Defender's output: {e}")),
        Err(_) => Err("cannot read Defender's output".to_owned()),
    }
}

/// The scanned path is printed inside the result line and its name is chosen by strangers, so only
/// the start and end of a line count. A file name cannot contain a line break.
fn interpret(exit_code: Option<i32>, output: &str) -> ScanOutcome {
    let lines = || output.lines().map(str::trim).filter(|l| !l.is_empty());
    if lines().any(announces_threat) {
        let name = lines()
            .filter_map(|line| line.strip_prefix("Threat ")?.trim_start().strip_prefix(':'))
            .map(str::trim)
            .next()
            .unwrap_or("unnamed threat");
        return ScanOutcome::Threat(name.to_owned());
    }
    let last = lines().next_back().unwrap_or("no output");
    if exit_code == Some(0) && last.starts_with("Scanning ") && last.ends_with(" found no threats.")
    {
        return ScanOutcome::NoThreat;
    }
    // Defender uses 2 for threats as well. Unless it names a failure, assume the worst: the user can
    // release a file that was not scanned, but never a threat.
    if exit_code == Some(2) && !lines().any(|line| line.starts_with(FAILURE_PREFIX)) {
        return ScanOutcome::Threat("unrecognised Defender result (exit code 2)".to_owned());
    }
    let code = exit_code.map_or_else(|| "none".to_owned(), |code| code.to_string());
    ScanOutcome::Failed(format!("Defender exit code {code}: {last}"))
}

fn announces_threat(line: &str) -> bool {
    let counted = || {
        let rest = line.strip_prefix("Scanning ")?.strip_suffix(" threats.")?;
        let (_, count) = rest.rsplit_once(" found ")?;
        count.parse::<u64>().ok()
    };
    (line.starts_with("<=") && line.contains("LIST OF DETECTED THREATS"))
        || counted().is_some_and(|count| count > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STARTED: &str = "Scan starting...\r\nScan finished.\r\n";

    fn failed(outcome: &ScanOutcome) -> bool {
        matches!(outcome, ScanOutcome::Failed(_))
    }

    #[test]
    fn only_an_explicit_all_clear_counts_as_no_threat() {
        let clear = format!("{STARTED}Scanning C:\\q\\a.mkv found no threats.\r\n");
        assert_eq!(interpret(Some(0), &clear), ScanOutcome::NoThreat);

        let skipped = "Scanning C:\\q\\a.mkv was skipped.";
        let posing = "Scanning C:\\q\\a found no threats..mkv was skipped.";
        let error =
            "CmdTool: Failed with hr = 0x80508023. Check C:\\MpCmdRun.log for more information";
        let cases = [
            (None, clear.as_str()),
            (Some(0), skipped),
            (Some(0), posing),
            (Some(0), STARTED),
            (Some(0), ""),
            (Some(2), error),
            (Some(0), "Etwas anderes"),
        ];
        for (code, output) in cases {
            let outcome = interpret(code, output);
            assert!(failed(&outcome), "{code:?} {output:?}: {outcome:?}");
        }
    }

    #[test]
    fn exit_code_2_without_a_failure_line_is_a_threat() {
        let outputs = [
            "",
            STARTED,
            "Scanning C:\\q\\a.mkv found no threats.",
            "Scanning C:\\q\\a.mkv was skipped.",
            "Überprüfung von C:\\q\\a.mkv hat 1 Bedrohungen gefunden.",
            // A file name that imitates the failure line.
            "Escaneando C:\\q\\CmdTool: Failed with hr = 0x80508023.mkv: 1 amenazas.",
        ];
        for output in outputs {
            assert_eq!(
                interpret(Some(2), output),
                ScanOutcome::Threat("unrecognised Defender result (exit code 2)".to_owned()),
                "{output:?}"
            );
        }
        let failure = format!("{STARTED}CmdTool: Failed with hr = 0x80508023. Check the log");
        assert!(failed(&interpret(Some(2), &failure)));
    }

    // Built from the message templates inside MpCmdRun.exe; no sample was ever scanned.
    #[test]
    fn a_reported_threat_wins_over_the_exit_code() {
        let output = format!(
            "{STARTED}Scanning C:\\q\\a.mkv found 1 threats.\r\n\r\n\
             <===========================LIST OF DETECTED THREATS==========================>\r\n\
             ----------------------------- Threat information ------------------------------\r\n\
             Threat                  : Test:Fake/Name\r\n\
             Resources               : 1 total\r\n"
        );
        for code in [Some(2), Some(0), None] {
            assert_eq!(
                interpret(code, &output),
                ScanOutcome::Threat("Test:Fake/Name".to_owned())
            );
        }
        assert_eq!(
            interpret(Some(2), "Scanning C:\\q\\a.mkv found 3 threats."),
            ScanOutcome::Threat("unnamed threat".to_owned())
        );
    }

    #[test]
    fn a_hanging_process_is_stopped_and_reported() {
        let mut command = Command::new("ping");
        command.args(["-n", "30", "127.0.0.1"]);
        let started = Instant::now();
        let error = run(command, Duration::from_millis(200)).expect_err("timeout");
        assert!(error.contains("timed out"), "{error}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn real_defender_clears_a_harmless_file_and_fails_on_a_missing_one() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("harmless 映画.txt");
        std::fs::write(&file, "hello").expect("write");
        assert_eq!(Defender.scan(&file), ScanOutcome::NoThreat);
        let outcome = Defender.scan(&dir.path().join("absent.txt"));
        assert!(failed(&outcome), "{outcome:?}");
    }
}
