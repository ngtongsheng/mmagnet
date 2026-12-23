//! Which address outsiders see, through the VPN lock and over the normal connection. One public
//! service is asked, and only when the user asks for the check.

use std::net::IpAddr;
use std::time::Duration;

use anyhow::{Context, bail};
use librqbit_dualstack_sockets::Adapter;
use reqwest::redirect::Policy;
use reqwest::{StatusCode, Url};

use super::ipc::{LeakReport, LeakVerdict, Sighting};
use super::route::Route;
use super::{Worker, http};
use crate::gate::scanner::Scanner;
use crate::safety::addresses::{AddressRule, is_public};

/// Every IP address is shorter than this as text.
const MAX_REPLY_BYTES: usize = 64;

/// A service that replies with the address it is asked from.
pub(super) struct Service {
    /// Reached over IPv4 only, and `v6` over IPv6 only.
    pub(super) v4: Url,
    pub(super) v6: Url,
    pub(super) https_only: bool,
    /// Which of the service's addresses may be contacted.
    pub(super) rule: AddressRule,
    /// For the whole reply.
    pub(super) patience: Duration,
}

impl Service {
    pub(super) fn ipify() -> Self {
        let url = |text: &str| Url::parse(text).expect("a valid URL");
        Self {
            v4: url("https://api.ipify.org"),
            v6: url("https://api6.ipify.org"),
            https_only: true,
            rule: is_public,
            patience: Duration::from_secs(10),
        }
    }

    fn url(&self, v4: bool) -> &Url {
        if v4 { &self.v4 } else { &self.v6 }
    }

    /// Without a `route` the question leaves like all traffic without a lock.
    async fn ask(&self, v4: bool, route: Option<&Route>) -> Sighting {
        match tokio::time::timeout(self.patience, self.request(v4, route)).await {
            Ok(Ok(address)) => Sighting::Seen(address),
            Ok(Err(e)) => Sighting::Unknown(format!("{e:#}")),
            Err(_) => Sighting::Unknown(format!("no reply within {} s", self.patience.as_secs())),
        }
    }

    async fn request(&self, v4: bool, route: Option<&Route>) -> anyhow::Result<IpAddr> {
        let client = http::builder(self.rule, route)?
            .redirect(Policy::none())
            .https_only(self.https_only)
            .build()
            .context("cannot build the HTTP client")?;
        let mut response = client.get(self.url(v4).clone()).send().await?;
        if response.status() != StatusCode::OK {
            bail!("the service answered with status {}", response.status());
        }
        let mut reply = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if reply.len() + chunk.len() > MAX_REPLY_BYTES {
                bail!("the reply is too long for an IP address");
            }
            reply.extend_from_slice(&chunk);
        }
        std::str::from_utf8(&reply)
            .ok()
            .and_then(|text| text.trim().parse::<IpAddr>().ok())
            .filter(|address| address.is_ipv4() == v4)
            .with_context(|| format!("the reply is not an {} address", family(v4)))
    }
}

fn family(v4: bool) -> &'static str {
    if v4 { "IPv4" } else { "IPv6" }
}

/// The connected adapter with a gateway and the lowest metric, other than the locked one. With weak
/// host send its question could leave through the VPN.
fn normal_adapter(adapters: Vec<Adapter>, locked: &str, v4: bool) -> Option<Adapter> {
    adapters
        .into_iter()
        .filter(|a| a.name != locked && a.connected && a.has_gateway && !a.weak_host_send)
        .filter(|a| a.addresses.iter().any(|address| address.is_ipv4() == v4))
        .min_by_key(|a| a.metric)
}

fn verdict(locked: Option<&Sighting>, normal: &Sighting) -> LeakVerdict {
    match (locked, normal) {
        (None, _) => LeakVerdict::Off,
        (Some(Sighting::Unknown(_)), _) => LeakVerdict::NoConnection,
        (Some(Sighting::Seen(_)), Sighting::Unknown(_)) => LeakVerdict::Unknown,
        (Some(Sighting::Seen(locked)), Sighting::Seen(normal)) if locked == normal => {
            LeakVerdict::Exposed
        }
        (Some(Sighting::Seen(_)), Sighting::Seen(_)) => LeakVerdict::Hidden,
    }
}

impl<S: Scanner + 'static> Worker<S> {
    pub(super) async fn check_leak(&self) -> LeakReport {
        let line = self.torrents.line();
        let route = line.route();
        let vpn_adapter = match route {
            Some(route) => Some(route.adapter().to_owned()),
            None => self.network().vpn_adapter,
        };
        // The family that HTTP uses on the route.
        let source = route.and_then(|route| route.sources().for_http().first());
        let v4 = source.is_none_or(|address| address.is_ipv4());
        let service = &self.leak_service;
        let (locked, normal) = tokio::select! {
            // First, so that a held line asks nobody.
            biased;
            () = line.refused() => {
                let held = line.held().unwrap_or_default().to_owned();
                let not_asked = "not asked: all traffic is held".to_owned();
                (Some(Sighting::Unknown(held)), Sighting::Unknown(not_asked))
            }
            seen = async {
                match route {
                    None => (None, service.ask(v4, None).await),
                    Some(route) => {
                        let (locked, normal) = tokio::join!(
                            service.ask(v4, Some(route)),
                            self.ask_normally(route.adapter(), v4),
                        );
                        (Some(locked), normal)
                    }
                }
            } => seen,
        };
        LeakReport {
            service: service.url(v4).host_str().unwrap_or_default().to_owned(),
            vpn_adapter,
            verdict: verdict(locked.as_ref(), &normal),
            locked,
            normal,
        }
    }

    /// Asks past the lock, over the normal connection. Nothing else may use that route.
    async fn ask_normally(&self, locked: &str, v4: bool) -> Sighting {
        match self.normal_route(locked, v4).await {
            Ok(route) => self.leak_service.ask(v4, Some(&route)).await,
            Err(e) => Sighting::Unknown(format!("{e:#}")),
        }
    }

    async fn normal_route(&self, locked: &str, v4: bool) -> anyhow::Result<Route> {
        let adapters = self.vpn.adapters().await?;
        let adapter = normal_adapter(adapters, locked, v4).with_context(|| {
            let family = family(v4);
            format!("no other connected network adapter has a gateway and an {family} address")
        })?;
        let route = Route::new(&adapter)?;
        Ok(if v4 { route } else { route.without_ipv4() })
    }
}
