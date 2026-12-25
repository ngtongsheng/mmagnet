//! Which files of a torrent a job downloads, and changing that while it is queued or downloading.

use std::time::{Duration, Instant};

use super::ipc::{Failure, FailureKind, Response};
use super::queue::{FileState, Job, JobFile, JobState};
use super::torrent::Metadata;
use super::{Worker, invalid, lock};
use crate::gate::scanner::Scanner;
use crate::safety::allowlist::{Allowlist, default_selection};
use crate::safety::paths::{EntryKind, SafeEntries, check_paths};

/// How long a change waits for a download that is just starting. Checking files that are already on
/// disk can take much longer.
const READY_TIMEOUT: Duration = Duration::from_secs(3);
const RETRY_INTERVAL: Duration = Duration::from_millis(100);

impl<S: Scanner + 'static> Worker<S> {
    pub(super) fn files(&self, id: &str) -> Result<Response, Failure> {
        let job = lock(&self.queue).get(id)?.clone();
        refuse_web(&job)?;
        let metadata = self.known_metadata(id)?;
        let picked = self.picked(&job, &metadata)?;
        let preview = self.describe(metadata)?;
        Ok(Response::Files { preview, picked })
    }

    /// Either the whole change is in effect and saved, or nothing has changed and the error says why.
    pub(super) async fn select(&self, id: &str, mut files: Vec<usize>) -> Result<(), Failure> {
        if files.is_empty() {
            return Err(invalid("no files picked"));
        }
        files.sort_unstable();
        files.dedup();
        let deadline = Instant::now() + READY_TIMEOUT;
        loop {
            {
                let _locked = self.selection.lock().await;
                if self.select_locked(id, &files).await? {
                    return Ok(());
                }
            }
            if Instant::now() >= deadline {
                return Err(failed(format!(
                    "job {id} is still getting ready and was not changed, try again in a moment"
                )));
            }
            tokio::time::sleep(RETRY_INTERVAL).await;
        }
    }

    /// The caller holds the `selection` lock. `false` means that nothing has changed because the job
    /// is about to change its state.
    pub(super) async fn select_locked(&self, id: &str, files: &[usize]) -> Result<bool, Failure> {
        let job = lock(&self.queue).get(id)?.clone();
        if job.imported {
            return Err(failed(format!(
                "job {id} was downloaded by another install, its files cannot be changed"
            )));
        }
        refuse_web(&job)?;
        if !matches!(job.state, JobState::Queued | JobState::Downloading) {
            return Err(failed(format!(
                "job {id} is {}, its files can only be changed while it is queued or downloading",
                job.state
            )));
        }
        let metadata = self.known_metadata(id)?;
        let safe = check_paths(&metadata.name, &metadata.entries)
            .map_err(|rejection| Failure::new(FailureKind::Refused, rejection))?;
        let new = job_files(files, safe, &metadata.sizes).map_err(invalid)?;
        let old = self.picked(&job, &metadata)?;

        let downloading = job.state == JobState::Downloading;
        let on_disk = if downloading {
            let Some(progress) = self
                .torrents
                .file_progress(&job.info_hash)
                .map_err(|e| failed(format!("{e:#}")))?
            else {
                return Ok(false);
            };
            Some(progress)
        } else {
            None
        };
        if new.iter().any(|file| !old.contains(&file.index)) {
            // Files on disk have holes, so what a download still misses is not taken from the free
            // space yet. How much a queued job misses is unknown: count only what is added.
            let missing = new.iter().map(|file| match &on_disk {
                Some(progress) => {
                    let done = progress.get(file.index).copied().unwrap_or(0);
                    file.size.saturating_sub(done)
                }
                None if old.contains(&file.index) => 0,
                None => file.size,
            });
            self.check_space(missing)
                .map_err(|e| failed(format!("{e:#}")))?;
        }

        if downloading {
            self.torrents
                .select(&job.info_hash, files)
                .await
                .map_err(|e| failed(format!("the download did not take the change: {e:#}")))?;
        }
        let saved = {
            let mut queue = lock(&self.queue);
            if queue.get(id)?.state != job.state {
                // Started, cancelled or failed meanwhile. A download that ended needs no undoing.
                return Ok(false);
            }
            queue.change(id, |job| {
                job.requested = Some(files.to_vec());
                job.files = new;
            })
        };
        if let Err(e) = saved {
            if downloading {
                self.torrents
                    .select(&job.info_hash, &old)
                    .await
                    .map_err(|undo| {
                        failed(format!("{e}; the download kept the change: {undo:#}"))
                    })?;
            }
            return Err(e.into());
        }
        Ok(true)
    }

    fn known_metadata(&self, id: &str) -> Result<Metadata, Failure> {
        let torrent = self
            .saved_torrent(id)
            .map_err(|e| failed(e.detail))?
            .ok_or_else(|| failed(format!("the file list of job {id} is not known yet")))?;
        Ok(Metadata::parse(torrent)?)
    }

    /// The current choice. A queued job makes its choice anew when it starts.
    fn picked(&self, job: &Job, metadata: &Metadata) -> Result<Vec<usize>, Failure> {
        if job.state != JobState::Queued && !job.files.is_empty() {
            return Ok(job.files.iter().map(|file| file.index).collect());
        }
        let safe = check_paths(&metadata.name, &metadata.entries)
            .map_err(|rejection| Failure::new(FailureKind::Refused, rejection))?;
        Ok(wanted(job.requested.clone(), safe, &self.config.allowlist))
    }
}

fn refuse_web(job: &Job) -> Result<(), Failure> {
    if job.web.is_none() {
        return Ok(());
    }
    Err(failed(format!(
        "job {} is a web download and has only one file",
        job.id
    )))
}

/// Positions of the files to download, in ascending order.
pub(super) fn wanted(
    requested: Option<Vec<usize>>,
    safe: SafeEntries<'_>,
    allowlist: &Allowlist,
) -> Vec<usize> {
    let Some(mut files) = requested else {
        return default_selection(safe, allowlist);
    };
    files.sort_unstable();
    files.dedup();
    files
}

/// Fails if a position is not that of a regular file. `sizes` has the same order as the entries.
pub(super) fn job_files(
    positions: &[usize],
    safe: SafeEntries<'_>,
    sizes: &[u64],
) -> Result<Vec<JobFile>, String> {
    positions
        .iter()
        .map(|&index| {
            let entry = safe
                .entries()
                .get(index)
                .filter(|entry| entry.kind == EntryKind::File)
                .ok_or_else(|| format!("the torrent has no file {index}"))?;
            Ok(JobFile {
                index,
                path: entry.path.clone(),
                size: sizes[index],
                state: FileState::Pending,
            })
        })
        .collect()
}

fn failed(problem: impl ToString) -> Failure {
    Failure::new(FailureKind::Failed, problem)
}
