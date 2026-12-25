//! The command line: a client of the background worker. Nothing here asks a question, and nothing
//! releases a held file or widens the allowlist; only the TUI or Magnet does that. `config set` reaches
//! the settings that no safety check depends on, `vpn` the VPN lock, and nothing else in `config.toml`.

mod output;
mod vpn;

use std::ffi::OsString;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use clap::{Parser, Subcommand, ValueEnum};
use mmagnet::config::{Config, ConfigError};
use mmagnet::pasted;
use mmagnet::settings::{Saved, SettingsChange, WorkerUpdate};
use mmagnet::text::printable;
use mmagnet::worker::ipc::{
    Client, Failure, FailureKind, JobStatus, Preview, PreviewFile, Request, Response, Source,
    WebPreview,
};

use crate::tui;
use output::Output;
use vpn::VpnAction;

/// How often a waiting command looks at its jobs.
const POLL_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Debug, Parser)]
#[command(name = "mmagnet", version, about)]
struct Cli {
    /// Print exactly one JSON document on stdout, errors included
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// List the files of a torrent, or name and size of the file behind a link, without downloading
    Ls {
        /// A magnet link, an info hash, the path of a .torrent file, or an https link to one or to
        /// any other file
        source: PathBuf,
    },
    /// Put a torrent or the file behind a link in the queue and print the job id
    Add {
        /// A magnet link, an info hash, the path of a .torrent file, or an https link to one or to
        /// any other file
        source: PathBuf,
        /// File numbers as `ls` shows them; without it, every allowlisted file, likely junk included
        #[arg(long, value_delimiter = ',', value_name = "NUMBERS")]
        files: Option<Vec<usize>>,
        /// For an https link to a file: the SHA-256 it must have, or the download fails
        #[arg(long, value_name = "HASH", conflicts_with = "files")]
        sha256: Option<String>,
    },
    /// Show all jobs, or one job and its files
    Status { id: Option<String> },
    /// Print the SHA-256 of a held file
    Hash {
        id: String,
        /// The held file's number as `status <ID>` shows it
        #[arg(long, value_name = "NUMBER")]
        file: usize,
    },
    /// Stop a job; its data stays in quarantine until `clean`
    Cancel { id: String },
    /// Pause a queued or running download; it keeps its data and waits until `resume`
    Pause { id: String },
    /// Put a paused download back in line
    Resume { id: String },
    /// Delete one job; its quarantined data, held files included, is deleted for good
    ///
    /// An active job is stopped first. A job that is being checked cannot be deleted. Files
    /// already in the output folder stay there, unless `--downloads` is given, and the .torrent file
    /// stays where it is, unless `--torrent` is given. With `--file`, only that held file is
    /// deleted; after the last one, a job that delivered no files is deleted too.
    Delete {
        id: String,
        /// Delete only this held file, by its number as `status <ID>` shows it
        #[arg(long, value_name = "NUMBER", conflicts_with_all = ["downloads", "torrent"])]
        file: Option<usize>,
        /// Also move the files the job delivered to the Recycle Bin
        #[arg(long)]
        downloads: bool,
        /// Also move the .torrent file the job was added from to the Recycle Bin, if it is unchanged
        #[arg(long)]
        torrent: bool,
    },
    /// Delete ended jobs and what is left of them in quarantine
    Clean,
    /// Check downloads that another system on this PC left in quarantine, and wait for the result
    ///
    /// Files that could not be scanned earlier are scanned again.
    Sweep,
    /// Show the limits, the number of active downloads and keep-awake; `config set` changes one
    Config {
        #[command(subcommand)]
        action: Option<ConfigAction>,
    },
    /// Show the VPN lock; `vpn lock` sends all traffic through one adapter, or none
    Vpn {
        #[command(subcommand)]
        action: Option<VpnAction>,
    },
    /// Sweep automatically at every logon
    #[cfg(windows)]
    Autostart {
        #[command(subcommand)]
        action: AutostartAction,
    },
    /// Open magnet links and .torrent files with Magnet, or with this program if Magnet is not installed
    #[cfg(windows)]
    Links {
        #[command(subcommand)]
        action: LinksAction,
    },
    /// Open the terminal interface; also what runs without a command
    Tui,
    /// Open the terminal interface on the files of one torrent, as a click on a link does
    #[command(hide = true)]
    Open {
        /// A magnet link or the full path of a .torrent file; never read as an option
        #[arg(last = true)]
        target: Vec<OsString>,
    },
    #[command(hide = true)]
    Worker,
}

