//! The command line: a client of the background worker. Nothing here asks a question, and nothing
//! releases a held file or widens the allowlist; only the TUI does that.

mod output;

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rsmagnet::config::Config;
use rsmagnet::worker::ipc::{
    Client, Failure, FailureKind, JobStatus, MAX_TORRENT_BYTES, Preview, Request, Response, Source,
};

use output::{Output, printable};

#[derive(Debug, Parser)]
#[command(name = "rsmagnet", version, about)]
struct Cli {
    /// Print exactly one JSON document on stdout, errors included
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// List the files of a torrent, without downloading them
    Ls {
        /// A magnet link or the path of a .torrent file
        source: PathBuf,
    },
    /// Put a torrent in the queue and print its job id
    Add {
        /// A magnet link or the path of a .torrent file
        source: PathBuf,
        /// File numbers as `ls` shows them; without it, every allowlisted file
        #[arg(long, value_delimiter = ',', value_name = "NUMBERS")]
        files: Option<Vec<usize>>,
    },
    /// Show all jobs, or one job and its files
    Status { id: Option<String> },
    /// Stop a job; its data stays in quarantine until `clean`
    Cancel { id: String },
    /// Delete ended jobs and what is left of them in quarantine
    Clean,
    /// Open the terminal interface
    Tui,
    #[command(hide = true)]
    Worker,
}

/// Each has its own exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorCode {
    Failed,
    Usage,
    NoSuchJob,
    Refused,
    WorkerUnavailable,
}

impl ErrorCode {
    fn exit_code(self) -> u8 {
        match self {
            Self::Failed => 1,
            Self::Usage => 2,
            Self::NoSuchJob => 3,
            Self::Refused => 4,
            Self::WorkerUnavailable => 5,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Failed => "failed",
            Self::Usage => "usage",
            Self::NoSuchJob => "no-such-job",
            Self::Refused => "refused",
            Self::WorkerUnavailable => "worker-unavailable",
        }
    }
}

#[derive(Debug)]
struct CliError {
    code: ErrorCode,
    message: String,
}

impl CliError {
    fn new(code: ErrorCode, message: impl ToString) -> Self {
        Self {
            code,
            message: message.to_string(),
        }
    }
}

impl From<Failure> for CliError {
    fn from(failure: Failure) -> Self {
        let code = match failure.kind {
            FailureKind::Invalid => ErrorCode::Usage,
            FailureKind::NoSuchJob => ErrorCode::NoSuchJob,
            FailureKind::Refused => ErrorCode::Refused,
            FailureKind::Failed => ErrorCode::Failed,
        };
        // It can quote names from the torrent.
        Self::new(code, printable(&failure.message))
    }
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let cli = match Cli::try_parse_from(&args) {
        Ok(cli) => cli,
        Err(e) => {
            // `--json` counts even though the command line as a whole did not parse.
            let json = args
                .iter()
                .take_while(|a| *a != "--")
                .any(|a| a == "--json");
            return output::parse_error(&e, json);
        }
    };
    match cli.command {
        Command::Worker => worker(),
        command => output::finish(execute(command), cli.json),
    }
}

fn worker() -> ExitCode {
    match rsmagnet::worker::main() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e:#}");
            ExitCode::FAILURE
        }
    }
}

fn execute(command: Command) -> Result<Output, CliError> {
    match command {
        Command::Ls { source } => {
            let source = read_source(&source)?;
            preview(&mut connect()?, source).map(Output::Preview)
        }
        Command::Add { source, files } => add(read_source(&source)?, files),
        Command::Status { id } => status(id),
        Command::Cancel { id } => {
            let request = Request::Cancel { id: id.clone() };
            match ask(&mut connect()?, &request)? {
                Response::Cancelled => Ok(Output::Cancelled { id }),
                other => Err(unexpected(&other)),
            }
        }
        Command::Clean => clean(),
        Command::Tui => Err(CliError::new(ErrorCode::Failed, "the TUI is not built yet")),
        Command::Worker => unreachable!("handled by the caller"),
    }
}

/// The client reads the .torrent file itself, so the worker never gets a path.
fn read_source(source: &Path) -> Result<Source, CliError> {
    if let Some(link) = source.to_str().filter(|s| s.starts_with("magnet:")) {
        return Ok(Source::Magnet(link.to_owned()));
    }
    let unreadable = |problem: String| {
        CliError::new(
            ErrorCode::Usage,
            format!(
                "{} is not a magnet link or a readable .torrent file: {problem}",
                source.display()
            ),
        )
    };
    let io_error = |e: std::io::Error| unreadable(e.to_string());
    // A device or a pipe could block for ever.
    if !fs::metadata(source).map_err(io_error)?.is_file() {
        return Err(unreadable("not a regular file".to_owned()));
    }
    let mut torrent = Vec::new();
    File::open(source)
        .map_err(io_error)?
        .take(MAX_TORRENT_BYTES as u64 + 1)
        .read_to_end(&mut torrent)
        .map_err(io_error)?;
    if torrent.len() > MAX_TORRENT_BYTES {
        return Err(unreadable(format!("larger than {MAX_TORRENT_BYTES} bytes")));
    }
    Ok(Source::Torrent(torrent))
}

