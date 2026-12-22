//! Deletes one job, on request together with the files it delivered to the output folder.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use super::ipc::{Failure, FailureKind, Response};
use super::queue::{FileState, Job, JobFile, JobState, QueueError};
use super::{Worker, lock, remove_empty_folders};
use crate::gate::refuse_reparse_point;
use crate::gate::scanner::Scanner;

/// Never deletes permanently: a file that the Recycle Bin cannot take stays where it is.
#[cfg(windows)]
pub(super) fn move_to_recycle_bin(path: &Path) -> io::Result<()> {
    trash::delete(path).map_err(|e| {
        io::Error::other(match e {
            trash::Error::Os { description, .. } | trash::Error::Unknown { description } => {
                description
            }
            other => other.to_string(),
        })
    })
}

/// What became of the files a job had delivered.
#[derive(Default)]
struct Trashed {
    files: Vec<PathBuf>,
    problems: Vec<String>,
}

impl<S: Scanner + 'static> Worker<S> {
    pub(super) async fn delete(
        self: &Arc<Self>,
        id: String,
        downloads: bool,
    ) -> Result<Response, Failure> {
        let _exclusive = self.user_changes.lock().await;
        self.stop(&id).await?;
        let worker = self.clone();
        tokio::task::spawn_blocking(move || worker.delete_blocking(&id, downloads))
            .await
            .map_err(failed)?
    }

    /// Returns once nothing works on the job any more.
    async fn stop(&self, id: &str) -> Result<(), Failure> {
        {
            // One lock for the look and the change, so the job cannot reach the gate in between.
            let mut queue = lock(&self.queue);
            let state = queue.get(id)?.state;
            if state == JobState::Checking {
                return Err(failed(format!(
                    "job {id} is being checked and cannot be deleted now, try again shortly"
                )));
            }
            if !state.is_final() {
                queue.change(id, |job| job.state = JobState::Cancelled)?;
            }
        }
        self.end_transfer(id).await;
        Ok(())
    }

    fn delete_blocking(&self, id: &str, downloads: bool) -> Result<Response, Failure> {
        let trashed = if downloads {
            let job = lock(&self.queue).get(id)?.clone();
            self.trash_downloads(&job)?
        } else {
            Trashed::default()
        };
        self.remove_job(id).map_err(|e| match e {
            QueueError::Save(e) => failed(format!("job {id} was not fully deleted: {e}")),
            e => e.into(),
        })?;
        Ok(Response::Deleted {
            trashed: trashed.files,
            problems: trashed.problems,
        })
    }

    /// Fails at the first file that should go to the Recycle Bin but does not. Files that went
    /// before it count as missing when the user tries again.
    fn trash_downloads(&self, job: &Job) -> Result<Trashed, Failure> {
        let output_dir = &self.config.output_dir;
        let mut trashed = Trashed::default();
        let mut folders = Vec::new();
        for file in &job.files {
            let Some(path) = delivered_path(file) else {
                continue;
            };
            let mut skip = |reason: String| {
                let problem = format!("{} was left alone: {reason}", path.display());
                trashed.problems.push(problem);
            };
            // The same torrent may have been downloaded again after its file was gone.
            if let Some(other) = self.other_owner(&job.id, path) {
                skip(format!("job {other} delivered it too"));
                continue;
            }
            match is_unchanged(path, file.size, output_dir) {
                Ok(true) => {
                    (self.trash)(path).map_err(|e| {
                        failed(format!(
                            "job {} was kept: {} did not go to the Recycle Bin: {e}",
                            job.id,
                            path.display()
                        ))
                    })?;
                    trashed.files.push(path.to_owned());
                }
                Ok(false) => {}
                Err(e) => {
                    skip(e.to_string());
                    continue;
                }
            }
            let inside = |folder: &&Path| folder.starts_with(output_dir) && folder != output_dir;
            folders.extend(
                path.ancestors()
                    .skip(1)
                    .take_while(inside)
                    .map(Path::to_owned),
            );
        }
        if let Err(e) = remove_empty_folders(folders) {
            let problem = format!("an empty folder is still in the output folder: {e}");
            trashed.problems.push(problem);
        }
        Ok(trashed)
    }

    fn other_owner(&self, id: &str, path: &Path) -> Option<String> {
        lock(&self.queue)
            .jobs()
            .iter()
            .find(|job| job.id != id && job.files.iter().any(|f| delivered_path(f) == Some(path)))
            .map(|job| job.id.clone())
    }
}

fn delivered_path(file: &JobFile) -> Option<&Path> {
    match &file.state {
        FileState::Clean { path } | FileState::Released { path } => Some(path),
        FileState::Pending | FileState::Held { .. } => None,
    }
}

/// Whether the delivered file is still there. The error says why it must not be touched. As when
/// files are delivered, the output folder itself may be a link, but nothing below it.
fn is_unchanged(path: &Path, size: u64, output_dir: &Path) -> io::Result<bool> {
    let outside = || io::Error::other("it is outside the output folder");
    let below = path.strip_prefix(output_dir).map_err(|_| outside())?;
    let mut current = output_dir.to_owned();
    let mut metadata = None;
    for component in below.components() {
        let Component::Normal(name) = component else {
            return Err(outside());
        };
        current.push(name);
        metadata = match refuse_reparse_point(&current) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            checked => Some(checked?),
        };
    }
    let metadata: fs::Metadata = metadata.ok_or_else(outside)?;
    if !metadata.is_file() {
        return Err(io::Error::other("it is not a regular file"));
    }
    if metadata.len() != size {
        return Err(io::Error::other("its size has changed"));
    }
    Ok(true)
}

fn failed(problem: impl ToString) -> Failure {
    Failure::new(FailureKind::Failed, problem)
}