#[derive(Debug, Subcommand)]
enum ConfigAction {
    /// Save one setting in config.toml; running downloads follow at once
    Set {
        key: Setting,
        /// A whole number; `none` ends the download limit, `keep_awake` takes `on` or `off`
        value: String,
    },
}

/// The settings that can be changed, named as in `config.toml`.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum Setting {
    /// Upload limit in KiB/s, at least 16
    #[value(name = "upload_limit_kbps")]
    UploadLimitKbps,
    /// Downloads that run at the same time, at least 1
    #[value(name = "max_active")]
    MaxActive,
    /// Download limit in KiB/s, at least 16, or `none`
    #[value(name = "download_limit_kbps")]
    DownloadLimitKbps,
    /// Whether the PC stays awake while a download moves: `on` or `off`
    #[value(name = "keep_awake")]
    KeepAwake,
}

#[cfg(windows)]
#[derive(Debug, Subcommand)]
enum AutostartAction {
    /// Add an entry for this program to your logon entries
    Enable,
    /// Remove it
    Disable,
    /// Show whether it is there
    Status,
}

#[cfg(windows)]
#[derive(Debug, Subcommand)]
enum LinksAction {
    /// Register Magnet, or this program if Magnet is not installed, for your account
    ///
    /// What another program has registered stays; then choose Magnet or mmagnet in Settings.
    Enable,
    /// Remove what `enable` registered
    Disable,
    /// Show whether it is registered
    Status,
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
        Some(Command::Worker) => worker(),
        // It draws its own screen, so only a failure is printed.
        None | Some(Command::Tui) => match open_tui(None) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => output::finish(Err(error), cli.json),
        },
        Some(Command::Open { target }) => match open_tui(Some(mmagnet::open::check(&target))) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                let code = output::finish(Err(error), cli.json);
                keep_window();
                code
            }
        },
        Some(command) => output::finish(execute(command), cli.json),
    }
}

/// Refused without a terminal: only a person may release files and widen the allowlist.
fn open_tui(opened: Option<Result<PathBuf, &str>>) -> Result<(), CliError> {
    if !(io::stdin().is_terminal() && io::stdout().is_terminal()) {
        return Err(CliError::new(
            ErrorCode::Refused,
            "the terminal interface needs a terminal; without one, see mmagnet --help",
        ));
    }
    tui::run(load_config()?, opened).map_err(|e| {
        CliError::new(
            ErrorCode::Failed,
            format!("the terminal interface failed: {e}"),
        )
    })
}

/// A window that a click opened closes with the program, so its error waits to be read.
fn keep_window() {
    if io::stdin().is_terminal() && io::stdout().is_terminal() {
        eprintln!("Press Enter to close.");
        // Closing is all that is left, whatever this returns.
        let _ = io::stdin().read_line(&mut String::new());
    }
}

fn worker() -> ExitCode {
    match mmagnet::worker::main() {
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
            if let Some(url) = web_link(&source)? {
                let found = preview_web(&mut connect()?, url)?;
                return Ok(Output::Preview(as_listing(found)));
            }
            let (source, _, mut client) = read_source(&source)?;
            preview(&mut client, source).map(Output::Preview)
        }
        Command::Add {
            source,
            files,
            sha256,
        } => match web_link(&source)? {
            Some(url) => add_web(url, files.is_some(), sha256),
            None if sha256.is_some() => Err(CliError::new(
                ErrorCode::Usage,
                "--sha256 is only for an https link to a file that is not a .torrent file",
            )),
            None => add(&source, files),
        },
        Command::Status { id } => status(id),
        Command::Hash { id, file } => hash(id, file),
        Command::Cancel { id } => {
            let request = Request::Cancel { id: id.clone() };
            match ask(&mut connect()?, &request)? {
                Response::Cancelled => Ok(Output::Cancelled { id }),
                other => Err(unexpected(&other)),
            }
        }
        Command::Pause { id } => pause(id),
        Command::Resume { id } => resume(id),
        Command::Delete {
            id,
            file: Some(file),
            ..
        } => delete_file(id, file),
        Command::Delete {
            id,
            file: None,
            downloads,
            torrent,
        } => delete(id, downloads, torrent),
        Command::Clean => clean(),
        Command::Sweep => sweep(),
        Command::Config { action } => config(action),
        Command::Vpn { action } => vpn::run(action),
        #[cfg(windows)]
        Command::Autostart { action } => autostart(&action),
        #[cfg(windows)]
        Command::Links { action } => links(&action),
        Command::Tui | Command::Open { .. } | Command::Worker => {
            unreachable!("handled by the caller")
        }
    }
}

