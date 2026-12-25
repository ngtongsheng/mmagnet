//! Magnet: the desktop window. A client of the background worker, like the CLI and the TUI.

mod add_commands;
mod delivered_folder;
mod file_choice;
mod job_commands;
pub mod queue_snapshot;
mod settings_commands;
mod vpn_commands;
pub mod worker_link;

pub fn run() -> tauri::Result<()> {
    tauri::Builder::default()
        // The Browse button's file dialog, opened from here. The page gets none of its commands.
        .plugin(tauri_plugin_dialog::init())
        .manage(add_commands::OpenPreview::default())
        .invoke_handler(tauri::generate_handler![
            queue_snapshot::read_queue,
            job_commands::pause_job,
            job_commands::resume_job,
            job_commands::open_folder,
            job_commands::delete_job,
            job_commands::release_file,
            add_commands::list_suggestions,
            add_commands::open_preview,
            add_commands::add_job,
            file_choice::job_files,
            file_choice::select_files,
            vpn_commands::vpn_choices,
            vpn_commands::save_vpn_lock,
            vpn_commands::check_leak,
            settings_commands::read_settings,
            settings_commands::save_settings,
        ])
        .run(tauri::generate_context!())
}
