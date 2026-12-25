//! Magnet: the desktop window. A client of the background worker, like the CLI and the TUI.

mod delivered_folder;
mod job_commands;
mod queue_snapshot;
pub mod worker_link;

use std::io;
use std::sync::Arc;

use rsmagnet::config::Config;

use crate::worker_link::WorkerLink;

pub fn run() -> tauri::Result<()> {
    // Read again for each connection, so a corrected `config.toml` needs no restart.
    let link = WorkerLink::new(|| {
        let config = Config::load().map_err(io::Error::other)?;
        rsmagnet::worker::connect(&config)
    });
    tauri::Builder::default()
        .manage(Arc::new(link))
        .invoke_handler(tauri::generate_handler![
            queue_snapshot::read_queue,
            job_commands::pause_job,
            job_commands::resume_job,
            job_commands::open_folder,
        ])
        .run(tauri::generate_context!())
}
