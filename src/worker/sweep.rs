//! Takes in the downloads that another install left ready in the quarantine, and gives files whose
//! scan failed another try.

use std::fs;
use std::io;
use std::sync::Arc;

use super::ipc::{Failure, FailureKind, Swept};
use super::queue::{FileState, Job, JobFile, JobState};
use super::{Worker, lock};
use crate::gate::HeldReason;
use crate::gate::scanner::Scanner;
use crate::handoff::{self, Handoff, HandoffError};

fn is_unscanned(file: &JobFile) -> bool {
    matches!(
        file.state,
        FileState::Held {
            reason: HeldReason::Unscanned,
            ..
        }
    )
}

impl<S: Scanner + 'static> Worker<S> {
    /// Returns once the jobs are in the queue. The gate then goes through them one after another,
    /// because each scan reads the disk at full speed.
    pub(super) async fn sweep(self: &Arc<Self>) -> Result<Swept, Failure> {
        let _exclusive = self.user_changes.lock().await;
        let worker = self.clone();
        let (new, swept) = tokio::task::spawn_blocking(move || worker.collect())
            .await
            .map_err(|e| Failure::new(FailureKind::Failed, e))?;
        let worker = self.clone();
        tokio::spawn(async move {
            for id in new {
                worker.clone().check(id).await;
            }
        });
        Ok(swept)
    }

    /// The ids whose check must be started, and the answer for the client.
    fn collect(&self) -> (Vec<String>, Swept) {
        let mut problems = Vec::new();
        let mut new = self.reopen_unscanned(&mut problems);
        let mut ids = Vec::new();
        for (id, state) in self.import_ready(&mut problems) {
            if state == JobState::Checking {
                new.push(id);
            } else {
                ids.push(id);
            }
        }
        // Includes jobs that an earlier sweep, or one before a crash, is still busy with.
        let queue = lock(&self.queue);
        let checking = queue
            .jobs()
            .iter()
            .filter(|j| j.state == JobState::Checking);
        ids.extend(checking.map(|job| job.id.clone()));
        (new, Swept { ids, problems })
    }

    fn reopen_unscanned(&self, problems: &mut Vec<String>) -> Vec<String> {
        let mut queue = lock(&self.queue);
        let mut ids: Vec<String> = queue
            .jobs()
            .iter()
            .filter(|job| job.state == JobState::Held && job.files.iter().any(is_unscanned))
            .map(|job| job.id.clone())
            .collect();
        ids.retain(|id| {
            self.remember_held(id);
            let reopened = queue.change(id, |job| {
                job.state = JobState::Checking;
                job.detail = None;
                for file in job.files.iter_mut().filter(|file| is_unscanned(file)) {
                    file.state = FileState::Pending;
                }
            });
            reopened
                .inspect_err(|e| problems.push(format!("job {id}: {e}")))
                .is_ok()
        });
        ids
    }

    /// A job is in the saved queue before its check starts, and stays there until its folder is
    /// gone. So no crash can lose one or bring one in twice.
    fn import_ready(&self, problems: &mut Vec<String>) -> Vec<(String, JobState)> {
        let folders = match fs::read_dir(&self.config.quarantine_dir) {
            Ok(folders) => folders,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Vec::new(),
            Err(e) => {
                problems.push(format!("cannot list the quarantine: {e}"));
                return Vec::new();
            }
        };
        let mut imported = Vec::new();
        for folder in folders {
            let folder = match folder {
                Ok(folder) => folder,
                Err(e) => {
                    problems.push(format!("cannot list the whole quarantine: {e}"));
                    break;
                }
            };
            let name = folder.file_name();
            let id = name.to_string_lossy();
            if lock(&self.queue).get(&id).is_ok() {
                continue;
            }
            let job = match handoff::read_ready(&folder.path()) {
                Ok(None) => continue,
                Ok(Some(handoff)) => ready_job(handoff),
                Err(e @ HandoffError::Rejected(_)) => rejected_job(&id, &e),
                Err(e) => {
                    problems.push(format!("folder {name:?}: {e}"));
                    continue;
                }
            };
            let state = job.state;
            let added = lock(&self.queue).import(job.clone());
            match added {
                Ok(()) => {
                    // A refused handoff has ended already.
                    self.announce_end(&job);
                    imported.push((id.into_owned(), state));
                }
                Err(e) => problems.push(format!("folder {name:?}: {e}")),
            }
        }
        imported
    }
}

pub(super) fn ready_job(handoff: Handoff) -> Job {
    let files = handoff.files.into_iter().enumerate();
    Job {
        id: handoff.job_id,
        name: Some(handoff.torrent_name),
        info_hash: handoff.info_hash,
        magnet: None,
        origin: None,
        requested: None,
        imported: true,
        web: None,
        state: JobState::Checking,
        paused: None,
        detail: None,
        files: files
            .map(|(index, file)| JobFile {
                index,
                path: file.path,
                size: file.size,
                state: FileState::Pending,
            })
            .collect(),
        reached: None,
    }
}

/// Nothing from the manifest is kept, because none of it can be believed.
fn rejected_job(id: &str, problem: &HandoffError) -> Job {
    Job {
        id: id.to_owned(),
        name: None,
        info_hash: String::new(),
        magnet: None,
        origin: None,
        requested: None,
        imported: true,
        web: None,
        state: JobState::Rejected,
        paused: None,
        detail: Some(problem.to_string()),
        files: Vec::new(),
        reached: None,
    }
}
