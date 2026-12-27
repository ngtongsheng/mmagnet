//! Decides which files of a finished download may leave quarantine, and moves those out.
//!
//! Every check fails closed: a file leaves only if all of them positively pass. The download must be
//! stopped first, so nothing writes to the files any more.

#[cfg(windows)]
pub mod defender;
mod file_type;
mod release;
pub mod scanner;

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::safety::allowlist::{Allowlist, FileClass, classify};
use crate::safety::paths::{Rejection, TorrentEntry, check_paths};
use file_type::{TypeCheckError, TypeChecker};
pub use release::{ReleaseError, release};
pub(crate) use release::{is_reparse_point, refuse_reparse_point};
use scanner::{ScanOutcome, Scanner};

/// A stopped download in quarantine.
#[derive(Debug, Clone, Copy)]
pub struct FinishedJob<'a> {
    /// The job's own quarantine folder. Entry paths are relative to it.
    pub dir: &'a Path,
    pub torrent_name: &'a str,
    /// The torrent's whole file list, in torrent order.
    pub entries: &'a [TorrentEntry],
}

impl<'a> FinishedJob<'a> {
    /// Where a file lies, under the rules of a release.
    pub(crate) fn held_path(&self, index: usize) -> io::Result<PathBuf> {
        let path = self
            .file_path(index)
            .map_err(|e| io::Error::other(e.to_string()))?;
        release::quarantined_file(self, path)
    }

    /// Checks the whole job again, because it may have been read back from disk.
    fn file_path(&self, index: usize) -> Result<&'a [String], JobError> {
        let safe = check_paths(self.torrent_name, self.entries).map_err(JobError::Unsafe)?;
        safe.entries()
            .get(index)
            .map(|entry| entry.path.as_slice())
            .ok_or(JobError::NoSuchFile(index))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobError {
    Unsafe(Rejection),
    NoSuchFile(usize),
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsafe(rejection) => rejection.fmt(f),
            Self::NoSuchFile(index) => write!(f, "the torrent has no file {index}"),
        }
    }
}

impl std::error::Error for JobError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HeldReason {
    NotAllowlisted,
    TypeMismatch,
    /// No scanner vouched for the file.
    Unscanned,
    Threat,
    /// Gone from quarantine: real-time antivirus may have removed it first.
    Missing,
    /// Passed every check but could not be marked or moved, for example because a folder on the way is a file.
    NotMoved,
}

impl HeldReason {
    /// Whether the user may move such a file out. A threat never leaves, and a missing file cannot.
    pub fn releasable(self) -> bool {
        match self {
            Self::Threat | Self::Missing => false,
            Self::NotAllowlisted | Self::TypeMismatch | Self::Unscanned | Self::NotMoved => true,
        }
    }
}

impl fmt::Display for HeldReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAllowlisted => "not-allowlisted",
            Self::TypeMismatch => "type-mismatch",
            Self::Unscanned => "unscanned",
            Self::Threat => "threat",
            Self::Missing => "missing",
            Self::NotMoved => "not-moved",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub reason: HeldReason,
    /// For the user. Mentions a failed scan even when another reason comes first.
    pub detail: String,
}

impl Held {
    fn new(reason: HeldReason, detail: impl Into<String>) -> Self {
        Self {
            reason,
            detail: detail.into(),
        }
    }

    /// Antivirus can remove or block a file at any moment, which shows up as an I/O error.
    fn from_io(error: &io::Error, source: &Path, otherwise: HeldReason) -> Self {
        // ERROR_VIRUS_INFECTED and ERROR_VIRUS_DELETED
        let reason = if cfg!(windows) && matches!(error.raw_os_error(), Some(225 | 226)) {
            HeldReason::Threat
        } else if matches!(source.try_exists(), Ok(false)) {
            HeldReason::Missing
        } else {
            otherwise
        };
        Self::new(reason, error.to_string())
    }
}

/// The checks a file goes through, in the order the gate runs them: scan, allowed type, content, move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GateStep {
    AllowedType,
    Content,
    Scan,
    /// Marked and moved out of quarantine.
    Move,
}

/// What the gate tells while it checks a file. A step that does not pass is only ever started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateEvent {
    Started(GateStep),
    Passed(GateStep),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Passed every check and now lives at this path.
    Clean(PathBuf),
    Held(Held),
}