fn connect() -> Result<Client, CliError> {
    let config = Config::load().map_err(|e| CliError::new(ErrorCode::Failed, e))?;
    rsmagnet::worker::connect(&config).map_err(unavailable)
}

fn unavailable(error: std::io::Error) -> CliError {
    CliError::new(
        ErrorCode::WorkerUnavailable,
        format!("no background worker: {error}"),
    )
}

fn ask(client: &mut Client, request: &Request) -> Result<Response, CliError> {
    Ok(client.request(request).map_err(unavailable)??)
}

/// Only a worker of another version answers with something else.
fn unexpected(response: &Response) -> CliError {
    CliError::new(
        ErrorCode::WorkerUnavailable,
        printable(&format!(
            "the background worker gave an unexpected answer: {response:?}"
        )),
    )
}

fn preview(client: &mut Client, source: Source) -> Result<Preview, CliError> {
    match ask(client, &Request::Preview { source })? {
        Response::Preview(preview) => Ok(preview),
        other => Err(unexpected(&other)),
    }
}

fn add(source: Source, files: Option<Vec<usize>>) -> Result<Output, CliError> {
    let mut client = connect()?;
    // The worker takes any file, for the TUI's sake, so the allowlist is enforced here. A magnet
    // link's file list has to arrive first.
    if let Some(files) = &files {
        check_selection(&preview(&mut client, source.clone())?, files)?;
    }
    match ask(&mut client, &Request::Add { source, files })? {
        Response::Added { id } => Ok(Output::Added { id }),
        other => Err(unexpected(&other)),
    }
}

fn check_selection(preview: &Preview, numbers: &[usize]) -> Result<(), CliError> {
    for &number in numbers {
        let Some(file) = preview.files.iter().find(|f| f.index == number) else {
            return Err(CliError::new(
                ErrorCode::Usage,
                format!("the torrent has no file {number}"),
            ));
        };
        if !file.allowlisted {
            return Err(CliError::new(
                ErrorCode::Refused,
                format!(
                    "file {number} ({}) is not on the allowlist; only the TUI can add it: \
                     rsmagnet tui",
                    printable(&file.path.join("/"))
                ),
            ));
        }
    }
    Ok(())
}

fn status(id: Option<String>) -> Result<Output, CliError> {
    let jobs: Vec<JobStatus> = match ask(&mut connect()?, &Request::List)? {
        Response::Jobs(jobs) => jobs,
        other => return Err(unexpected(&other)),
    };
    let Some(id) = id else {
        return Ok(Output::Jobs {
            jobs,
            with_files: false,
        });
    };
    let Some(job) = jobs.into_iter().find(|status| status.job.id == id) else {
        return Err(CliError::new(
            ErrorCode::NoSuchJob,
            format!("there is no job {id:?}"),
        ));
    };
    Ok(Output::Jobs {
        jobs: vec![job],
        with_files: true,
    })
}

fn clean() -> Result<Output, CliError> {
    let cleaned = match ask(&mut connect()?, &Request::Clean)? {
        Response::Cleaned(cleaned) => cleaned,
        other => return Err(unexpected(&other)),
    };
    if cleaned.problems.is_empty() {
        return Ok(Output::Cleaned { ids: cleaned.ids });
    }
    Err(CliError::new(
        ErrorCode::Failed,
        format!(
            "cleaned {} jobs, but not everything: {}",
            cleaned.ids.len(),
            printable(&cleaned.problems.join("; "))
        ),
    ))
}

#[cfg(test)]
mod tests {
    use rsmagnet::worker::ipc::PreviewFile;

    use super::*;

    #[test]
    fn only_allowlisted_files_can_be_picked() {
        let file = |index, allowlisted| PreviewFile {
            index,
            path: vec![format!("{index}.bin")],
            size: 1,
            allowlisted,
        };
        let preview = Preview {
            name: "t".to_owned(),
            info_hash: "h".to_owned(),
            files: vec![file(0, true), file(1, false), file(3, true)],
        };
        let code = |numbers: &[usize]| check_selection(&preview, numbers).map_err(|e| e.code);
        assert_eq!(code(&[0, 3]), Ok(()));
        assert_eq!(code(&[0, 1]), Err(ErrorCode::Refused));
        assert_eq!(code(&[2]), Err(ErrorCode::Usage));
    }
}