/// What was typed, the file it was read from and the worker. The client reads a .torrent file itself,
/// so the worker does not depend on the path; a link to one is fetched by the worker.
fn read_source(typed: &Path) -> Result<(Source, Option<PathBuf>, Client), CliError> {
    if let Some(url) = typed.to_str().filter(|text| pasted::torrent_link(text)) {
        let url = url.to_owned();
        let mut client = connect()?;
        let request = Request::FetchTorrent { url };
        return match ask(&mut client, &request).map_err(older_worker)? {
            Response::Torrent(torrent) => Ok((Source::Torrent(torrent), None, client)),
            other => Err(unexpected(&other)),
        };
    }
    let source = Source::read(typed).map_err(|e| CliError::new(ErrorCode::Usage, e))?;
    let origin = source.origin(typed);
    Ok((source, origin, connect()?))
}

/// The typed link, if it is one to a file that is no torrent. A refusal never quotes it: a link can
/// hold a private key.
fn web_link(typed: &Path) -> Result<Option<String>, CliError> {
    let Some(text) = typed.to_str() else {
        return Ok(None);
    };
    if pasted::web_link(text) {
        return Ok(Some(text.to_owned()));
    }
    let start = text.trim_start().to_ascii_lowercase();
    let is_link = start.starts_with("http://") || start.starts_with("https://");
    if is_link && !pasted::torrent_link(text) {
        return Err(CliError::new(
            ErrorCode::Refused,
            "only complete https links without spaces are downloaded",
        ));
    }
    Ok(None)
}

fn preview_web(client: &mut Client, url: String) -> Result<WebPreview, CliError> {
    match ask(client, &Request::PreviewWeb { url }).map_err(older_worker)? {
        Response::WebPreview(found) => Ok(found),
        other => Err(unexpected(&other)),
    }
}

/// In the shape of a torrent with this one file.
fn as_listing(found: WebPreview) -> Preview {
    Preview {
        name: found.name.clone(),
        info_hash: String::new(),
        files: vec![PreviewFile {
            index: 0,
            path: vec![found.name],
            size: found.size,
            allowlisted: found.allowlisted,
        }],
    }
}

fn add_web(url: String, picks_files: bool, sha256: Option<String>) -> Result<Output, CliError> {
    let usage = |problem| CliError::new(ErrorCode::Usage, problem);
    if picks_files {
        return Err(usage("--files is only for torrents: a link is one file"));
    }
    let sha256 = sha256
        .map(|typed| {
            pasted::sha256(&typed).ok_or_else(|| usage("--sha256 takes 64 hex characters"))
        })
        .transpose()?;
    let mut client = connect()?;
    let found = preview_web(&mut client, url.clone())?;
    // The worker takes any file, for Magnet's sake, so the allowlist is enforced here.
    if !found.allowlisted {
        return Err(CliError::new(
            ErrorCode::Refused,
            format!(
                "{} is not on the allowlist; only Magnet can add it",
                printable(&found.name)
            ),
        ));
    }
    let request = Request::AddWeb {
        url,
        name: found.name,
        size: found.size,
        sha256,
    };
    match ask(&mut client, &request).map_err(older_worker)? {
        Response::Added { id } => Ok(Output::Added { id }),
        other => Err(unexpected(&other)),
    }
}

fn hash(id: String, file: usize) -> Result<Output, CliError> {
    let request = Request::HashHeld {
        id: id.clone(),
        file,
    };
    match ask(&mut connect()?, &request).map_err(older_worker)? {
        Response::Hash(sha256) => Ok(Output::Hash { id, file, sha256 }),
        other => Err(unexpected(&other)),
    }
}

fn load_config() -> Result<Config, CliError> {
    Config::load().map_err(|e| CliError::new(ErrorCode::Failed, e))
}

fn connect() -> Result<Client, CliError> {
    mmagnet::worker::connect(&load_config()?).map_err(unavailable)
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

fn add(typed: &Path, files: Option<Vec<usize>>) -> Result<Output, CliError> {
    let (source, origin, mut client) = read_source(typed)?;
    // The worker takes any file, for the TUI's sake, so the allowlist is enforced here. A magnet
    // link's file list has to arrive first.
    if let Some(files) = &files {
        check_selection(&preview(&mut client, source.clone())?, files)?;
    }
    let request = Request::Add {
        source,
        files,
        origin,
    };
    match ask(&mut client, &request)? {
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
                    "file {number} ({}) is not on the allowlist; only the TUI or Magnet can add it: \
                     mmagnet tui",
                    printable(&file.path.join("/"))
                ),
            ));
        }
    }
    Ok(())
}

