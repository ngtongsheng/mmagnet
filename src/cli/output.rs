//! What a command prints: text for people, or one JSON document.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mmagnet::junk;
use mmagnet::settings::AdapterChoice;
use mmagnet::text::{printable, size};
use mmagnet::worker::ipc::{JobStatus, LeakReport, LeakVerdict, NetworkState, Preview, Sighting};
use mmagnet::worker::queue::{FileState, JobFile, JobState};
use serde::Serialize;
use serde_json::{Value, json};

use super::{CliError, ErrorCode};

/// The VPN lock as `vpn`, `vpn lock` and `vpn unlock` report it.
#[derive(Serialize)]
pub struct VpnReport {
    pub vpn_adapter: Option<String>,
    /// None without a running worker.
    pub state: Option<NetworkState>,
    pub note: Option<String>,
}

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
    Paused {
        id: String,
    },
    Resumed {
        id: String,
    },
    Deleted {
        id: String,
        trashed: Vec<PathBuf>,
        problems: Vec<String>,
    },
    FileDeleted {
        id: String,
        file: usize,
    },
    Cleaned {
        ids: Vec<String>,
    },
    Hash {
        id: String,
        file: usize,
        sha256: String,
    },
    Swept {
        jobs: Vec<JobStatus>,
        problems: Vec<String>,
    },
    Settings {
        upload_limit_kbps: NonZeroU32,
        max_active: NonZeroUsize,
        download_limit_kbps: Option<NonZeroU32>,
        keep_awake: bool,
        vpn_adapter: Option<String>,
        file: PathBuf,
    },
    Vpn(VpnReport),
    Adapters(Vec<AdapterChoice>),
    LeakCheck(LeakReport),
    #[cfg(windows)]
    Autostart {
        enabled: bool,
    },
    #[cfg(windows)]
    Links(mmagnet::links::Status),
}

impl Output {
    /// A leak check succeeds only if the lock hides the normal address.
    fn exit_code(&self) -> ExitCode {
        match self {
            Self::LeakCheck(report) if report.verdict != LeakVerdict::Hidden => {
                ExitCode::from(ErrorCode::Failed.exit_code())
            }
            _ => ExitCode::SUCCESS,
        }
    }
}

pub fn finish(result: Result<Output, CliError>, json: bool) -> ExitCode {
    let result = result.and_then(|output| {
        if !json {
            return Ok((human(&output), output.exit_code()));
        }
        let document = document(&output).map_err(|e| CliError::new(ErrorCode::Failed, e))?;
        Ok((format!("{document}\n"), output.exit_code()))
    });
    match result {
        Ok((text, code)) => print(&text, code),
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
        Output::Preview(preview) => files_document(preview)?,
        Output::Added { id } => json!({ "id": id }),
        Output::Jobs { jobs, .. } => json!({ "jobs": serde_json::to_value(jobs)? }),
        Output::Cancelled { id } => json!({ "cancelled": id }),
        Output::Paused { id } => json!({ "paused": id }),
        Output::Resumed { id } => json!({ "resumed": id }),
        Output::Deleted {
            id,
            trashed,
            problems,
        } => json!({ "deleted": id, "trashed": trashed, "problems": problems }),
        Output::FileDeleted { id, file } => json!({ "deleted": id, "file": file }),
        Output::Cleaned { ids } => json!({ "cleaned": ids }),
        Output::Hash { id, file, sha256 } => json!({ "id": id, "file": file, "sha256": sha256 }),
        Output::Swept { jobs, problems } => {
            json!({ "jobs": serde_json::to_value(jobs)?, "problems": problems })
        }
        Output::Settings {
            upload_limit_kbps,
            max_active,
            download_limit_kbps,
            keep_awake,
            vpn_adapter,
            file,
        } => json!({
            "upload_limit_kbps": upload_limit_kbps,
            "max_active": max_active,
            "download_limit_kbps": download_limit_kbps,
            "keep_awake": keep_awake,
            "vpn_adapter": vpn_adapter,
            "file": file,
        }),
        Output::Vpn(report) => serde_json::to_value(report)?,
        Output::Adapters(adapters) => {
            let adapters: Vec<_> = adapters
                .iter()
                .map(|a| json!({ "name": a.name, "connected": a.connected }))
                .collect();
            json!({ "adapters": adapters })
        }
        Output::LeakCheck(report) => serde_json::to_value(report)?,
        #[cfg(windows)]
        Output::Autostart { enabled } => json!({ "enabled": enabled }),
        #[cfg(windows)]
        Output::Links(status) => serde_json::to_value(status)?,
    })
}

