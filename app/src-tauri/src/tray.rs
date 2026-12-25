//! The tray icon, the small panel it opens beside itself, and what closing a window means: the app stays in the tray
//! until Quit there.

use std::sync::{Mutex, MutexGuard, PoisonError};

use tauri::tray::{MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    App, AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Rect, State, WebviewUrl,
    WebviewWindowBuilder, Window, WindowEvent,
};

const MAIN: &str = "main";
const PANEL: &str = "tray";
/// Tells the panel's page whether it is on screen, so that it reads the queue only then.
const SHOWN: &str = "panel";
const PANEL_WIDTH: f64 = 360.0;
/// Until the page has said how tall it is.
const PANEL_HEIGHT: f64 = 186.0;
const MAX_PANEL_HEIGHT: f64 = 600.0;
/// Between the panel and the sides of the screen's work area.
const EDGE: f64 = 16.0;
/// What the panel's page may ask of Rust. Every other command is the main window's.
const PANEL_COMMANDS: [&str; 5] = [
    "read_queue",
    "pause_job",
    "open_main",
    "quit_app",
    "fit_panel",
];

/// Where the panel goes and how tall it is.
#[derive(Debug, Default)]
pub struct Panel(Mutex<Place>);

#[derive(Debug, Default, Clone, Copy)]
struct Place {
    /// The tray icon at the last click.
    icon: Option<Area>,
    /// What the page has said.
    height: Option<f64>,
}

/// A rectangle of the screen in physical pixels.
#[derive(Debug, Clone, Copy)]
struct Area {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Panel {
    fn place(&self) -> MutexGuard<'_, Place> {
        // Every change is a single assignment, so a panic elsewhere leaves nothing half done.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Puts the icon in the tray and makes the panel, hidden.
pub fn create(app: &mut App) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, PANEL, WebviewUrl::App("tray.html".into()))
        .title("Magnet")
        .inner_size(PANEL_WIDTH, PANEL_HEIGHT)
        .visible(false)
        .focused(false)
        // The card draws its own round corners.
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .build()?;
    let mut icon = TrayIconBuilder::new()
        .tooltip("Magnet")
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                rect,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                open_panel(tray.app_handle(), rect);
            }
        });
    if let Some(image) = app.default_window_icon() {
        icon = icon.icon(image.clone());
    }
    icon.build(app)?;
    Ok(())
}

/// Closing a window hides it, and the panel also hides when it loses the focus.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let is_panel = window.label() == PANEL;
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if is_panel {
                hide_panel(window.app_handle());
            } else {
                // A window that stays is all a failure leaves.
                let _ = window.hide();
            }
        }
        WindowEvent::Focused(false) if is_panel => hide_panel(window.app_handle()),
        _ => {}
    }
}

/// Whether a window's page may call this command.
pub fn allows(window: &str, command: &str) -> bool {
    window != PANEL || PANEL_COMMANDS.contains(&command)
}

/// Brings the main window up. There is none yet if the app has only begun to start; it is about to be shown then.
/// A step that fails leaves nothing to do but the next one.
pub fn show_main(app: &AppHandle) {
    hide_panel(app);
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command]
pub fn open_main(app: AppHandle) {
    show_main(&app);
}

/// Ends the app. The worker goes on until its downloads end.
#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// The panel's page says how tall it is, in logical pixels.
#[tauri::command]
pub fn fit_panel(app: AppHandle, panel: State<'_, Panel>, height: f64) {
    panel.place().height = Some(height.clamp(1.0, MAX_PANEL_HEIGHT));
    arrange(&app);
}

fn open_panel(app: &AppHandle, icon: Rect) {
    // Windows gives physical pixels, which no scale changes.
    let position = icon.position.to_physical::<i32>(1.0);
    let size = icon.size.to_physical::<i32>(1.0);
    app.state::<Panel>().place().icon = Some(Area {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    });
    arrange(app);
    if let Some(window) = app.get_webview_window(PANEL) {
        let _ = window.show();
        let _ = window.set_focus();
        let _ = app.emit_to(PANEL, SHOWN, true);
    }
}

fn hide_panel(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(PANEL) {
        let _ = window.hide();
        let _ = app.emit_to(PANEL, SHOWN, false);
    }
}

/// Sizes the panel, and puts it beside the icon once there was a click.
fn arrange(app: &AppHandle) {
    let Some(window) = app.get_webview_window(PANEL) else {
        return;
    };
    let place = *app.state::<Panel>().place();
    let size = LogicalSize::new(PANEL_WIDTH, place.height.unwrap_or(PANEL_HEIGHT));
    let _ = window.set_size(size);
    let Some(icon) = place.icon else {
        return;
    };
    let centre = (icon.x + icon.width / 2, icon.y + icon.height / 2);
    let monitor = app
        .monitor_from_point(centre.0.into(), centre.1.into())
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        return;
    };
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let screen = Area {
        x: area.position.x,
        y: area.position.y,
        width: area.size.width.cast_signed(),
        height: area.size.height.cast_signed(),
    };
    let panel = size.to_physical::<i32>(scale);
    let edge = LogicalSize::new(EDGE, EDGE).to_physical::<i32>(scale).width;
    let (x, y) = beside(icon, (panel.width, panel.height), screen, edge);
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

/// The panel's top left corner: centred on the icon as far as `screen` allows, at its bottom if the icon is in the
/// lower half and at its top if not, so that it stands beside the taskbar.
fn beside(icon: Area, panel: (i32, i32), screen: Area, edge: i32) -> (i32, i32) {
    let (width, height) = panel;
    let left = screen.x + edge;
    let right = screen.x + screen.width - edge - width;
    let x = (icon.x + icon.width / 2 - width / 2).min(right).max(left);
    let low = icon.y + icon.height / 2 > screen.y + screen.height / 2;
    let y = if low {
        screen.y + screen.height - edge - height
    } else {
        screen.y + edge
    };
    (x, y)
}

#[cfg(test)]
mod tests;
