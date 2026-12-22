//! The antivirus interface of the gate.

use std::cell::Cell;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

const RETRY_INTERVAL: Duration = Duration::from_secs(5);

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

/// Repeats failed scans, because antivirus may not be ready right after logon. A threat is final.
pub struct Patient<S> {
    scanner: S,
    /// For all files together, so a scanner that never works delays a job only once.
    patience: Duration,
    failing_since: Cell<Option<Instant>>,
}

impl<S> Patient<S> {
    pub fn new(scanner: S, patience: Duration) -> Self {
        Self {
            scanner,
            patience,
            failing_since: Cell::new(None),
        }
    }
}

impl<S: Scanner> Scanner for Patient<S> {
    fn scan(&self, file: &Path) -> ScanOutcome {
        loop {
            let started = Instant::now();
            let outcome = self.scanner.scan(file);
            if !matches!(outcome, ScanOutcome::Failed(_)) {
                return outcome;
            }
            let failing_since = self.failing_since.get().unwrap_or(started);
            self.failing_since.set(Some(failing_since));
            let left = self.patience.saturating_sub(failing_since.elapsed());
            if left.is_zero() || matches!(file.try_exists(), Ok(false)) {
                return outcome;
            }
            thread::sleep(left.min(RETRY_INTERVAL));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives these outcomes in turn and counts the scans.
    struct Scripted(Vec<ScanOutcome>, Cell<usize>);

    impl Scanner for Scripted {
        fn scan(&self, _file: &Path) -> ScanOutcome {
            let scans = self.1.get();
            self.1.set(scans + 1);
            self.0[scans].clone()
        }
    }

    #[test]
    fn only_failed_scans_are_repeated_and_only_for_a_while() {
        let failed = || ScanOutcome::Failed("not ready".to_owned());
        let threat = || ScanOutcome::Threat("Fake".to_owned());
        let patience = Duration::from_millis(30);
        let file = tempfile::NamedTempFile::new().expect("temp file");
        let cases = [
            (vec![failed(), ScanOutcome::NoThreat], patience, 2),
            (vec![failed(), threat()], patience, 2),
            (vec![threat(), ScanOutcome::NoThreat], patience, 1),
            (vec![failed(), ScanOutcome::NoThreat], Duration::ZERO, 1),
        ];
        for (outcomes, patience, scans) in cases {
            let expected = outcomes[scans - 1].clone();
            let scanner = Patient::new(Scripted(outcomes, Cell::new(0)), patience);
            assert_eq!(scanner.scan(file.path()), expected);
            assert_eq!(scanner.scanner.1.get(), scans);
        }

        // The second file does not get the time that the first one used up.
        let scanner = Patient::new(Scripted(vec![failed(); 3], Cell::new(0)), patience);
        assert_eq!(scanner.scan(file.path()), failed());
        assert_eq!(scanner.scan(file.path()), failed());
        assert_eq!(scanner.scanner.1.get(), 3);
    }

    #[test]
    fn a_file_that_is_gone_is_not_waited_for() {
        let failed = ScanOutcome::Failed("no such file".to_owned());
        let scanner = Scripted(vec![failed.clone()], Cell::new(0));
        let scanner = Patient::new(scanner, Duration::from_secs(60));
        assert_eq!(scanner.scan(Path::new("absent.mkv")), failed);
    }
}
