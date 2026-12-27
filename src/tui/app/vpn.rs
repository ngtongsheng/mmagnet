//! The VPN lock modal: "Off" and the network adapters to choose from, Save and the leak check.

use mmagnet::adapter_kind::AdapterKind;
use mmagnet::config::ConfigError;
use mmagnet::settings::{AdapterChoice, LockUpdate, SavedLock};
use mmagnet::worker::ipc::{
    LeakReport, LeakVerdict, NetworkState, NetworkStatus, Request, Response, Sighting,
};
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Style;

use super::super::input::Action;
use super::super::modal::{Button, Modal, Passage};
use super::super::text::{fit, shown};
use super::super::theme;
use super::super::widgets::Scroll;
use super::{App, Dialog, Question, Screen};

/// The columns of an adapter name in the lines of a check.
const NAME_IN_LINE: usize = 24;

/// What the worker says about the lock. `config.toml` is not asked: a worker may not follow it.
#[derive(Debug)]
pub enum Network {
    Known(NetworkStatus),
    /// The worker cannot be asked, or is too old to answer.
    Unknown,
}

#[derive(Debug)]
pub struct VpnDialog {
    pub modal: Modal,
    /// The adapters below "Off". Missing until they have been read.
    pub choices: Option<Vec<AdapterChoice>>,
    /// The adapter of the lock as it was when the list was read.
    pub current: Option<String>,
    /// The selected row: "Off" is 0, then `choices`.
    pub row: usize,
    pub scroll: Scroll,
    /// Why the last Save or check did not work.
    pub problem: Option<String>,
    /// A Save is under way; its answer closes the modal.
    saving: bool,
    checking: bool,
}

impl VpnDialog {
    fn new() -> Self {
        let check = Button {
            label: "Check",
            key: KeyCode::Char('c'),
            danger: false,
            action: Action::CheckVpn,
        };
        let save = Button {
            label: "Save",
            key: KeyCode::Enter,
            danger: false,
            action: Action::SaveVpn,
        };
        let passages = vec![
            dim("All traffic uses the chosen adapter, or none."),
            dim("Check asks ipify.org which address it sees."),
        ];
        let mut modal = Modal::new(
            "VPN lock",
            passages,
            Vec::new(),
            "Cancel",
            vec![check, save],
        );
        // Enter saves: until the selection is moved, that changes nothing.
        modal.move_focus(false);
        Self {
            modal,
            choices: None,
            current: None,
            row: 0,
            scroll: Scroll::default(),
            problem: None,
            saving: false,
            checking: false,
        }
    }

    /// The rows of the list. One says that the adapters are still being read.
    pub fn rows(&self) -> usize {
        self.choices.as_ref().map_or(1, |choices| choices.len() + 1)
    }
}

fn dim(text: &str) -> Passage {
    Passage {
        text: text.to_owned(),
        style: Style::new().fg(theme::DIM),
        rows: 2,
    }
}

fn line(text: String, style: Style) -> Passage {
    Passage {
        text,
        style,
        rows: 2,
    }
}

impl App {
    /// The caller reads the adapters and answers with `show_adapters`.
    pub fn open_vpn(&mut self) {
        self.screen = Screen::Vpn(VpnDialog::new());
        self.vpn_wanted = true;
    }

    /// `saved` is the adapter in `config.toml`, for a worker that cannot say which one it uses.
    pub fn show_adapters(
        &mut self,
        adapters: Result<Vec<AdapterChoice>, String>,
        saved: Option<String>,
    ) {
        let current = match &self.network {
            Some(Network::Known(status)) => status.vpn_adapter.clone(),
            _ => saved,
        };
        let Screen::Vpn(dialog) = &mut self.screen else {
            return;
        };
        let mut choices = adapters.unwrap_or_else(|problem| {
            dialog.problem = Some(problem);
            Vec::new()
        });
        if let Some(name) = &current
            && !choices.iter().any(|choice| choice.name == *name)
        {
            choices.push(AdapterChoice {
                name: name.clone(),
                kind: AdapterKind::Other,
                connected: false,
                problem: Some("not connected".to_owned()),
            });
        }
        let found = choices
            .iter()
            .position(|choice| Some(&choice.name) == current.as_ref());
        dialog.row = found.map_or(0, |at| at + 1);
        dialog.choices = Some(choices);
        dialog.current = current;
    }

    /// Saves the selected row. Turning a lock off asks first.
    pub fn save_vpn(&mut self) -> Option<Request> {
        let held = matches!(
            &self.network,
            Some(Network::Known(status)) if matches!(status.state, NetworkState::Held { .. })
        );
        let Screen::Vpn(dialog) = &self.screen else {
            return None;
        };
        let choices = dialog.choices.as_ref()?;
        if dialog.saving {
            return None;
        }
        let adapter = dialog
            .row
            .checked_sub(1)
            .and_then(|at| choices.get(at))
            .map(|choice| choice.name.clone());
        // Held without a name: the setting cannot be read, so there may be a lock.
        if adapter.is_none() && (dialog.current.is_some() || held) {
            self.dialog = Some(Dialog {
                modal: unlock_question(),
                question: Question::Unlock,
            });
            return None;
        }
        self.send_lock(adapter)
    }

    /// `Request::SetVpnLock` stands for the whole Save: the caller writes the file, tells the worker
    /// and answers with `lock_saved`. The modal stays open until then.
    pub(super) fn send_lock(&mut self, adapter: Option<String>) -> Option<Request> {
        let Screen::Vpn(dialog) = &mut self.screen else {
            return None;
        };
        dialog.problem = None;
        dialog.saving = true;
        Some(Request::SetVpnLock { adapter })
    }

