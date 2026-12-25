//! Magnet: the desktop window. A client of the background worker, like the CLI and the TUI.

mod delivered_folder;
mod job_commands;
pub mod queue_snapshot;
pub mod worker_link;

pub fn run() -> tauri::Result<()> {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            queue_snapshot::read_queue,
            job_commands::pause_job,
            job_commands::resume_job,
            job_commands::open_folder,
        ])
        .run(tauri::generate_context!())
}
