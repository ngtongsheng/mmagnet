//! The network adapter that all traffic of a session is held to.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use anyhow::{Context, bail};
use librqbit_core::name_lookup::NameLookup;
use librqbit_dualstack_sockets::{Adapter, BindDevice};

use super::names;
use crate::safety::addresses::AddressRule;

const DNS_PORT: u16 = 53;

/// One adapter, as it was when the list of adapters was read.
pub struct Route {
    adapter: Adapter,
    device: BindDevice,
    sources: Sources,
    names: NameLookup,
}

impl Route {
    /// HTTP is held to the adapter by its address alone, so Windows must not send as a weak host
    /// there: see [`Adapter::weak_host_send`].
    pub fn new(adapter: &Adapter) -> anyhow::Result<Self> {
        let servers = adapter.dns_servers.iter();
        let servers: Vec<_> = servers.map(|ip| (*ip, DNS_PORT).into()).collect();
        Self::with_dns_servers(adapter, &servers)
    }

    pub(super) fn with_dns_servers(
        adapter: &Adapter,
        servers: &[SocketAddr],
    ) -> anyhow::Result<Self> {
        let sources = Sources::new(&adapter.addresses);
        if sources.first().is_none() {
            bail!("the network adapter has no usable address");
        }
        let device = BindDevice::try_from(adapter).context("cannot use the network adapter")?;
        let names = names::through(&device, sources, servers)?;
        Ok(Self {
            adapter: adapter.clone(),
            device,
            sources,
            names,
        })
    }

    /// HTTP from this route uses IPv6, also where the adapter has IPv4. Names are still asked at
    /// every DNS server of the adapter. The adapter must have an IPv6 address.
    pub(super) fn without_ipv4(mut self) -> Self {
        self.sources.v4 = None;
        self
    }

    /// The adapter's name.
    pub(super) fn adapter(&self) -> &str {
        &self.adapter.name
    }

    /// Without a DNS server that the adapter can reach, no name resolves.
    pub(super) fn has_dns(&self) -> bool {
        let mut servers = self.adapter.dns_servers.iter();
        servers.any(|server| self.sources.towards(*server).is_some())
    }

    /// Whether the route still leads through this adapter as it is now. More addresses of a family
    /// that the route has are no change, a first one of the other family is.
    pub(super) fn fits(&self, now: &Adapter) -> bool {
        let then = &self.adapter;
        (then.index_v4, then.index_v6) == (now.index_v4, now.index_v6)
            && then.dns_servers == now.dns_servers
            && self.sources.are_among(&now.addresses)
    }

    pub(super) fn device(&self) -> &BindDevice {
        &self.device
    }

    pub(super) fn sources(&self) -> Sources {
        self.sources
    }

    pub(super) fn names(&self) -> &NameLookup {
        &self.names
    }
}

/// The adapter's own addresses, at most one of each IP family.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sources {
    v4: Option<Ipv4Addr>,
    v6: Option<Ipv6Addr>,
}

impl Sources {
    fn new(addresses: &[IpAddr]) -> Self {
        let v4 = addresses.iter().find_map(|address| match address {
            IpAddr::V4(ip) => Some(*ip),
            IpAddr::V6(_) => None,
        });
        let v6 = addresses.iter().filter_map(|address| match address {
            IpAddr::V6(ip) => Some(*ip),
            IpAddr::V4(_) => None,
        });
        Self {
            v4,
            // Private addresses do not reach the internet if there is a public one too.
            v6: v6.min_by_key(Ipv6Addr::is_unique_local),
        }
    }

    /// Whether these are still addresses of the adapter, and it has no other IP family.
    fn are_among(self, addresses: &[IpAddr]) -> bool {
        let same = |own: Option<IpAddr>, is_family: fn(&IpAddr) -> bool| match own {
            Some(own) => addresses.contains(&own),
            None => !addresses.iter().any(is_family),
        };
        same(self.v4.map(IpAddr::V4), IpAddr::is_ipv4)
            && same(self.v6.map(IpAddr::V6), IpAddr::is_ipv6)
    }

