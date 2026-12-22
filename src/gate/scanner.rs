//! The antivirus interface of the gate.

use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanOutcome {
    /// The scanner positively reported that it scanned the file and found nothing.
    NoThreat,
    /// Holds the scanner's name for the threat.
    Threat(String),
    /// Anything else: scanner missing, error, timeout, skipped file or unknown output.
    Failed(String),
}

pub trait Scanner {
    /// `file` is an absolute path to a regular file.
    fn scan(&self, file: &Path) -> ScanOutcome;
}
