//! Magnet: the desktop window. A client of the background worker, like the CLI and the TUI.

mod add_commands;
mod clicked;
mod delivered_folder;
mod file_choice;
mod job_commands;
mod moved_home;
mod paste_drop;
pub mod queue_snapshot;
mod settings_commands;
mod tray;
mod vpn_commands;
pub mod worker_link;

type Commands = Box<dyn Fn(tauri::ipc::Invoke) -> bool + Send + Sync>;

pub fn run() -> tauri::Result<()> {
    let mut context = tauri::generate_context!();
    if let Some(home) = mmagnet::config::moved_home() {
        moved_home::stand_apart(context.config_mut(), &home);
    }
    let clicked = clicked::Clicked::default();
    clicked.take(&std::env::args_os().collect::<Vec<_>>());
    let commands: Commands = Box::new(tauri::generate_handler![
        queue_snapshot::read_queue,
        job_commands::pause_job,
        job_commands::resume_job,
        job_commands::open_folder,
        job_commands::delete_job,
        job_commands::release_file,
        job_commands::hash_held_file,
        job_commands::delete_held_file,
        clicked::newest_click,
        clicked::job_to_show,
        paste_drop::paste_text,
        paste_drop::paste_file,
        paste_drop::paste_files,
        tray::open_main,
        tray::quit_app,
        tray::fit_panel,
        add_commands::list_suggestions,
        add_commands::open_preview,
        add_commands::add_job,
        add_commands::several::list_entry,
        add_commands::several::add_several,
        add_commands::web::add_web,
        file_choice::job_files,
        file_choice::select_files,
        vpn_commands::vpn_choices,
        vpn_commands::save_vpn_lock,
        vpn_commands::check_leak,
        settings_commands::read_settings,
        settings_commands::save_settings,
    ]);
    tauri::Builder::default()
        // The first plugin, so that a second start ends before it does anything else.
        .plugin(tauri_plugin_single_instance::init(
            |app, command_line, _| {
                clicked::second_start(app, command_line);
            },
        ))
        // The Browse button's file dialog, opened from here. The page gets none of its commands.
        .plugin(tauri_plugin_dialog::init())
        .manage(add_commands::OpenPreview::default())
        .manage(clicked)
        .manage(tray::Panel::default())
        .setup(|app| Ok(tray::create(app)?))
        .on_window_event(|window, event| {
            tray::on_window_event(window, event);
            paste_drop::on_window_event(window, event);
        })
        .invoke_handler(move |invoke| {
            let window = invoke.message.webview_ref().label();
            if tray::allows(window, invoke.message.command()) {
                return commands(invoke);
            }
            invoke.resolver.reject("this window may not do that");
            true
        })
        .run(context)
}