/// The preview as the worker gives it, and for each file why it is likely junk, or null.
fn files_document(preview: &Preview) -> serde_json::Result<Value> {
    let mut document = serde_json::to_value(preview)?;
    if let Some(files) = document["files"].as_array_mut() {
        for (file, reason) in files.iter_mut().zip(junk::reasons(&preview.files)) {
            file["junk"] = json!(reason);
        }
    }
    Ok(document)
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
        Output::Paused { id } => format!("paused job {}\n", printable(id)),
        Output::Resumed { id } => format!("resumed job {}\n", printable(id)),
        Output::Deleted {
            id,
            trashed,
            problems,
        } => deletion(id, trashed, problems),
        Output::FileDeleted { id, file } => {
            format!("deleted file {file} of job {}\n", printable(id))
        }
        Output::Cleaned { ids } if ids.is_empty() => "nothing to clean\n".to_owned(),
        Output::Cleaned { ids } => format!("cleaned: {}\n", ids.join(", ")),
        Output::Hash { sha256, .. } => format!("{}\n", printable(sha256)),
        Output::Swept { jobs, problems } => summary(jobs, problems),
        Output::Settings {
            upload_limit_kbps,
            max_active,
            download_limit_kbps,
            keep_awake,
            file,
            ..
        } => settings(
            *upload_limit_kbps,
            *max_active,
            *download_limit_kbps,
            *keep_awake,
            file,
        ),
        Output::Vpn(report) => vpn(report),
        Output::Adapters(adapters) => adapter_list(adapters),
        Output::LeakCheck(report) => leak_check(report),
        #[cfg(windows)]
        Output::Autostart { enabled: true } => "autostart is enabled\n".to_owned(),
        #[cfg(windows)]
        Output::Autostart { enabled: false } => "autostart is disabled\n".to_owned(),
        #[cfg(windows)]
        Output::Links(status) => links(status),
    }
}

// Writing to a `String` cannot fail, so the results of `write!` below carry nothing.

