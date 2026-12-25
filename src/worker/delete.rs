//! Deletes one job, on request together with the files it delivered to the output folder and the
//! .torrent file it was added from. Or deletes one held file of a job.

use std::fmt::Display;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use super::ipc::{Failure, FailureKind, MAX_TORRENT_BYTES, Response};
use super::queue::{FileState, Job, JobFile, JobState, QueueError};
use super::{Worker, leftovers_message, lock, remove_empty_folders, remove_folder};
use crate::gate::refuse_reparse_point;
use crate::gate::scanner::Scanner;
use crate::safety::paths::{EntryKind, TorrentEntry, check_paths};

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

/// What became of the user's files that a job knows.
#[derive(Default)]
struct Trashed {
    files: Vec<PathBuf>,
    problems: Vec<String>,
}

impl Trashed {
    fn left_alone(&mut self, path: &Path, reason: impl Display) {
        let problem = format!("{} was left alone: {reason}", path.display());
        self.problems.push(problem);
    }
}

impl<S: Scanner + 'static> Worker<S> {
    pub(super) async fn delete(
        self: &Arc<Self>,
        id: String,
        downloads: bool,
        torrent: bool,
    ) -> Result<Response, Failure> {
        let _exclusive = self.user_changes.lock().await;
        self.stop(&id).await?;
        let worker = self.clone();
        tokio::task::spawn_blocking(move || worker.delete_blocking(&id, downloads, torrent))
            .await
            .map_err(failed)?
    }

    pub(super) async fn delete_held(
        self: &Arc<Self>,
        id: String,
        file: usize,
    ) -> Result<Response, Failure> {
        let _exclusive = self.user_changes.lock().await;
        let worker = self.clone();
        tokio::task::spawn_blocking(move || worker.delete_held_blocking(&id, file))
            .await
            .map_err(failed)?
    }

    fn delete_held_blocking(&self, id: &str, file: usize) -> Result<Response, Failure> {
        let job = lock(&self.queue).get(id)?.clone();
        let is_held = |f: &&JobFile| matches!(f.state, FileState::Held { .. });
        let mut held = job.files.iter().filter(is_held);
        // Never `Invalid`: clients take that for a worker that does not know the request.
        let refused = |problem: String| Failure::new(FailureKind::Refused, problem);
        let Some(deleted) = held.find(|f| f.index == file) else {
            return Err(refused(format!("job {id} holds no file {file}")));
        };
        if job.state != JobState::Held {
            return Err(failed(format!("job {id} is {}, not held", job.state)));
        }
        // The queue was read back from disk, so the path is checked again.
        let entry = TorrentEntry {
            path: deleted.path.clone(),
            kind: EntryKind::File,
        };
        check_paths(job.name.as_deref().unwrap_or_default(), &[entry])
            .map_err(|rejection| refused(rejection.to_string()))?;
        remove_quarantined(&self.job_dir(id), &deleted.path)
            .map_err(|e| failed(format!("file {file} of job {id} was not deleted: {e}")))?;

        let last = job.files.iter().filter(is_held).count() == 1;
        if last && !job.files.iter().any(|f| delivered_path(f).is_some()) {
            self.remove_job(id).map_err(|e| not_fully_deleted(id, e))?;
        } else {
            let leftovers = if last {
                remove_folder(&self.job_dir(id)).err()
            } else {
                None
            };
            lock(&self.queue).change(id, |job| {
                job.files.retain(|f| f.index != file);
                if last {
                    job.state = JobState::Done;
                    job.detail = leftovers.map(leftovers_message);
                }
            })?;
        }
        Ok(Response::Deleted {
            trashed: Vec::new(),
            problems: Vec::new(),
        })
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

    fn delete_blocking(
        &self,
        id: &str,
        downloads: bool,
        torrent: bool,
    ) -> Result<Response, Failure> {
        let job = lock(&self.queue).get(id)?.clone();
        let mut trashed = Trashed::default();
        // First, so that the downloads are still there if the Recycle Bin refuses it.
        if torrent && let Some(origin) = &job.origin {
            self.trash_origin(&job, origin, &mut trashed)?;
        }
        if downloads {
            self.trash_downloads(&job, &mut trashed)?;
        }
        self.remove_job(id).map_err(|e| not_fully_deleted(id, e))?;
        Ok(Response::Deleted {
            trashed: trashed.files,
            problems: trashed.problems,
        })
    }

    fn trash_origin(&self, job: &Job, origin: &Path, trashed: &mut Trashed) -> Result<(), Failure> {
        match self.is_own_origin(job, origin) {
            Ok(true) => self.recycle(job, origin, trashed)?,
            Ok(false) => {}
            Err(e) => trashed.left_alone(origin, e),
        }
        Ok(())
    }

    /// Whether the .torrent file is still there. The error says why it must not be touched: the
    /// user may have put something else in its place. Its folders may be links.
    fn is_own_origin(&self, job: &Job, origin: &Path) -> io::Result<bool> {
        let metadata = match refuse_reparse_point(origin) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            checked => checked?,
        };
        if !metadata.is_file() {
            return Err(io::Error::other("it is not a regular file"));
        }
        if let Some(other) = self.other_with_origin(&job.id, origin) {
            let problem = format!("job {other} was added from it too");
            return Err(io::Error::other(problem));
        }
        let saved = lock(&self.queue).torrent(&job.id)?;
        let saved = saved.ok_or_else(|| io::Error::other("the job's own copy of it is gone"))?;
        let mut current = Vec::new();
        File::open(origin)?
            .take(MAX_TORRENT_BYTES as u64 + 1)
            .read_to_end(&mut current)?;
        if current != saved {
            return Err(io::Error::other("its content has changed"));
        }
        Ok(true)
    }

    /// The same file can be recorded in another spelling, or through a linked folder.
    fn other_with_origin(&self, id: &str, origin: &Path) -> Option<String> {
        let others: Vec<(String, PathBuf)> = lock(&self.queue)
            .jobs()
            .iter()
            .filter(|job| job.id != id)
            .filter_map(|job| Some((job.id.clone(), job.origin.clone()?)))
            .collect();
        let resolved = fs::canonicalize(origin).ok();
        let is_same = |other: &Path| {
            other == origin || (resolved.is_some() && fs::canonicalize(other).ok() == resolved)
        };
        others
            .into_iter()
            .find(|(_, other)| is_same(other))
            .map(|(id, _)| id)
    }

    fn recycle(&self, job: &Job, path: &Path, trashed: &mut Trashed) -> Result<(), Failure> {
        (self.trash)(path).map_err(|e| {
            failed(format!(
                "job {} was kept: {} did not go to the Recycle Bin: {e}",
                job.id,
                path.display()
            ))
        })?;
        trashed.files.push(path.to_owned());
        Ok(())
    }

    /// Fails at the first file that should go to the Recycle Bin but does not. Files that went
    /// before it count as missing when the user tries again.
    fn trash_downloads(&self, job: &Job, trashed: &mut Trashed) -> Result<(), Failure> {
        let output_dir = &self.config.output_dir;
        let mut folders = Vec::new();
        for file in &job.files {
            let Some(path) = delivered_path(file) else {
                continue;
            };
            // The same torrent may have been downloaded again after its file was gone.
            if let Some(other) = self.other_owner(&job.id, path) {
                trashed.left_alone(path, format!("job {other} delivered it too"));
                continue;
            }
            match is_unchanged(path, file.size, output_dir) {
                Ok(true) => self.recycle(job, path, trashed)?,
                Ok(false) => {}
                Err(e) => {
                    trashed.left_alone(path, e);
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
        Ok(())
    }

    fn other_owner(&self, id: &str, path: &Path) -> Option<String> {
        lock(&self.queue)
            .jobs()
            .iter()
            .find(|job| job.id != id && job.files.iter().any(|f| delivered_path(f) == Some(path)))
            .map(|job| job.id.clone())
    }
}

fn not_fully_deleted(id: &str, error: QueueError) -> Failure {
    match error {
        QueueError::Save(e) => failed(format!("job {id} was not fully deleted: {e}")),
        e => e.into(),
    }
}

/// Removes a file of a job's quarantine folder for good. Neither it nor a folder on the way, from
/// the job's own on, may be a link. A missing file counts as removed.
fn remove_quarantined(job_dir: &Path, path: &[String]) -> io::Result<()> {
    let mut current = job_dir.to_owned();
    let mut below = ["files"].into_iter().chain(path.iter().map(String::as_str));
    loop {
        let metadata = match refuse_reparse_point(&current) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            checked => checked?,
        };
        let Some(name) = below.next() else {
            if !metadata.is_file() {
                return Err(io::Error::other("it is not a regular file"));
            }
            return fs::remove_file(&current);
        };
        current.push(name);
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