fn list(client: &mut Client) -> Result<Vec<JobStatus>, CliError> {
    match ask(client, &Request::List)? {
        Response::Jobs(jobs) => Ok(jobs),
        other => Err(unexpected(&other)),
    }
}

fn status(id: Option<String>) -> Result<Output, CliError> {
    let jobs = list(&mut connect()?)?;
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

fn pause(id: String) -> Result<Output, CliError> {
    let request = Request::Pause { id: id.clone() };
    match ask(&mut connect()?, &request).map_err(older_worker)? {
        Response::Paused => Ok(Output::Paused { id }),
        other => Err(unexpected(&other)),
    }
}

fn resume(id: String) -> Result<Output, CliError> {
    let request = Request::Resume { id: id.clone() };
    match ask(&mut connect()?, &request).map_err(older_worker)? {
        Response::Resumed => Ok(Output::Resumed { id }),
        other => Err(unexpected(&other)),
    }
}

/// For requests that an older worker may not know: they are valid, so only such a worker calls them
/// invalid.
fn older_worker(error: CliError) -> CliError {
    if error.code != ErrorCode::Usage {
        return error;
    }
    CliError::new(
        ErrorCode::WorkerUnavailable,
        "the running worker is an older version that cannot do this; it has to restart first",
    )
}

/// Files that were left alone do not make it a failure: the job is gone.
fn delete(id: String, downloads: bool, torrent: bool) -> Result<Output, CliError> {
    let request = Request::Delete {
        id: id.clone(),
        downloads,
        torrent,
    };
    match ask(&mut connect()?, &request)? {
        Response::Deleted { trashed, problems } => Ok(Output::Deleted {
            id,
            trashed,
            problems,
        }),
        other => Err(unexpected(&other)),
    }
}

fn delete_file(id: String, file: usize) -> Result<Output, CliError> {
    let request = Request::DeleteHeld {
        id: id.clone(),
        file,
    };
    file_deleted(id, file, ask(&mut connect()?, &request))
}

fn file_deleted(
    id: String,
    file: usize,
    answer: Result<Response, CliError>,
) -> Result<Output, CliError> {
    match answer.map_err(older_worker)? {
        Response::Deleted { .. } => Ok(Output::FileDeleted { id, file }),
        other => Err(unexpected(&other)),
    }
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

/// Waits here and not in the worker, so a scan that takes long keeps nobody else waiting.
fn sweep() -> Result<Output, CliError> {
    let mut client = connect()?;
    let swept = match ask(&mut client, &Request::Sweep)? {
        Response::Swept(swept) => swept,
        other => return Err(unexpected(&other)),
    };
    loop {
        // Another client can clean a job away meanwhile; then there is nothing left to tell.
        let mut jobs = list(&mut client)?;
        jobs.retain(|status| swept.ids.contains(&status.job.id));
        if jobs.iter().all(|status| status.job.state.is_final()) {
            return Ok(Output::Swept {
                jobs,
                problems: swept.problems,
            });
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn config(action: Option<ConfigAction>) -> Result<Output, CliError> {
    // Loaded before a change too: then an invalid file is a failure, and what `save` calls a bad
    // value is the new one.
    let mut config = load_config()?;
    if let Some(ConfigAction::Set { key, value }) = action {
        config = save_setting(key, &value)?;
    }
    let file = Config::file().map_err(|e| CliError::new(ErrorCode::Failed, e))?;
    Ok(Output::Settings {
        upload_limit_kbps: config.upload_limit_kbps,
        max_active: config.max_active,
        download_limit_kbps: config.download_limit_kbps,
        keep_awake: config.keep_awake,
        vpn_adapter: config.vpn_adapter,
        file,
    })
}

fn save_setting(key: Setting, value: &str) -> Result<Config, CliError> {
    let change =
        change_of(key, value).map_err(|problem| CliError::new(ErrorCode::Usage, problem))?;
    in_use(change.save().map_err(save_failed)?)
}

/// What the typed value of `config set` changes, or why it is none for this key.
fn change_of(key: Setting, value: &str) -> Result<SettingsChange, String> {
    let number = || {
        let number = value.parse::<u32>().ok().filter(|&number| number > 0);
        number.ok_or_else(|| format!("{value:?} is not a whole number from 1"))
    };
    let mut change = SettingsChange::default();
    match key {
        Setting::UploadLimitKbps => change.upload_limit_kbps = Some(number()?),
        Setting::MaxActive => change.max_active = Some(number()?),
        Setting::DownloadLimitKbps => {
            let limit = (value != "none").then(number).transpose()?;
            change.download_limit_kbps = Some(limit);
        }
        Setting::KeepAwake => {
            change.keep_awake = Some(match value {
                "on" => true,
                "off" => false,
                _ => return Err(format!("keep_awake is on or off, not {value:?}")),
            });
        }
    }
    Ok(change)
}

/// The file was valid before, so a bad value is the new one.
fn save_failed(error: ConfigError) -> CliError {
    let code = match error {
        ConfigError::BadValue { .. } => ErrorCode::Usage,
        _ => ErrorCode::Failed,
    };
    CliError::new(code, error)
}

/// A value that a running worker does not use must not look like success.
fn in_use(saved: Saved) -> Result<Config, CliError> {
    match saved.worker {
        WorkerUpdate::Active | WorkerUpdate::NoWorker => Ok(saved.config),
        WorkerUpdate::NotTaken(problem) => Err(CliError::new(
            ErrorCode::WorkerUnavailable,
            printable(&format!(
                "saved, but the running worker did not take the new value: {problem}"
            )),
        )),
    }
}

#[cfg(windows)]
fn autostart(action: &AutostartAction) -> Result<Output, CliError> {
    use mmagnet::autostart;

    let enabled = match action {
        AutostartAction::Enable => autostart::enable().map(|()| true),
        AutostartAction::Disable => autostart::disable().map(|()| false),
        AutostartAction::Status => autostart::is_enabled(),
    };
    enabled
        .map(|enabled| Output::Autostart { enabled })
        .map_err(|e| CliError::new(ErrorCode::Failed, format!("autostart: {e}")))
}

#[cfg(windows)]
fn links(action: &LinksAction) -> Result<Output, CliError> {
    use mmagnet::links;

    let status = match action {
        LinksAction::Enable => links::enable(),
        LinksAction::Disable => links::disable(),
        LinksAction::Status => links::status(),
    };
    status
        .map(Output::Links)
        .map_err(|e| CliError::new(ErrorCode::Failed, format!("links: {e}")))
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU32, NonZeroUsize};

    use mmagnet::safety::allowlist::Allowlist;

    use super::*;

    #[test]
    fn a_value_that_the_worker_did_not_take_is_saved_but_exit_5() {
        let saved = Saved {
            config: Config {
                quarantine_dir: PathBuf::new(),
                output_dir: PathBuf::new(),
                state_dir: PathBuf::new(),
                allowlist: Allowlist::default(),
                upload_limit_kbps: NonZeroU32::MIN,
                max_active: NonZeroUsize::MIN,
                download_limit_kbps: None,
                keep_awake: true,
                vpn_adapter: None,
            },
            worker: WorkerUpdate::NotTaken("why".to_owned()),
        };
        let error = in_use(saved).expect_err("not taken");
        assert_eq!(error.code.exit_code(), 5);
        assert!(error.message.starts_with("saved"), "{}", error.message);
        assert!(error.message.ends_with("why"), "{}", error.message);
    }

    #[test]
    fn a_worker_that_does_not_know_a_request_is_exit_5() {
        let error = |kind| {
            older_worker(CliError::from(Failure {
                kind,
                message: "why".to_owned(),
            }))
        };
        let older = error(FailureKind::Invalid);
        assert_eq!(older.code.exit_code(), 5);
        assert!(older.message.contains("older version"), "{}", older.message);
        for (kind, exit) in [(FailureKind::NoSuchJob, 3), (FailureKind::Failed, 1)] {
            let other = error(kind);
            assert_eq!((other.code.exit_code(), &*other.message), (exit, "why"));
        }
    }

    #[test]
    fn delete_takes_one_file_without_the_options_for_the_whole_job() {
        let parse =
            |args: &[&str]| Cli::try_parse_from([&["mmagnet", "delete", "1"], args].concat());
        let command = parse(&["--file", "2"]).expect("parses").command;
        assert!(matches!(
            command,
            Some(Command::Delete { file: Some(2), .. })
        ));
        for other in ["--downloads", "--torrent"] {
            assert!(parse(&["--file", "2", other]).is_err(), "{other}");
        }
    }

    #[test]
    fn delete_of_a_file_tells_an_older_worker_apart() {
        let answer = |kind| {
            let failure = Failure {
                kind,
                message: "why".to_owned(),
            };
            file_deleted("1".to_owned(), 2, Err(failure.into()))
                .err()
                .expect("fails")
        };
        assert_eq!(answer(FailureKind::Invalid).code.exit_code(), 5);
        assert_eq!(answer(FailureKind::Refused).code.exit_code(), 4);
    }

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
