//! Pausing a job, on request or for a full disk, and putting it back in line.

use std::sync::Arc;

use super::ipc::{Failure, FailureKind};
use super::queue::{Job, JobState, PauseReason, Queue};
use super::{Ending, Transfer, Worker, lock};
use crate::gate::scanner::Scanner;

impl<S: Scanner + 'static> Worker<S> {
    /// Returns once the transfer has ended and the job is saved as paused. Its data stays.
    pub(super) async fn pause(&self, id: &str) -> Result<(), Failure> {
        let stopping = {
            // Both locks, so the transfer that is stopped is not one that a resume has just started.
            let transfers = lock(&self.transfers);
            let mut queue = lock(&self.queue);
            if unfinished(&queue, id, "paused")?.paused.is_none() {
                queue.change(id, |job| job.paused = Some(PauseReason::User))?;
            }
            transfers.get(id).map(Transfer::stop)
        };
        if let Some(stopping) = stopping {
            self.transfer_gone(id, &stopping).await;
        }
        let queue = lock(&self.queue);
        match queue.get(id)?.state {
            JobState::Checking | JobState::Done | JobState::Held => Err(Failure::new(
                FailureKind::Failed,
                format!("job {id} is already complete and was not paused"),
            )),
            _ => unfinished(&queue, id, "paused").map(|_| ()),
        }
    }

    /// A full disk is no reason to give up the data: the job waits until the user resumes it.
    /// False if the download failed for another reason, or the pause could not be saved.
    pub(super) fn pause_if_disk_full<T>(&self, id: &str, result: &Result<T, Ending>) -> bool {
        matches!(result, Err(ending) if is_disk_full(&ending.detail))
            && self.advance(id, |job| job.paused = Some(PauseReason::DiskFull))
    }

    /// If the transfer is still ending, it starts the job again itself once it is gone.
    pub(super) fn resume_job(self: &Arc<Self>, id: &str) -> Result<(), Failure> {
        {
            let mut queue = lock(&self.queue);
            if unfinished(&queue, id, "resumed")?.paused.is_none() {
                return Ok(());
            }
            queue.change(id, |job| job.paused = None)?;
        }
        self.start_transfers();
        Ok(())
    }
}

/// The job, unless it is being checked or has ended.
fn unfinished<'a>(queue: &'a Queue, id: &str, wanted: &str) -> Result<&'a Job, Failure> {
    let job = queue.get(id)?;
    match job.state {
        JobState::Queued | JobState::Fetching | JobState::Downloading => Ok(job),
        state => Err(Failure::new(
            FailureKind::Failed,
            format!("job {id} is {state} and cannot be {wanted}"),
        )),
    }
}

/// By the system's error number, because Windows explains it in the user's language.
pub(super) fn is_disk_full(error: &str) -> bool {
    // Windows and Linux.
    ["(os error 112)", "(os error 28)"]
        .iter()
        .any(|code| error.contains(code))
}

#[cfg(test)]
mod tests {
    use super::is_disk_full;

    #[test]
    fn a_full_disk_is_known_by_the_cause_at_the_end_of_the_error() {
        let error = |cause: &str| format!("error writing chunk\n\nCaused by:\n    {cause}");
        assert!(is_disk_full(&error("Kein Platz. (os error 112)")));
        assert!(is_disk_full(&error(
            "No space left on device (os error 28)"
        )));
        assert!(!is_disk_full(&error("Access is denied. (os error 5)")));
        assert!(!is_disk_full(&error("piece 112 is bad (os error 1128)")));
    }
}
