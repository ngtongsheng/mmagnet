//! The Settings modal: the settings of `config.toml` that mmagnet changes itself, and the way to
//! the VPN lock.

use std::num::NonZeroU32;

use mmagnet::config::{Config, ConfigError, MIN_DOWNLOAD_LIMIT_KBPS, MIN_UPLOAD_LIMIT_KBPS};
use mmagnet::settings::{Saved, SettingsChange, WorkerUpdate};
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Style;

use super::super::input::Action;
use super::super::modal::{Button, Modal, Passage, Tick};
use super::super::theme;
use super::{App, Screen};

/// The positions of the fields.
const UPLOAD: usize = 0;
const ACTIVE: usize = 1;
const DOWNLOAD: usize = 2;

#[derive(Debug)]
pub struct SettingsDialog {
    pub modal: Modal,
    /// Why the last Save did not happen.
    pub problem: Option<String>,
    /// A Save is under way; its answer closes the modal.
    saving: bool,
}

impl SettingsDialog {
    fn new(config: &Config) -> Self {
        let passages = vec![Passage {
            text: "Running downloads follow at once.".to_owned(),
            style: Style::new().fg(theme::DIM),
            rows: 2,
        }];
        let save = Button {
            label: "Save",
            key: KeyCode::Enter,
            danger: false,
            action: Action::SaveSettings,
        };
        let vpn = Button {
            label: "VPN lock",
            key: KeyCode::Char('v'),
            danger: false,
            action: Action::OpenVpn,
        };
        let modal = Modal::new("Settings", passages, Vec::new(), "Cancel", vec![save, vpn])
            .with_labelled_field(
                "Upload limit (KiB/s, at least 16)",
                config.upload_limit_kbps.to_string(),
            )
            .with_labelled_field(
                "Downloads at once (at least 1)",
                config.max_active.to_string(),
            )
            .with_labelled_field(
                "Download limit (KiB/s, empty is none)",
                config
                    .download_limit_kbps
                    .map_or_else(String::new, |limit| limit.to_string()),
            )
            .add_tick_box(
                Tick::KeepAwake,
                "Keep the PC awake while downloading",
                config.keep_awake,
            );
        Self {
            modal,
            problem: None,
            saving: false,
        }
    }

    /// What Save writes, or why it cannot be saved.
    fn change(&self) -> Result<SettingsChange, String> {
        let typed = |index| self.modal.text(index).unwrap_or_default();
        let upload = number(typed(UPLOAD), "upload limit", MIN_UPLOAD_LIMIT_KBPS)?;
        let active = number(typed(ACTIVE), "number of downloads", 1)?;
        let download = match typed(DOWNLOAD) {
            "" => None,
            typed => Some(number(typed, "download limit", MIN_DOWNLOAD_LIMIT_KBPS)?.get()),
        };
        Ok(SettingsChange {
            upload_limit_kbps: Some(upload.get()),
            max_active: Some(active.get()),
            download_limit_kbps: Some(download),
            keep_awake: Some(self.modal.ticked(Tick::KeepAwake)),
        })
    }
}

/// The fields take only digits, so a number that does not parse is too large.
fn number(typed: &str, name: &str, least: u32) -> Result<NonZeroU32, String> {
    if typed.is_empty() {
        return Err(format!("type the {name}"));
    }
    let number: u32 = typed
        .parse()
        .map_err(|_| format!("the {name} is too large"))?;
    NonZeroU32::new(number)
        .filter(|number| number.get() >= least)
        .ok_or_else(|| format!("the {name} must be at least {least}"))
}

impl App {
    /// Opens the modal with what `config.toml` holds now. An invalid file only gets a notice.
    pub fn show_settings(&mut self, read: Result<Config, ConfigError>) {
        self.settings_wanted = false;
        match read {
            Ok(config) => self.screen = Screen::Settings(SettingsDialog::new(&config)),
            Err(problem) => self.notice = Some(problem.to_string()),
        }
    }

    /// Puts the change into `settings_to_save`: the caller writes the file, tells the worker and
    /// answers with `settings_saved`. The modal stays open until then.
    pub fn save_settings(&mut self) {
        let Screen::Settings(dialog) = &mut self.screen else {
            return;
        };
        if dialog.saving {
            return;
        }
        match dialog.change() {
            Ok(change) => {
                dialog.problem = None;
                dialog.saving = true;
                self.settings_to_save = Some(change);
            }
            Err(problem) => dialog.problem = Some(problem),
        }
    }

    pub fn settings_saved(&mut self, saved: Result<Saved, ConfigError>) {
        let waiting = match &mut self.screen {
            Screen::Settings(dialog) if dialog.saving => Some(dialog),
            _ => None,
        };
        match saved {
            Ok(saved) => {
                if waiting.is_some() {
                    self.screen = Screen::Queue;
                }
                self.notice = Some(outcome(&saved));
            }
            // What was typed stays, to be corrected.
            Err(problem) => match waiting {
                Some(dialog) => {
                    dialog.saving = false;
                    dialog.problem = Some(problem.to_string());
                }
                None => self.notice = Some(problem.to_string()),
            },
        }
    }
}

fn outcome(saved: &Saved) -> String {
    let jobs = saved.config.max_active.get();
    let noun = if jobs == 1 { "download" } else { "downloads" };
    let download = saved
        .config
        .download_limit_kbps
        .map_or_else(String::new, |limit| {
            format!(", download limit {limit} KiB/s")
        });
    let values = format!(
        "saved: upload limit {} KiB/s, {jobs} {noun} at once{download}",
        saved.config.upload_limit_kbps
    );
    match &saved.worker {
        WorkerUpdate::Active | WorkerUpdate::NoWorker => values,
        WorkerUpdate::NotTaken(problem) => {
            format!("{values}; not taken by the worker: {problem}")
        }
    }
}
