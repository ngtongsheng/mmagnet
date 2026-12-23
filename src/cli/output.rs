//! What a command prints: text for people, or one JSON document.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rsmagnet::text::{printable, size};
use rsmagnet::worker::ipc::{JobStatus, Preview};
use rsmagnet::worker::queue::{FileState, JobFile, JobState};
use serde_json::{Value, json};

use super::{CliError, ErrorCode};

pub enum Output {
    Preview(Preview),
    Added {
        id: String,
    },
    Jobs {
        jobs: Vec<JobStatus>,
        with_files: bool,
    },
    Cancelled {
        id: String,
    },
    Deleted {
        id: String,
        trashed: Vec<PathBuf>,
        problems: Vec<String>,
    },
    Cleaned {
        ids: Vec<String>,
    },
    Swept {
        jobs: Vec<JobStatus>,
        problems: Vec<String>,
    },
    Settings {
        upload_limit_kbps: NonZeroU32,
        max_active: NonZeroUsize,
        file: PathBuf,
    },
    #[cfg(windows)]
    Autostart {
        enabled: bool,
    },
}

pub fn finish(result: Result<Output, CliError>, json: bool) -> ExitCode {
    let result = result.and_then(|output| {
        if !json {
            return Ok(human(&output));
        }
        let document = document(&output).map_err(|e| CliError::new(ErrorCode::Failed, e))?;
        Ok(format!("{document}\n"))
    });
    match result {
        Ok(text) => print(&text, ExitCode::SUCCESS),
        Err(error) => fail(&error, json),
    }
}

/// Also what `--help` and `--version` come out as.
pub fn parse_error(error: &clap::Error, json: bool) -> ExitCode {
    use clap::error::ErrorKind;

    let text = error.render().to_string();
    let asked_for = match error.kind() {
        ErrorKind::DisplayHelp => Some("help"),
        ErrorKind::DisplayVersion => Some("version"),
        _ => None,
    };
    match (asked_for, json) {
        (Some(key), true) => print(
            &format!("{}\n", json!({ key: text.trim_end() })),
            ExitCode::SUCCESS,
        ),
        (Some(_), false) => print(&text, ExitCode::SUCCESS),
        (None, true) => fail(&CliError::new(ErrorCode::Usage, text.trim_end()), true),
        (None, false) => {
            eprint!("{text}");
            ExitCode::from(ErrorCode::Usage.exit_code())
        }
    }
}

fn fail(error: &CliError, json: bool) -> ExitCode {
    let code = ExitCode::from(error.code.exit_code());
    if !json {
        eprintln!("error: {}", error.message);
        return code;
    }
    let document = json!({ "error": { "code": error.code.name(), "message": error.message } });
    print(&format!("{document}\n"), code)
}

/// A reader that stops early, like `head`, is not a failure.
fn print(text: &str, code: ExitCode) -> ExitCode {
    let mut stdout = io::stdout().lock();
    match stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => {
            eprintln!("error: cannot write the output: {e}");
            ExitCode::FAILURE
        }
        _ => code,
    }
}

/// Names are kept as they are: JSON is for programs, and escapes what would break it.
fn document(output: &Output) -> serde_json::Result<Value> {
    Ok(match output {
        Output::Preview(preview) => serde_json::to_value(preview)?,
        Output::Added { id } => json!({ "id": id }),
        Output::Jobs { jobs, .. } => json!({ "jobs": serde_json::to_value(jobs)? }),
        Output::Cancelled { id } => json!({ "cancelled": id }),
        Output::Deleted {
            id,
            trashed,
            problems,
        } => json!({ "deleted": id, "trashed": trashed, "problems": problems }),
        Output::Cleaned { ids } => json!({ "cleaned": ids }),
        Output::Swept { jobs, problems } => {
            json!({ "jobs": serde_json::to_value(jobs)?, "problems": problems })
        }
        Output::Settings {
            upload_limit_kbps,
            max_active,
            file,
        } => json!({
            "upload_limit_kbps": upload_limit_kbps,
            "max_active": max_active,
            "file": file,
        }),
        #[cfg(windows)]
        Output::Autostart { enabled } => json!({ "enabled": enabled }),
    })
}

fn human(output: &Output) -> String {
    match output {
        Output::Preview(preview) => listing(preview),
        Output::Added { id } => format!("added job {id}\n"),
        Output::Jobs { jobs, .. } if jobs.is_empty() => "no jobs\n".to_owned(),
        Output::Jobs { jobs, with_files } => {
            jobs.iter().map(|status| job(status, *with_files)).collect()
        }
        Output::Cancelled { id } => format!("cancelled job {}\n", printable(id)),
        Output::Deleted {
            id,
            trashed,
            problems,
        } => deletion(id, trashed, problems),
        Output::Cleaned { ids } if ids.is_empty() => "nothing to clean\n".to_owned(),
        Output::Cleaned { ids } => format!("cleaned: {}\n", ids.join(", ")),
        Output::Swept { jobs, problems } => summary(jobs, problems),
        Output::Settings {
            upload_limit_kbps,
            max_active,
            file,
        } => settings(*upload_limit_kbps, *max_active, file),
        #[cfg(windows)]
        Output::Autostart { enabled: true } => "autostart is enabled\n".to_owned(),
        #[cfg(windows)]
        Output::Autostart { enabled: false } => "autostart is disabled\n".to_owned(),
    }
}

// Writing to a `String` cannot fail, so the results of `write!` below carry nothing.