pub struct Gate<S> {
    scanner: S,
    type_checker: TypeChecker,
    allowlist: Allowlist,
    output_dir: PathBuf,
}

impl<S: Scanner> Gate<S> {
    pub fn new(config: &Config, scanner: S) -> magika::Result<Self> {
        Ok(Self {
            scanner,
            type_checker: TypeChecker::new()?,
            allowlist: config.allowlist.clone(),
            output_dir: config.output_dir.clone(),
        })
    }

    /// Checks the files the user selected, and moves out those that pass. Verdicts are in the order
    /// of `selected`. Other files in the folder are fragments and are never touched. `report` is
    /// told about each step of each file.
    pub fn process(
        &mut self,
        job: &FinishedJob<'_>,
        selected: &[usize],
        mut report: impl FnMut(GateEvent),
    ) -> Result<Vec<Verdict>, JobError> {
        let paths = selected
            .iter()
            .map(|&index| job.file_path(index))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(paths
            .into_iter()
            .map(|path| {
                self.pass(job, path, &mut report)
                    .map_or_else(Verdict::Held, Verdict::Clean)
            })
            .collect())
    }

    fn pass(
        &mut self,
        job: &FinishedJob<'_>,
        path: &[String],
        report: &mut impl FnMut(GateEvent),
    ) -> Result<PathBuf, Held> {
        let source: PathBuf = job
            .dir
            .iter()
            .chain(path.iter().map(AsRef::as_ref))
            .collect();
        release::quarantined_file(job, path)
            .map_err(|e| Held::from_io(&e, &source, HeldReason::NotMoved))?;

        // Scan first and always: a file held for another reason can be released later, and the user
        // must not be offered one that holds a threat.
        report(GateEvent::Started(GateStep::Scan));
        let scan_failure = match self.scanner.scan(&source) {
            ScanOutcome::NoThreat => {
                report(GateEvent::Passed(GateStep::Scan));
                None
            }
            ScanOutcome::Threat(name) => return Err(Held::new(HeldReason::Threat, name)),
            ScanOutcome::Failed(problem) => Some(problem),
        };
        let content = self.check_content(&source, path, report);
        match (content, scan_failure) {
            (Ok(()), None) => {}
            (Ok(()), Some(problem)) => {
                let missing = matches!(source.try_exists(), Ok(false));
                let reason = if missing {
                    HeldReason::Missing
                } else {
                    HeldReason::Unscanned
                };
                return Err(Held::new(reason, problem));
            }
            (Err(held), None) => return Err(held),
            (Err(held), Some(problem)) => {
                let detail = format!("{}; also not scanned: {problem}", held.detail);
                return Err(Held::new(held.reason, detail));
            }
        }
        report(GateEvent::Started(GateStep::Move));
        let moved = release::move_out(job, path, &self.output_dir)
            .map_err(|e| Held::from_io(&e, &source, HeldReason::NotMoved))?;
        report(GateEvent::Passed(GateStep::Move));
        Ok(moved)
    }

    fn check_content(
        &mut self,
        source: &Path,
        path: &[String],
        report: &mut impl FnMut(GateEvent),
    ) -> Result<(), Held> {
        let name = path.last().map_or("", String::as_str);
        report(GateEvent::Started(GateStep::AllowedType));
        match classify(name, &self.allowlist) {
            FileClass::Allowlisted => {}
            FileClass::NotAllowlisted => {
                let detail = "extension is not on the allowlist";
                return Err(Held::new(HeldReason::NotAllowlisted, detail));
            }
            FileClass::Disguised => {
                let detail = "extension is not on the allowlist, and the name poses as one that is";
                return Err(Held::new(HeldReason::NotAllowlisted, detail));
            }
        }
        report(GateEvent::Passed(GateStep::AllowedType));
        let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
        report(GateEvent::Started(GateStep::Content));
        self.type_checker
            .check(source, extension)
            .map_err(|e| match e {
                TypeCheckError::Mismatch(detail) => Held::new(HeldReason::TypeMismatch, detail),
                TypeCheckError::Unreadable(e) => {
                    Held::from_io(&e, source, HeldReason::TypeMismatch)
                }
            })?;
        report(GateEvent::Passed(GateStep::Content));
        Ok(())
    }
}

#[cfg(test)]
mod tests;
