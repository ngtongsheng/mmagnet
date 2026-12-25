//! `mmagnet vpn`: shows, sets, removes and checks the VPN lock.

use clap::Subcommand;
use mmagnet::config::Config;
use mmagnet::settings::{
    AdapterChoice, LockUpdate, SavedLock, adapter_choices, running_worker, save_vpn_lock,
};
use mmagnet::text::printable;
use mmagnet::worker::ipc::{Client, FailureKind, NetworkState, NetworkStatus, Request, Response};

use super::output::{Output, VpnReport};
use super::{CliError, ErrorCode, connect, load_config, save_failed, unavailable, unexpected};

#[derive(Debug, Subcommand)]
pub(super) enum VpnAction {
    /// List the network adapters that the lock can name
    List,
    /// Send all traffic through one adapter, or none; downloads wait while it is away
    Lock {
        /// The adapter's name, exactly as `vpn list` shows it
        name: String,
    },
    /// Remove the lock; downloads use the normal connection
    Unlock,
    /// Ask a public service which address it sees, through the lock and without it
    Check,
}

pub(super) fn run(action: Option<VpnAction>) -> Result<Output, CliError> {
    match action {
        None => show(),
        Some(VpnAction::List) => adapters().map(Output::Adapters),
        Some(VpnAction::Lock { name }) => lock(&name),
        Some(VpnAction::Unlock) => unlock(),
        Some(VpnAction::Check) => check(),
    }
}

fn adapters() -> Result<Vec<AdapterChoice>, CliError> {
    adapter_choices().map_err(|e| CliError::new(ErrorCode::Failed, printable(&format!("{e:#}"))))
}

/// Asks a worker that runs and never starts one.
fn show() -> Result<Output, CliError> {
    let config = load_config()?;
    let worker = match running_worker(&config).map_err(unavailable)? {
        Some(mut client) => match ask(&mut client, &Request::Network)? {
            Response::Network(status) => Some(status),
            other => return Err(unexpected(&other)),
        },
        None => None,
    };
    Ok(Output::Vpn(report(config, worker)))
}

/// What the running worker does counts; the file only says what the next one will do.
fn report(config: Config, worker: Option<NetworkStatus>) -> VpnReport {
    let saved = config.vpn_adapter;
    let Some(status) = worker else {
        return VpnReport {
            vpn_adapter: saved,
            state: None,
            note: None,
        };
    };
    let name = |adapter: &Option<String>| match adapter {
        Some(name) => format!("{name:?}"),
        None => "no lock".to_owned(),
    };
    let note = (status.vpn_adapter != saved).then(|| {
        format!(
            "config.toml says {}, but the running worker uses {}; `vpn lock` or `vpn unlock` \
             settles it",
            name(&saved),
            name(&status.vpn_adapter)
        )
    });
    VpnReport {
        vpn_adapter: status.vpn_adapter,
        state: Some(status.state),
        note,
    }
}

fn lock(name: &str) -> Result<Output, CliError> {
    let choices = adapters()?;
    let Some(choice) = choices.iter().find(|choice| choice.name == name) else {
        return Err(unknown_adapter(name, &choices));
    };
    // So that an invalid file is a failure, not a bad argument.
    load_config()?;
    let state = taken(save_vpn_lock(Some(name)).map_err(save_failed)?)?;
    let note = choice
        .problem
        .as_ref()
        .map(|problem| format!("{problem}; downloads wait until it can be used"));
    Ok(Output::Vpn(VpnReport {
        vpn_adapter: Some(name.to_owned()),
        state,
        note,
    }))
}

fn unknown_adapter(name: &str, choices: &[AdapterChoice]) -> CliError {
    let names: Vec<_> = choices
        .iter()
        .map(|choice| format!("\"{}\"", choice.name))
        .collect();
    CliError::new(
        ErrorCode::Usage,
        printable(&format!(
            "there is no network adapter \"{name}\". The adapters are: {}. Connect the VPN first: \
             some add their adapter only then",
            names.join(", ")
        )),
    )
}

fn unlock() -> Result<Output, CliError> {
    load_config()?;
    let state = taken(save_vpn_lock(None).map_err(save_failed)?)?;
    Ok(Output::Vpn(VpnReport {
        vpn_adapter: None,
        state,
        note: Some("downloads now use the normal connection".to_owned()),
    }))
}

