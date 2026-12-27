//! Holds all traffic to the network adapter that the user chose, and all jobs while it is away.

use std::convert::Infallible;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow};
use librqbit_dualstack_sockets::{Adapter, Error, adapters};

use super::ipc::{Failure, NetworkState, NetworkStatus};
use super::route::Route;
use super::torrent::{Access, Line};
use super::{Worker, invalid, lock};
use crate::config::Config;
use crate::gate::scanner::Scanner;

/// How often the worker looks at the adapters. Sockets stay on their adapter between two looks.
const LOOK_INTERVAL: Duration = Duration::from_secs(1);
const CHANGING: &str = "the network is just changing, try again in a moment";

type Source<T> = Arc<dyn Fn() -> anyhow::Result<T> + Send + Sync>;

/// Where the worker learns about the lock. Tests put in stand-ins.
pub struct VpnSources {
    pub adapters: Source<Vec<Adapter>>,
    /// Reads `vpn_adapter` from the settings.
    pub chosen: Source<Option<String>>,
}

impl VpnSources {
    pub fn this_pc() -> Self {
        Self {
            adapters: Arc::new(|| {
                adapters().map_err(|e| match e {
                    Error::BindDeviceNotSupported => {
                        anyhow!("the VPN lock is not supported on this system")
                    }
                    e => anyhow!("the network adapters cannot be listed: {e}"),
                })
            }),
            chosen: Arc::new(|| Ok(Config::load()?.vpn_adapter)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum VpnLock {
    /// The setting could not be read, so there may be a lock.
    Unknown,
    Off,
    On(String),
}

impl From<Option<String>> for VpnLock {
    fn from(adapter: Option<String>) -> Self {
        adapter.map_or(Self::Off, Self::On)
    }
}

pub(super) struct Vpn {
    sources: VpnSources,
    lock: Mutex<VpnLock>,
    /// Held while the network changes, so one change ends before the next begins.
    changing: tokio::sync::Mutex<()>,
    /// A transfer found its network gone and ended before the next look at the adapters.
    interrupted: AtomicBool,
}

impl Vpn {
    /// Reads the setting. The caller must listen for clients already: a lock that is set from now on
    /// arrives as a request.
    pub(super) async fn new(sources: VpnSources) -> (Self, Access) {
        let vpn = Self {
            sources,
            lock: Mutex::new(VpnLock::Unknown),
            changing: tokio::sync::Mutex::new(()),
            interrupted: AtomicBool::new(false),
        };
        let (chosen, adapter) = vpn.find(VpnLock::Unknown).await;
        *lock(&vpn.lock) = chosen;
        (vpn, adapter.and_then(access))
    }

    /// The adapter to use, if there is a lock, or why there is none to use. Reads the setting again
    /// if it is unknown.
    async fn find(&self, wanted: VpnLock) -> (VpnLock, Result<Option<Adapter>, String>) {
        let known = match wanted {
            VpnLock::Unknown => match ask(&self.sources.chosen).await {
                Ok(chosen) => chosen.into(),
                Err(e) => {
                    let reason = format!("the setting `vpn_adapter` cannot be read: {e:#}");
                    return (VpnLock::Unknown, Err(reason));
                }
            },
            known => known,
        };
        let adapter = match &known {
            VpnLock::On(name) => self.usable(name).await.map(Some),
            VpnLock::Unknown | VpnLock::Off => Ok(None),
        };
        (known, adapter)
    }

    /// The adapters of this PC, as they are now.
    pub(super) async fn adapters(&self) -> anyhow::Result<Vec<Adapter>> {
        ask(&self.sources.adapters).await
    }

    async fn usable(&self, name: &str) -> Result<Adapter, String> {
        let adapters = self.adapters().await;
        pick(name, adapters.map_err(|e| format!("{e:#}"))?)
    }
}

/// Windows may take a while to answer.
async fn ask<T: Send + 'static>(source: &Source<T>) -> anyhow::Result<T> {
    let source = source.clone();
    tokio::task::spawn_blocking(move || source())
        .await
        .context("internal error")?
}

fn pick(name: &str, adapters: Vec<Adapter>) -> Result<Adapter, String> {
    let adapter = adapters
        .into_iter()
        .find(|adapter| adapter.name == name && adapter.connected)
        .ok_or_else(|| not_connected(name))?;
    unusable(&adapter).map_or(Ok(adapter), Err)
}

/// Why traffic cannot be held to this adapter now.
pub(crate) fn unusable(adapter: &Adapter) -> Option<String> {
    let name = &adapter.name;
    if !adapter.connected {
        return Some(not_connected(name));
    }
    if adapter.addresses.is_empty() {
        return Some(format!("the VPN adapter {name:?} has no address"));
    }
    adapter.weak_host_send.then(|| {
        format!(
            "the VPN adapter {name:?} cannot be used: with \"weak host send\" turned on, Windows \
             may send its traffic through another adapter"
        )
    })
}

fn not_connected(name: &str) -> String {
    format!("the VPN adapter {name:?} is not connected")
}

fn access(adapter: Option<Adapter>) -> Access {
    let route = adapter.as_ref().map(Route::new).transpose();
    route.map_err(|e| format!("{e:#}"))
}

impl<S: Scanner + 'static> Worker<S> {
    /// Answers once nothing uses the old network any more and the state of the new one is known.
    pub(super) async fn set_vpn_lock(
        self: &Arc<Self>,
        adapter: Option<String>,
    ) -> Result<NetworkStatus, Failure> {
        if adapter.as_ref().is_some_and(|name| name.trim().is_empty()) {
            return Err(invalid("the name of the VPN adapter is empty"));
        }
        let wanted = VpnLock::from(adapter);
        let _changing = self.vpn.changing.lock().await;
        let is_new = *lock(&self.vpn.lock) != wanted;
        if is_new {
            // No notification: the user is the one who changes the network.
            self.follow(wanted).await;
        }
        Ok(self.network())
    }

    pub(super) fn network(&self) -> NetworkStatus {
        let chosen = lock(&self.vpn.lock);
        let line = self.torrents.line();
        let state = match (line.held(), line.route()) {
            (Some(reason), _) => NetworkState::Held {
                reason: reason.to_owned(),
            },
            (None, Some(route)) => NetworkState::Locked {
                dns: route.has_dns(),
            },
            (None, None) => NetworkState::Open,
        };
        NetworkStatus {
            vpn_adapter: match &*chosen {
                VpnLock::On(name) => Some(name.clone()),
                VpnLock::Unknown | VpnLock::Off => None,
            },
            state,
        }
    }

    pub(super) async fn watch_network(self: &Arc<Self>) -> Infallible {
        loop {
            tokio::time::sleep(LOOK_INTERVAL).await;
            let _changing = self.vpn.changing.lock().await;
            let chosen = lock(&self.vpn.lock).clone();
            if chosen != VpnLock::Off
                && let Some(reason) = self.follow(chosen).await
            {
                self.notices.vpn_lost(&reason, Instant::now());
            }
        }
    }

    /// Whether a transfer on this line ended because its network is gone. If so, nothing starts on
    /// the line any more, and the next look replaces it.
    pub(super) async fn has_lost_network(&self, line: &Line) -> bool {
        if line.held().is_none()
            && let Some(route) = line.route()
        {
            match self.vpn.usable(route.adapter()).await {
                Ok(adapter) if route.fits(&adapter) => {}
                Ok(_) => line.refuse(CHANGING),
                Err(reason) => line.refuse(&reason),
            }
            if line.held().is_some() {
                self.vpn.interrupted.store(true, Ordering::Relaxed);
            }
        }
        line.held().is_some()
    }

    /// Looks at the adapters and changes the network if it is not the wanted one. The caller holds
    /// `changing`. Returns what [`Self::change_network`] does.
    async fn follow(self: &Arc<Self>, wanted: VpnLock) -> Option<String> {
        let (chosen, adapter) = self.vpn.find(wanted).await;
        let line = self.torrents.line();
        let same_lock = *lock(&self.vpn.lock) == chosen;
        let fits = match (&adapter, line.route()) {
            (Ok(Some(adapter)), Some(route)) => route.fits(adapter),
            (Ok(None), None) => true,
            _ => false,
        };
        if same_lock && fits && line.held().is_none() {
            return None;
        }
        let access = adapter.and_then(access);
        // A line with a route was refused by a transfer, and its session is still to be closed.
        if let Err(reason) = &access
            && same_lock
            && line.route().is_none()
            && line.held() == Some(reason)
        {
            return None;
        }
        drop(line);
        self.change_network(chosen, access).await
    }

    /// If this stopped running transfers and left the network held, returns why it is held.
    async fn change_network(self: &Arc<Self>, chosen: VpnLock, access: Access) -> Option<String> {
        let running;
        let reason = access.as_ref().err().map_or(CHANGING, String::as_str);
        let old = {
            // Whoever starts a transfer holds this lock, so all that use the old line are known.
            let transfers = lock(&self.transfers);
            running = !transfers.is_empty();
            let mut current = lock(&self.vpn.lock);
            *current = chosen;
            self.torrents.replace(Err(reason.to_owned()))
        };
        old.refuse(reason);
        self.all_transfers_ended().await;
        let interrupted = self.vpn.interrupted.swap(false, Ordering::Relaxed) || running;
        old.close().await;
        match access {
            Ok(route) => {
                self.torrents.replace(Ok(route));
                self.start_transfers();
                None
            }
            Err(reason) => interrupted.then_some(reason),
        }
    }

    async fn all_transfers_ended(&self) {
        loop {
            let ended = self.transfer_ended.notified();
            if lock(&self.transfers).is_empty() {
                return;
            }
            ended.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter() -> Adapter {
        Adapter {
            name: "vpn".to_owned(),
            if_type: 53,
            description: String::new(),
            index_v4: None,
            index_v6: None,
            connected: true,
            addresses: vec!["10.8.0.2".parse().expect("address")],
            dns_servers: Vec::new(),
            has_gateway: false,
            metric: 0,
            loopback: false,
            weak_host_send: false,
        }
    }

    #[test]
    fn only_a_connected_adapter_with_an_address_and_strong_host_send_is_usable() {
        assert_eq!(pick("vpn", vec![adapter()]), Ok(adapter()));
        let renamed = |adapter: &mut Adapter| adapter.name = "VPN 2".to_owned();
        type Change = fn(&mut Adapter);
        let cases: [(Change, &str); 4] = [
            (renamed, "not connected"),
            (|adapter| adapter.connected = false, "not connected"),
            (|adapter| adapter.addresses.clear(), "no address"),
            (|adapter| adapter.weak_host_send = true, "weak host send"),
        ];
        for (change, expected) in cases {
            let mut changed = adapter();
            change(&mut changed);
            let reason = pick("vpn", vec![changed]).expect_err(expected);
            assert!(reason.contains(expected), "{reason}");
        }
    }
}
