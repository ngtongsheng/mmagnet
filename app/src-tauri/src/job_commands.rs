//! What the panel's buttons ask for. A command takes a job's id and nothing else: the page never sends a path.

use rsmagnet::config::Config;
use rsmagnet::worker::ipc::{Request, Response};

use crate::delivered_folder::delivered_folder;
use crate::queue_snapshot::{UNEXPECTED, one_line};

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
        let Response::Jobs(jobs) = send(&config, &Request::List)? else {
            return Err(UNEXPECTED.to_owned());
        };
        let job = jobs
            .into_iter()
            .map(|status| status.job)
            .find(|job| job.id == id)
            .ok_or("the job is not in the queue any more")?;
        let folder = delivered_folder(&job.files, &config.output_dir)?;
        tauri_plugin_opener::open_path(folder, None::<&str>).map_err(|e| e.to_string())
    })
    .await
}

/// Off the main thread, because it blocks. The error is a sentence for the user.
async fn run(
    failed: &str,
    work: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())
        .flatten()
        .map_err(|problem| format!("{failed}: {}", one_line(&problem)))
}

fn load() -> Result<Config, String> {
    Config::load().map_err(|e| e.to_string())
}

/// Over a connection of its own: a pause answers only once the transfer has ended, and the kept
/// connection has to carry the queue every second.
fn send(config: &Config, request: &Request) -> Result<Response, String> {
    rsmagnet::worker::connect(config)
        .and_then(|mut client| client.request(request))
        .map_err(|e| e.to_string())?
        .map_err(|failure| failure.message)
}
