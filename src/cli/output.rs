//! What a command prints: text for people, or one JSON document.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::process::ExitCode;

use rsmagnet::gate::HeldReason;
use rsmagnet::worker::ipc::{JobStatus, Preview};
use rsmagnet::worker::queue::{FileState, JobFile};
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
    Cleaned {
        ids: Vec<String>,
    },
}

/// Drops what could drive a terminal, or reorder or hide text: names come from strangers.
pub fn printable(text: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(
                c,
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{180E}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{2028}'..='\u{202E}'
                    | '\u{2060}'..='\u{206F}'
                    | '\u{FEFF}'
                    | '\u{E0000}'..='\u{E007F}'
            )
    };
    text.chars().filter(|&c| !hidden(c)).collect()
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
        Output::Cleaned { ids } => json!({ "cleaned": ids }),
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
        Output::Cleaned { ids } if ids.is_empty() => "nothing to clean\n".to_owned(),
        Output::Cleaned { ids } => format!("cleaned: {}\n", ids.join(", ")),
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

fn job(status: &JobStatus, with_files: bool) -> String {
    let job = &status.job;
    let mut text = format!("{}  {}", job.id, job.state);
    if let Some(progress) = status.progress {
        let percent = progress.done_bytes.saturating_mul(100) / progress.total_bytes.max(1);
        let _ = write!(text, "  {percent}%  {}/s", size(progress.bytes_per_second));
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
        if job.files.iter().any(is_releasable) {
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

fn is_releasable(file: &JobFile) -> bool {
    matches!(
        &file.state,
        FileState::Held { reason, .. }
            if !matches!(reason, HeldReason::Threat | HeldReason::Missing)
    )
}

fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KiB", "MiB", "GiB", "TiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use rsmagnet::worker::queue::{Job, JobState};

    use super::*;

    const HOSTILE: &str = "a\u{1b}[31mb\r\n\u{9b}\u{202E}c\u{2028}\u{200B}\u{E0041}d é";
    const HARMLESS: &str = "a[31mbcd é";

    #[test]
    fn names_from_strangers_cannot_drive_the_terminal() {
        assert_eq!(printable(HOSTILE), HARMLESS);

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
                requested: None,
                state: JobState::Held,
                detail: Some(HOSTILE.to_owned()),
                files: vec![held(HeldReason::TypeMismatch)],
            },
            progress: None,
        };
        assert_eq!(
            job(&status, true),
            format!(
                "1  held  {HARMLESS}\n  {HARMLESS}\n   0  held (type-mismatch)  {HARMLESS}: \
                 {HARMLESS}\nHeld files can be released in the TUI only: rsmagnet tui\n"
            )
        );
        assert!(!is_releasable(&held(HeldReason::Threat)));
    }

    #[test]
    fn sizes_are_readable() {
        let cases = [
            (0, "0 B"),
            (1023, "1023 B"),
            (1536, "1.5 KiB"),
            (3 << 30, "3.0 GiB"),
            (u64::MAX, "16777216.0 TiB"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(size(bytes), expected);
        }
    }
}