/// The state of the running worker, if one runs. A lock that it does not keep to must not look like
/// success.
fn taken(saved: SavedLock) -> Result<Option<NetworkState>, CliError> {
    let locking = saved.config.vpn_adapter.is_some();
    let problem = match saved.worker {
        LockUpdate::Active(status) => return Ok(Some(status.state)),
        LockUpdate::NoWorker => return Ok(None),
        // It never had a lock, so it already does what was asked.
        LockUpdate::OlderWorker if !locking => return Ok(Some(NetworkState::Open)),
        LockUpdate::OlderWorker => format!("saved, but {OLDER_WORKER}"),
        LockUpdate::NotTaken(problem) if locking => format!(
            "saved, but the running worker did not take the lock: it may still use the normal \
             connection ({problem})"
        ),
        LockUpdate::NotTaken(problem) => format!(
            "saved, but the running worker did not take the change: it may still keep to the old \
             lock ({problem})"
        ),
    };
    Err(CliError::new(
        ErrorCode::WorkerUnavailable,
        printable(&problem),
    ))
}

const OLDER_WORKER: &str = "the running worker is an older version that does not know the VPN \
                            lock: it still uses the normal connection until it restarts";

fn ask(client: &mut Client, request: &Request) -> Result<Response, CliError> {
    client
        .request(request)
        .map_err(unavailable)?
        .map_err(|failure| {
            // These requests are valid, so only a worker that does not know them calls them that.
            if failure.kind == FailureKind::Invalid {
                CliError::new(ErrorCode::WorkerUnavailable, OLDER_WORKER)
            } else {
                failure.into()
            }
        })
}

fn check() -> Result<Output, CliError> {
    match ask(&mut connect()?, &Request::LeakCheck)? {
        Response::LeakCheck(report) => Ok(Output::LeakCheck(report)),
        other => Err(unexpected(&other)),
    }
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU32, NonZeroUsize};
    use std::path::PathBuf;

    use mmagnet::safety::allowlist::Allowlist;

    use super::*;

    fn config(vpn_adapter: Option<&str>) -> Config {
        Config {
            quarantine_dir: PathBuf::new(),
            output_dir: PathBuf::new(),
            state_dir: PathBuf::new(),
            allowlist: Allowlist::default(),
            upload_limit_kbps: NonZeroU32::MIN,
            download_limit_kbps: None,
            max_active: NonZeroUsize::MIN,
            keep_awake: true,
            vpn_adapter: vpn_adapter.map(str::to_owned),
        }
    }

    fn save(adapter: Option<&str>, worker: LockUpdate) -> Result<Option<NetworkState>, CliError> {
        taken(SavedLock {
            config: config(adapter),
            worker,
        })
    }

    #[test]
    fn a_lock_that_the_worker_did_not_take_is_exit_5_and_says_what_it_uses() {
        for worker in [
            LockUpdate::OlderWorker,
            LockUpdate::NotTaken("why".to_owned()),
        ] {
            let error = save(Some("vpn"), worker).expect_err("not taken");
            assert_eq!(error.code.exit_code(), 5);
            assert!(error.message.starts_with("saved"), "{}", error.message);
            assert!(
                error.message.contains("normal connection"),
                "{}",
                error.message
            );
        }
        let error = save(None, LockUpdate::NotTaken("why".to_owned())).expect_err("not taken");
        assert_eq!(error.code.exit_code(), 5);
        assert!(error.message.contains("old lock"), "{}", error.message);
        let older = save(None, LockUpdate::OlderWorker).expect("it has no lock");
        assert_eq!(older, Some(NetworkState::Open));
    }

    #[test]
    fn the_worker_counts_and_a_different_file_is_said() {
        let status = NetworkStatus {
            vpn_adapter: None,
            state: NetworkState::Open,
        };
        let differing = report(config(Some("vpn")), Some(status.clone()));
        assert_eq!(differing.vpn_adapter, None);
        let note = differing.note.expect("note");
        assert!(
            note.contains("\"vpn\"") && note.contains("no lock"),
            "{note}"
        );
        assert_eq!(report(config(None), Some(status)).note, None);
    }
}