fn listing(preview: &Preview) -> String {
    let mut text = format!("{}\n", printable(&preview.name));
    for file in &preview.files {
        let note = if file.allowlisted {
            ""
        } else {
            "  [not on the allowlist, TUI only]"
        };
        let _ = writeln!(
            text,
            "{:>4}  {:>10}  {}{note}",
            file.index,
            size(file.size),
            printable(&file.path.join("/")),
        );
    }
    text
}

fn deletion(id: &str, trashed: &[PathBuf], problems: &[String]) -> String {
    let mut text = format!("deleted job {}\n", printable(id));
    for path in trashed {
        let path = printable(&path.display().to_string());
        let _ = writeln!(text, "moved to the Recycle Bin: {path}");
    }
    for problem in problems {
        let _ = writeln!(text, "skipped: {}", printable(problem));
    }
    text
}

fn settings(upload_limit_kbps: NonZeroU32, max_active: NonZeroUsize, file: &Path) -> String {
    let file = printable(&file.display().to_string());
    format!(
        "upload_limit_kbps: {upload_limit_kbps} KiB/s\nmax_active: {max_active}\nfile: {file}\n"
    )
}

/// Files are listed only where something is left for the user to decide.
fn summary(jobs: &[JobStatus], problems: &[String]) -> String {
    if jobs.is_empty() && problems.is_empty() {
        return "nothing to sweep\n".to_owned();
    }
    let mut text: String = jobs
        .iter()
        .map(|status| job(status, status.job.state == JobState::Held))
        .collect();
    for problem in problems {
        let _ = writeln!(text, "skipped: {}", printable(problem));
    }
    text
}

fn job(status: &JobStatus, with_files: bool) -> String {
    let job = &status.job;
    let mut text = format!("{}  {}", job.id, job.state);
    if let Some(progress) = status.progress {
        let percent = progress.done_bytes.saturating_mul(100) / progress.total_bytes.max(1);
        let _ = write!(
            text,
            "  {percent}%  down {}/s  up {}/s",
            size(progress.bytes_per_second),
            size(progress.upload_bytes_per_second)
        );
    }
    let name = job
        .name
        .as_deref()
        .map_or_else(|| "(name not known yet)".to_owned(), printable);
    let _ = writeln!(text, "  {name}");
    if let Some(detail) = &job.detail {
        let _ = writeln!(text, "  {}", printable(detail));
    }
    if with_files {
        for file in &job.files {
            let _ = writeln!(text, "{}", file_line(file));
        }
        let releasable = |file: &JobFile| matches!(&file.state, FileState::Held { reason, .. } if reason.releasable());
        if job.files.iter().any(releasable) {
            text.push_str("Held files can be released in the TUI only: rsmagnet tui\n");
        }
    }
    text
}

fn file_line(file: &JobFile) -> String {
    let path = printable(&file.path.join("/"));
    let state = match &file.state {
        FileState::Pending => format!("pending  {path}"),
        FileState::Clean { path: target } => {
            format!("clean  {}", printable(&target.display().to_string()))
        }
        FileState::Released { path: target } => {
            format!("released  {}", printable(&target.display().to_string()))
        }
        FileState::Held { reason, detail } => {
            format!("held ({reason})  {path}: {}", printable(detail))
        }
    };
    format!("{:>4}  {state}", file.index)
}

#[cfg(test)]
mod tests {
    use rsmagnet::gate::HeldReason;
    use rsmagnet::worker::queue::Job;

    use super::*;

    const HOSTILE: &str = "a\u{1b}[31mb\r\n\u{9b}\u{202E}c\u{2028}\u{200B}\u{E0041}d é";
    const HARMLESS: &str = "a[31mbcd é";

    /// The binary's tests cannot reach this: it would use the real Recycle Bin.
    #[test]
    fn a_deletion_says_what_was_recycled_and_what_was_skipped() {
        let deleted = Output::Deleted {
            id: "1".to_owned(),
            trashed: vec![PathBuf::from(HOSTILE)],
            problems: vec![HOSTILE.to_owned()],
        };
        assert_eq!(
            human(&deleted),
            format!("deleted job 1\nmoved to the Recycle Bin: {HARMLESS}\nskipped: {HARMLESS}\n")
        );
        assert_eq!(
            document(&deleted).expect("json"),
            json!({ "deleted": "1", "trashed": [HOSTILE], "problems": [HOSTILE] })
        );
    }

    #[test]
    fn names_from_strangers_cannot_drive_the_terminal() {
        let held = |reason| JobFile {
            index: 0,
            path: vec![HOSTILE.to_owned()],
            size: 1,
            state: FileState::Held {
                reason,
                detail: HOSTILE.to_owned(),
            },
        };
        let status = JobStatus {
            job: Job {
                id: "1".to_owned(),
                name: Some(HOSTILE.to_owned()),
                info_hash: String::new(),
                magnet: None,
                origin: None,
                requested: None,
                imported: false,
                state: JobState::Held,
                detail: Some(HOSTILE.to_owned()),
                files: vec![held(HeldReason::TypeMismatch)],
            },
            progress: None,
            waiting: None,
        };
        assert_eq!(
            job(&status, true),
            format!(
                "1  held  {HARMLESS}\n  {HARMLESS}\n   0  held (type-mismatch)  {HARMLESS}: \
                 {HARMLESS}\nHeld files can be released in the TUI only: rsmagnet tui\n"
            )
        );
    }
}
