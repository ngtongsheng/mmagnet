//! What the VPN lock dialog asks for: the adapters, Save and the leak check. The page names an adapter; it is taken
//! only if it is in a fresh list or is the present one.

use mmagnet::adapter_kind::AdapterKind;
use mmagnet::config::Config;
use mmagnet::settings::{self, AdapterChoice, LockUpdate};
use mmagnet::text::printable;
use mmagnet::worker::ipc::{LeakReport, LeakVerdict, NetworkState, Request, Response, Sighting};
use serde::Serialize;

use crate::job_commands::{load, run, send};
use crate::queue_snapshot::{UNEXPECTED, one_line};

#[derive(Debug, Serialize)]
pub struct Adapter {
    name: String,
    /// None for a locked adapter that Windows does not list: it cannot be told.
    kind: Option<AdapterKind>,
    connected: bool,
    /// Why a lock to a connected adapter would hold all downloads.
    problem: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct VpnChoices {
    adapters: Vec<Adapter>,
    /// The adapter of the lock as the worker has it, else as `config.toml` has it.
    current: Option<String>,
    /// All traffic is held, so there may be a lock even without a name.
    held: bool,
    /// Why the adapters could not be listed.
    problem: Option<String>,
}

/// What became of a Save, in a sentence. `stays`: the dialog keeps it on screen, because it is not what was asked for
/// or the window does not show it.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Outcome {
    pub stays: bool,
    pub sentence: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Done,
    Held,
    Plain,
}

/// What the box under the adapters says about a leak check.
#[derive(Debug, Serialize)]
pub struct LeakAnswer {
    tone: Tone,
    title: &'static str,
    text: String,
}

#[tauri::command]
pub async fn vpn_choices() -> Result<VpnChoices, String> {
    run("Cannot read the VPN lock", || {
        let (current, held) = present_lock(&load()?);
        let (listed, problem) = match settings::adapter_choices() {
            Ok(listed) => (listed, None),
            Err(e) => (
                Vec::new(),
                Some(one_line(&format!("Cannot list the adapters: {e:#}"))),
            ),
        };
        Ok(VpnChoices {
            adapters: adapters(listed, current.as_deref()),
            current: current.as_deref().map(printable),
            held,
            problem,
        })
    })
    .await
}

/// Saves the lock to the adapter of this name, or its end with `None`.
#[tauri::command]
pub async fn save_vpn_lock(adapter: Option<String>) -> Result<Outcome, String> {
    run("Cannot save", move || {
        let name = match adapter {
            None => None,
            Some(shown) => {
                let (current, _) = present_lock(&load()?);
                let listed = settings::adapter_choices().map_err(|e| format!("{e:#}"))?;
                Some(named(&shown, listed, current)?)
            }
        };
        let saved = settings::save_vpn_lock(name.as_deref()).map_err(|e| e.to_string())?;
        Ok(lock_outcome(name.is_some(), &saved.worker))
    })
    .await
}

/// Asks the worker's one service which address it sees. It can take 10 s.
#[tauri::command]
pub async fn check_leak() -> Result<LeakAnswer, String> {
    run("Cannot check", || {
        match send(&load()?, &Request::LeakCheck)? {
            Response::LeakCheck(report) => Ok(leak_answer(&report)),
            _ => Err(UNEXPECTED.to_owned()),
        }
    })
    .await
}

/// The adapter of the lock and whether all traffic is held. An older worker cannot say, so the file does.
fn present_lock(config: &Config) -> (Option<String>, bool) {
    match send(config, &Request::Network) {
        Ok(Response::Network(status)) => (
            status.vpn_adapter,
            matches!(status.state, NetworkState::Held { .. }),
        ),
        _ => (config.vpn_adapter.clone(), false),
    }
}

/// The list as the page shows it. A locked adapter that Windows does not list is there as not connected.
fn adapters(listed: Vec<AdapterChoice>, current: Option<&str>) -> Vec<Adapter> {
    let missing = current
        .filter(|name| listed.iter().all(|choice| choice.name != *name))
        .map(|name| Adapter {
            name: printable(name),
            kind: None,
            connected: false,
            problem: None,
        });
    listed
        .into_iter()
        .map(|choice| Adapter {
            name: printable(&choice.name),
            kind: Some(choice.kind),
            connected: choice.connected,
            problem: choice
                .problem
                .filter(|_| choice.connected)
                .map(|problem| sentence(&problem)),
        })
        .chain(missing)
        .collect()
}