    pub fn lock_saved(&mut self, saved: Result<SavedLock, ConfigError>) {
        let outcome = saved.map_err(|e| e.to_string()).and_then(|saved| {
            if let LockUpdate::Active(status) = &saved.worker {
                self.network = Some(Network::Known(status.clone()));
            }
            outcome(&saved)
        });
        let waiting = match &mut self.screen {
            Screen::Vpn(dialog) if dialog.saving => Some(dialog),
            _ => None,
        };
        match (outcome, waiting) {
            // A lock that is not kept to must be read, so the modal stays.
            (Err(problem), Some(dialog)) => {
                dialog.saving = false;
                dialog.problem = Some(problem);
            }
            (Ok(notice), Some(_)) => {
                self.screen = Screen::Queue;
                self.notice = Some(notice);
            }
            (Ok(notice) | Err(notice), None) => self.notice = Some(notice),
        }
    }

    /// The worker asks the service about the saved lock, which can take 10 s.
    pub fn check_vpn(&mut self) -> Option<Request> {
        let Screen::Vpn(dialog) = &mut self.screen else {
            return None;
        };
        if dialog.checking {
            return None;
        }
        dialog.checking = true;
        dialog.problem = None;
        dialog.modal.passages = vec![line(
            "Asking ipify.org, this can take 10 s...".to_owned(),
            Style::new().bold(),
        )];
        Some(Request::LeakCheck)
    }

    /// An answer that the user no longer waits for is dropped.
    pub(super) fn leak_checked(&mut self, reply: Result<Response, String>) {
        let Screen::Vpn(dialog) = &mut self.screen else {
            return;
        };
        if !dialog.checking {
            return;
        }
        dialog.checking = false;
        let problem = match reply {
            Ok(Response::LeakCheck(report)) => {
                dialog.modal.passages = verdict(&report);
                return;
            }
            Ok(_) => "the background worker gave an unexpected answer".to_owned(),
            Err(problem) => problem,
        };
        dialog.modal.passages = Vec::new();
        dialog.problem = Some(format!("check failed: {problem}"));
    }
}

fn unlock_question() -> Modal {
    let passages = [
        "Downloads would go on over the normal connection",
        "and show your address.",
    ];
    let passages = passages
        .map(|text| line(text.to_owned(), Style::new()))
        .into();
    let off = Button {
        label: "Turn off",
        key: KeyCode::Char('y'),
        danger: true,
        action: Action::Confirm,
    };
    Modal::new(
        "Turn the VPN lock off?",
        passages,
        Vec::new(),
        "Keep lock",
        vec![off],
    )
}

/// What a Save did. An error means that the running worker does not do what was asked.
fn outcome(saved: &SavedLock) -> Result<String, String> {
    const OFF: &str = "VPN lock is off: downloads use the normal connection";
    let locking = saved.config.vpn_adapter.is_some();
    match &saved.worker {
        LockUpdate::Active(status) => Ok(match &status.state {
            NetworkState::Open => OFF.to_owned(),
            NetworkState::Locked { dns: true } => {
                "VPN lock saved: all traffic uses the chosen adapter".to_owned()
            }
            NetworkState::Locked { dns: false } => {
                "VPN lock saved, but the adapter has no DNS server: no name resolves".to_owned()
            }
            NetworkState::Held { reason } => format!("VPN lock saved, downloads wait: {reason}"),
        }),
        LockUpdate::NoWorker => Ok("saved: the next background worker uses it".to_owned()),
        // It never had a lock, so it already does what was asked.
        LockUpdate::OlderWorker if !locking => Ok(OFF.to_owned()),
        LockUpdate::OlderWorker => Err("saved, but the running worker is older: it still uses \
                                        the normal connection until it restarts"
            .to_owned()),
        LockUpdate::NotTaken(problem) if locking => Err(format!(
            "saved, but the worker did not take the lock and may still use the normal connection: \
             {problem}"
        )),
        LockUpdate::NotTaken(problem) => Err(format!(
            "saved, but the worker did not take the change and may keep the old lock: {problem}"
        )),
    }
}

/// Both addresses and what they mean, in words.
fn verdict(report: &LeakReport) -> Vec<Passage> {
    let seen = |sighting: &Sighting| match sighting {
        Sighting::Seen(address) => address.to_string(),
        Sighting::Unknown(reason) => format!("unknown ({reason})"),
    };
    // Each fits one row of the narrowest modal.
    let (words, color) = match report.verdict {
        LeakVerdict::Hidden => ("Hidden: outsiders see another address.", theme::GOOD),
        LeakVerdict::Exposed => ("Exposed: same address, the lock hides nothing.", theme::BAD),
        LeakVerdict::Unknown => ("Unknown: lock works, nothing to compare with.", theme::HELD),
        LeakVerdict::NoConnection => ("No connection: nothing came through the lock.", theme::HELD),
        LeakVerdict::Off => ("No lock: outsiders see your normal address.", theme::HELD),
    };
    let mut lines = vec![line(
        format!("Asked: {}", report.service),
        Style::new().fg(theme::DIM),
    )];
    if let Some(locked) = &report.locked {
        let name = report.vpn_adapter.as_deref().map_or_else(
            || "the lock".to_owned(),
            |name| fit(&shown(name), NAME_IN_LINE),
        );
        let text = format!("Through {name}: {}", seen(locked));
        lines.push(line(text, Style::new()));
    }
    let normal = format!("Normal connection: {}", seen(&report.normal));
    lines.push(line(normal, Style::new()));
    lines.push(line(words.to_owned(), Style::new().fg(color).bold()));
    lines
}
