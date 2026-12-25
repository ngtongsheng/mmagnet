//! What the panel's buttons and their questions ask for. A command takes a job's id, a file's index and ticks: the
//! page never sends a path, and gets none. The other commands reach the worker through the same helpers.

use std::path::PathBuf;

use mmagnet::config::Config;
use mmagnet::worker::ipc::{Request, Response};
use mmagnet::worker::queue::{FileState, Job};

use crate::delivered_folder::delivered_folder;
use crate::queue_snapshot::{UNEXPECTED, one_line};
use crate::worker_link::answered;

#[tauri::command]
pub async fn pause_job(id: String) -> Result<(), String> {
    run("Cannot pause", move || {
        send(&load()?, &Request::Pause { id }).map(drop)
    })
    .await
}

#[tauri::command]
pub async fn resume_job(id: String) -> Result<(), String> {
    run("Cannot resume", move || {
        send(&load()?, &Request::Resume { id }).map(drop)
    })
    .await
}

#[tauri::command]
pub async fn open_folder(id: String) -> Result<(), String> {
    run("Cannot open the folder", move || {
        let config = load()?;
        let job = queued_job(&config, &id)?;
        let folder = delivered_folder(&job.files, &config.output_dir)?;
        tauri_plugin_opener::open_path(folder, None::<&str>).map_err(|e| e.to_string())
    })
    .await
}

/// Deletes a job with what it has in quarantine. `downloads` also moves its delivered files to the Recycle Bin,
/// `torrent` the .torrent file it was added from. The answer has a sentence for each thing that was left alone.
#[tauri::command]
pub async fn delete_job(id: String, downloads: bool, torrent: bool) -> Result<Vec<String>, String> {
    run("Cannot delete", move || {
        let config = load()?;
        // Read before the job is gone: the worker's answer may name these.
        let paths = named_paths(queued_job(&config, &id)?);
        let request = Request::Delete {
            id,
            downloads,
            torrent,
        };
        match send(&config, &request) {
            Ok(Response::Deleted { problems, .. }) => Ok(problems
                .iter()
                .map(|problem| one_line(&without_folders(problem, &paths)))
                .collect()),
            Ok(_) => Err(UNEXPECTED.to_owned()),
            Err(problem) => Err(without_folders(&problem, &paths)),
        }
    })
    .await
}

/// Moves a held file out of quarantine. `file` is its index; the worker refuses what may never leave.
#[tauri::command]
pub async fn release_file(id: String, file: usize) -> Result<(), String> {
    run("Cannot release", move || {
        send(&load()?, &Request::Release { id, file }).map(drop)
    })
    .await
}

/// Deletes a held file for good. `file` is its index; its job stays while it has other held files.
#[tauri::command]
pub async fn delete_held_file(id: String, file: usize) -> Result<(), String> {
    run("Cannot delete", move || {
        send(&load()?, &Request::DeleteHeld { id, file }).map(drop)
    })
    .await
}

/// The SHA-256 of a held file, as 64 hex characters.
#[tauri::command]
pub async fn hash_held_file(id: String, file: usize) -> Result<String, String> {
    run("Cannot compute the SHA-256", move || {
        let request = Request::HashHeld { id, file };
        let Response::Hash(hash) = send(&load()?, &request)? else {
            return Err(UNEXPECTED.to_owned());
        };
        Ok(hash)
    })
    .await
}

fn queued_job(config: &Config, id: &str) -> Result<Job, String> {
    let Response::Jobs(jobs) = send(config, &Request::List)? else {
        return Err(UNEXPECTED.to_owned());
    };
    jobs.into_iter()
        .map(|status| status.job)
        .find(|job| job.id == id)
        .ok_or_else(|| "the job is not in the queue any more".to_owned())
}

/// The user's files that a job knows, longest path first.
fn named_paths(job: Job) -> Vec<PathBuf> {
    let delivered = job.files.into_iter().filter_map(|file| match file.state {
        FileState::Clean { path } | FileState::Released { path } => Some(path),
        FileState::Pending | FileState::Held { .. } => None,
    });
    let mut paths: Vec<PathBuf> = delivered.chain(job.origin).collect();
    paths.sort_by_key(|path| std::cmp::Reverse(path.as_os_str().len()));
    paths
}

/// The worker names a file by its path; the page gets its name only.
fn without_folders(text: &str, paths: &[PathBuf]) -> String {
    paths
        .iter()
        .fold(text.to_owned(), |text, path| match path.file_name() {
            Some(name) => text.replace(&path.display().to_string(), &name.to_string_lossy()),
            None => text,
        })
}

/// Off the main thread, because it blocks. The error is a sentence for the user.
pub(crate) async fn run<T: Send + 'static>(
    failed: &str,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())
        .flatten()
        .map_err(|problem| format!("{failed}: {}", one_line(&problem)))
}

pub(crate) fn load() -> Result<Config, String> {
    Config::load().map_err(|e| e.to_string())
}

/// Over a connection of its own, which starts a worker if none runs.
pub(crate) fn send(config: &Config, request: &Request) -> Result<Response, String> {
    let reply = mmagnet::worker::connect(config)
        .and_then(|mut client| client.request(request))
        .map_err(|e| e.to_string())?;
    answered(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_names_files_without_their_folders() {
        let folder = std::env::temp_dir().join("private");
        let paths = [folder.join("film.srt"), folder.join("film")];
        let problem = format!(
            "{} was left alone: its size has changed",
            paths[0].display()
        );

        assert_eq!(
            without_folders(&problem, &paths),
            "film.srt was left alone: its size has changed"
        );
    }
}