/// The adapter that the page means by the name it was shown.
fn named(
    shown: &str,
    listed: Vec<AdapterChoice>,
    current: Option<String>,
) -> Result<String, String> {
    listed
        .into_iter()
        .map(|choice| choice.name)
        .chain(current)
        .find(|name| printable(name) == shown)
        .ok_or_else(|| "there is no adapter of that name".to_owned())
}

/// The library's words as a sentence of their own.
pub fn sentence(words: &str) -> String {
    let words = one_line(words);
    let mut rest = words.chars();
    let Some(first) = rest.next() else {
        return words;
    };
    let end = if words.ends_with(['.', '!', '?']) {
        ""
    } else {
        "."
    };
    format!("{}{}{end}", first.to_uppercase(), rest.as_str())
}

fn lock_outcome(locking: bool, update: &LockUpdate) -> Outcome {
    const OFF: &str = "The VPN lock is off: downloads use the normal connection.";
    let shown = |sentence: &str| Outcome {
        stays: false,
        sentence: sentence.to_owned(),
    };
    let stays = |words: String| Outcome {
        stays: true,
        sentence: sentence(&words),
    };
    match update {
        LockUpdate::Active(status) => match &status.state {
            NetworkState::Open => shown(OFF),
            NetworkState::Locked { dns: true } => {
                shown("The VPN lock is saved: all traffic uses the chosen adapter.")
            }
            NetworkState::Locked { dns: false } => stays(
                "the VPN lock is saved, but this adapter names no DNS server. Magnet cannot look up \
                 trackers or websites through it, so downloads may not start"
                    .to_owned(),
            ),
            // The bar over the list says it.
            NetworkState::Held { reason } => shown(&sentence(&format!(
                "the VPN lock is saved, downloads wait: {reason}"
            ))),
        },
        LockUpdate::NoWorker => shown("Saved. The next background worker uses it."),
        // It never had a lock, so it already does what was asked.
        LockUpdate::OlderWorker if !locking => shown(OFF),
        LockUpdate::OlderWorker => stays(
            "saved, but the running worker is older: downloads still use the normal connection \
             until it restarts"
                .to_owned(),
        ),
        LockUpdate::NotTaken(problem) if locking => stays(format!(
            "saved, but the worker did not take the lock and may still use the normal connection: \
             {problem}"
        )),
        LockUpdate::NotTaken(problem) => stays(format!(
            "saved, but the worker did not take the change and may keep the old lock: {problem}"
        )),
    }
}

fn leak_answer(report: &LeakReport) -> LeakAnswer {
    let service = one_line(&report.service);
    let seen = |sighting: &Sighting| match sighting {
        Sighting::Seen(address) => address.to_string(),
        Sighting::Unknown(reason) => format!("no address ({})", one_line(reason)),
    };
    let locked = report.locked.as_ref().map(seen).unwrap_or_default();
    let normal = seen(&report.normal);
    let (tone, title, text) = match report.verdict {
        LeakVerdict::Hidden => (
            Tone::Done,
            "Your address is hidden",
            format!("{service} sees {locked}, not {normal}."),
        ),
        LeakVerdict::Exposed => (
            Tone::Held,
            "Your address is not hidden",
            format!("{service} sees {locked} through the lock and over the normal connection."),
        ),
        LeakVerdict::Unknown => (
            Tone::Plain,
            "The lock works, but there is nothing to compare with",
            format!(
                "{service} sees {locked} through the lock, and over the normal connection {normal}."
            ),
        ),
        LeakVerdict::NoConnection => (
            Tone::Held,
            "Nothing came through the lock",
            format!("Through the lock {service} saw {locked}."),
        ),
        LeakVerdict::Off => (
            Tone::Plain,
            "There is no VPN lock",
            format!("Over the normal connection {service} sees {normal}."),
        ),
    };
    LeakAnswer { tone, title, text }
}

#[cfg(test)]
mod tests;