    /// The HTTP client can be held to one address only, and so to one family.
    pub(super) fn for_http(self) -> Self {
        Self {
            v6: self.v6.filter(|_| self.v4.is_none()),
            ..self
        }
    }

    pub(super) fn first(self) -> Option<IpAddr> {
        self.v4.map(IpAddr::V4).or(self.v6.map(IpAddr::V6))
    }

    /// The address to reach `target` from. `None` if the adapter lacks the family, and for an IPv4
    /// address written as IPv6, whose family depends on the socket.
    pub(super) fn towards(self, target: IpAddr) -> Option<IpAddr> {
        match target {
            IpAddr::V4(_) => self.v4.map(IpAddr::V4),
            IpAddr::V6(ip) if ip.to_ipv4_mapped().is_some() => None,
            IpAddr::V6(_) => self.v6.map(IpAddr::V6),
        }
    }
}

/// `rule`, and only addresses that `sources` can reach. Without `sources` just `rule`.
pub(super) fn reachable(
    rule: AddressRule,
    sources: Option<Sources>,
) -> impl Fn(IpAddr) -> bool + Copy + Send + Sync + 'static {
    move |ip| rule(ip) && sources.is_none_or(|sources| sources.towards(ip).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources(addresses: &[&str]) -> Sources {
        let addresses: Vec<_> = addresses
            .iter()
            .map(|ip| ip.parse().expect("address"))
            .collect();
        Sources::new(&addresses)
    }

    #[test]
    fn only_families_that_the_adapter_has_are_reachable() {
        const V4: &str = "10.8.0.2";
        const V6: &str = "fd00::2";
        for (addresses, v4, v6, http_v4, http_v6) in [
            (&[V4][..], true, false, true, false),
            (&[V6], false, true, false, true),
            (&[V6, V4], true, true, true, false),
            (&[], false, false, false, false),
        ] {
            let sources = sources(addresses);
            for (sources, v4, v6) in [(sources, v4, v6), (sources.for_http(), http_v4, http_v6)] {
                let reaches = |ip: &str| {
                    let ip = ip.parse().expect("address");
                    reachable(|_| true, Some(sources))(ip)
                };
                assert_eq!(reaches("8.8.8.8"), v4, "{addresses:?}");
                assert_eq!(reaches("2606:4700::1111"), v6, "{addresses:?}");
                assert!(!reaches("::ffff:8.8.8.8"), "{addresses:?}");
            }
        }
    }

    #[test]
    fn a_second_address_of_a_family_is_no_change() {
        let is_unchanged = |before: &[&str], now: &[&str]| {
            let now: Vec<_> = now.iter().map(|ip| ip.parse().expect("address")).collect();
            sources(before).are_among(&now)
        };
        const V4: &str = "10.8.0.2";
        const V6: &str = "2001:db8::2";
        assert!(is_unchanged(&[V4, V6], &[V6, V4]));
        assert!(is_unchanged(&[V4, V6], &["2001:db8::3", V4, V6]));
        assert!(is_unchanged(&[V4, V6, "2001:db8::3"], &[V4, V6]));
        assert!(!is_unchanged(&[V4, V6], &[V4, "2001:db8::3"]));
        assert!(!is_unchanged(&[V4], &["10.8.0.3"]));
        assert!(!is_unchanged(&[V4, V6], &[V4]));
        assert!(!is_unchanged(&[V6], &[V6, V4]));
    }

    #[test]
    fn the_address_rule_holds_on_a_route_too() {
        let both = Some(sources(&["10.8.0.2", "fd00::2"]));
        let refused = reachable(|ip| ip.is_ipv6(), both);
        assert!(!refused("8.8.8.8".parse().expect("address")));
        assert!(refused("2606:4700::1111".parse().expect("address")));
    }

    #[test]
    fn a_public_ipv6_address_is_preferred() {
        let sources = sources(&["fd00::2", "2001:db8::2"]);
        assert_eq!(sources.first(), "2001:db8::2".parse().ok());
    }
}