fn listing(preview: &Preview) -> String {
    let mut text = format!("{}\n", printable(&preview.name));
    for (file, junk) in preview.files.iter().zip(junk::reasons(&preview.files)) {
        let junk = junk.map_or_else(String::new, |reason| {
            format!("  [likely junk, {}]", reason.words())
        });
        let held = if file.allowlisted {
            ""
        } else {
            "  [not on the allowlist, TUI or Magnet only]"
        };
        let _ = writeln!(
            text,
            "{:>4}  {:>10}  {}{junk}{held}",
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

fn settings(
    upload_limit_kbps: NonZeroU32,
    max_active: NonZeroUsize,
    download_limit_kbps: Option<NonZeroU32>,
    keep_awake: bool,
    file: &Path,
) -> String {
    let file = printable(&file.display().to_string());
    let download =
        download_limit_kbps.map_or_else(|| "none".to_owned(), |limit| format!("{limit} KiB/s"));
    let awake = if keep_awake { "on" } else { "off" };
    format!(
        "upload_limit_kbps: {upload_limit_kbps} KiB/s\nmax_active: {max_active}\n\
         download_limit_kbps: {download}\nkeep_awake: {awake}\nfile: {file}\n"
    )
}

fn vpn(report: &VpnReport) -> String {
    let lock = report.vpn_adapter.as_deref().map_or_else(
        || "off".to_owned(),
        |name| format!("\"{}\"", printable(name)),
    );
    let state = match &report.state {
        None => "no worker runs; the next one starts with this setting".to_owned(),
        Some(NetworkState::Open) => "open: downloads use the normal connection".to_owned(),
        Some(NetworkState::Locked { dns: true }) => {
            "locked: all traffic uses the adapter".to_owned()
        }
        Some(NetworkState::Locked { dns: false }) => {
            "locked: all traffic uses the adapter, but it has no DNS server, so no name resolves"
                .to_owned()
        }
        Some(NetworkState::Held { reason }) => {
            format!(
                "held: nothing goes out and all jobs wait: {}",
                printable(reason)
            )
        }
    };
    let mut text = format!("VPN lock: {lock}\nstate: {state}\n");
    if let Some(note) = &report.note {
        let _ = writeln!(text, "note: {}", printable(note));
    }
    text
}

#[cfg(windows)]
fn links(status: &mmagnet::links::Status) -> String {
    use mmagnet::links::Registration;

    let owner = |registration| match registration {
        Registration::Ours => "ours",
        Registration::Other => "other",
        Registration::None => "none",
    };
    let state = if status.enabled {
        "enabled"
    } else {
        "disabled"
    };
    let mut text = format!(
        "links are {state}\nmagnet: {}\n.torrent: {}\n",
        owner(status.magnet),
        owner(status.torrent)
    );
    for note in &status.notes {
        let _ = writeln!(text, "note: {}", printable(note));
    }
    text
}

fn adapter_list(adapters: &[AdapterChoice]) -> String {
    if adapters.is_empty() {
        return "no network adapters\n".to_owned();
    }
    let mut text = String::new();
    for adapter in adapters {
        let state = if adapter.connected {
            "connected"
        } else {
            "not connected"
        };
        let _ = writeln!(text, "{state:<13}  {}", printable(&adapter.name));
    }
    text
}

fn leak_check(report: &LeakReport) -> String {
    let seen = |sighting: &Sighting| match sighting {
        Sighting::Seen(address) => address.to_string(),
        Sighting::Unknown(reason) => format!("unknown ({})", printable(reason)),
    };
    let mut text = format!("asked: {}\n", printable(&report.service));
    if let Some(locked) = &report.locked {
        let adapter = report.vpn_adapter.as_deref().map_or_else(
            || "the VPN lock".to_owned(),
            |name| format!("the VPN adapter \"{}\"", printable(name)),
        );
        let _ = writeln!(text, "address through {adapter}: {}", seen(locked));
    }
    let verdict = match report.verdict {
        LeakVerdict::Hidden => "hidden: through the lock, outsiders see another address",
        LeakVerdict::Exposed => "exposed: both addresses are the same, so the lock hides nothing",
        LeakVerdict::Unknown => {
            "unknown: the lock works, but there is no normal address to compare with"
        }
        LeakVerdict::NoConnection => "no connection: nothing came through the lock",
        LeakVerdict::Off => "off: there is no VPN lock, outsiders see the normal address",
    };
    let _ = writeln!(
        text,
        "address over the normal connection: {}\nverdict: {verdict}",
        seen(&report.normal)
    );
    text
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
    // A paused job has no state of its own: it is a queued one that is not started.
    let state = if job.state == JobState::Queued && job.paused.is_some() {
        "paused".to_owned()
    } else {
        job.state.to_string()
    };
    let mut text = format!("{}  {state}", job.id);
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
    if let Some(reason) = &status.waiting {
        let _ = writeln!(text, "  waiting: {}", printable(reason));
    }
    if with_files {
        for file in &job.files {
            let _ = writeln!(text, "{}", file_line(file));
        }
        let releasable = |file: &JobFile| matches!(&file.state, FileState::Held { reason, .. } if reason.releasable());
        if job.files.iter().any(releasable) {
            text.push_str("Held files can be released only in Magnet or the TUI: mmagnet tui\n");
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
    use mmagnet::gate::HeldReason;
    use mmagnet::worker::ipc::Progress;
    use mmagnet::worker::queue::{Job, PauseReason};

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
    fn a_leak_check_names_both_addresses_and_succeeds_only_when_hidden() {
        let address = |text: &str| Sighting::Seen(text.parse().expect("address"));
        let report = |verdict| {
            Output::LeakCheck(LeakReport {
                service: "api.ipify.org".to_owned(),
                vpn_adapter: Some("My VPN".to_owned()),
                locked: Some(address("192.0.2.1")),
                normal: Sighting::Unknown("no reply".to_owned()),
                verdict,
            })
        };
        let hidden = report(LeakVerdict::Hidden);
        assert_eq!(hidden.exit_code(), ExitCode::SUCCESS);
        assert_eq!(
            human(&hidden),
            "asked: api.ipify.org\naddress through the VPN adapter \"My VPN\": 192.0.2.1\n\
             address over the normal connection: unknown (no reply)\n\
             verdict: hidden: through the lock, outsiders see another address\n"
        );
        assert_eq!(
            document(&hidden).expect("json"),
            json!({
                "service": "api.ipify.org",
                "vpn_adapter": "My VPN",
                "locked": { "seen": "192.0.2.1" },
                "normal": { "unknown": "no reply" },
                "verdict": "hidden",
            })
        );
        for verdict in [
            LeakVerdict::Exposed,
            LeakVerdict::Unknown,
            LeakVerdict::NoConnection,
            LeakVerdict::Off,
        ] {
            assert_eq!(
                report(verdict).exit_code(),
                ExitCode::from(1),
                "{verdict:?}"
            );
        }
    }

    #[test]
    fn a_held_lock_is_shown_with_its_reason() {
        let held = Output::Vpn(VpnReport {
            vpn_adapter: Some(HOSTILE.to_owned()),
            state: Some(NetworkState::Held {
                reason: "away".to_owned(),
            }),
            note: None,
        });
        assert_eq!(
            human(&held),
            format!(
                "VPN lock: \"{HARMLESS}\"\nstate: held: nothing goes out and all jobs wait: away\n"
            )
        );
        assert_eq!(
            document(&held).expect("json"),
            json!({ "vpn_adapter": HOSTILE, "state": { "held": { "reason": "away" } }, "note": null })
        );
    }

    #[test]
    fn a_job_that_does_not_move_says_why() {
        let progress = Progress {
            done_bytes: 1,
            total_bytes: 4,
            bytes_per_second: 0,
            upload_bytes_per_second: 0,
        };
        for (state, paused, progress, head, json_state, json_paused) in [
            (
                JobState::Queued,
                Some(PauseReason::User),
                None,
                "1  paused  ",
                "queued",
                json!("user"),
            ),
            (
                JobState::Queued,
                Some(PauseReason::DiskFull),
                None,
                "1  paused  ",
                "queued",
                json!("disk-full"),
            ),
            (
                JobState::Downloading,
                None,
                Some(progress),
                "1  downloading  25%  down 0 B/s  up 0 B/s  ",
                "downloading",
                Value::Null,
            ),
        ] {
            let status = JobStatus {
                job: Job {
                    id: "1".to_owned(),
                    name: Some(HOSTILE.to_owned()),
                    info_hash: String::new(),
                    magnet: None,
                    origin: None,
                    requested: None,
                    imported: false,
                    web: None,
                    state,
                    paused,
                    detail: None,
                    files: Vec::new(),
                    reached: None,
                },
                progress,
                waiting: Some(HOSTILE.to_owned()),
                cause: None,
                peers: None,
                check: None,
            };
            let output = Output::Jobs {
                jobs: vec![status],
                with_files: false,
            };
            assert_eq!(
                human(&output),
                format!("{head}{HARMLESS}\n  waiting: {HARMLESS}\n")
            );
            let document = document(&output).expect("json");
            let status = &document["jobs"][0];
            assert_eq!(status["job"]["state"], json_state);
            assert_eq!(status["job"]["paused"], json_paused);
            assert_eq!(status["waiting"], HOSTILE);
        }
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
                web: None,
                state: JobState::Held,
                paused: None,
                detail: Some(HOSTILE.to_owned()),
                files: vec![held(HeldReason::TypeMismatch)],
                reached: None,
            },
            progress: None,
            waiting: None,
            cause: None,
            peers: None,
            check: None,
        };
        assert_eq!(
            job(&status, true),
            format!(
                "1  held  {HARMLESS}\n  {HARMLESS}\n   0  held (type-mismatch)  {HARMLESS}: \
                 {HARMLESS}\nHeld files can be released only in Magnet or the TUI: mmagnet tui\n"
            )
        );
    }
}
