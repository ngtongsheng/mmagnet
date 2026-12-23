//! Looks names up at the DNS servers of one network adapter, with sockets that stay on it.

use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use anyhow::Context as _;
use hickory_resolver::Resolver;
use hickory_resolver::config::{
    ConnectionConfig, LookupIpStrategy, NameServerConfig, ResolveHosts, ResolverConfig,
    ResolverOpts,
};
use hickory_resolver::net::runtime::iocompat::AsyncIoTokioAsStd;
use hickory_resolver::net::runtime::{DnsUdpSocket, RuntimeProvider, TokioHandle, TokioTime};
use hickory_resolver::proto::rr::IntoName;
use hickory_resolver::proto::rr::domain::usage::LOCALHOST;
use librqbit_core::name_lookup::NameLookup;
use librqbit_dualstack_sockets::{BindDevice, BindOpts, ConnectOpts, UdpSocket, tcp_connect};
use tokio::io::ReadBuf;
use tokio::net::TcpStream;

use super::route::Sources;

/// For one question to one server.
const TIMEOUT: Duration = Duration::from_secs(3);
const RETRIES: usize = 1;

/// A lookup that asks only `servers`, and only through the adapter. Without a server that the
/// adapter can reach, every name fails.
pub(super) fn through(
    device: &BindDevice,
    sources: Sources,
    servers: &[SocketAddr],
) -> anyhow::Result<NameLookup> {
    let servers: Vec<_> = servers
        .iter()
        .filter(|server| sources.towards(server.ip()).is_some())
        .map(name_server)
        .collect();
    if servers.is_empty() {
        return Ok(NameLookup::new(|_, _| async {
            Err(io::Error::other("the network adapter has no DNS server"))
        }));
    }
    let sockets = AdapterSockets {
        device: device.clone(),
        sources,
        tasks: TokioHandle::default(),
    };
    let config = ResolverConfig::from_parts(None, Vec::new(), servers);
    let resolver = Resolver::builder_with_config(config, sockets)
        .with_options(options())
        .build()
        .context("cannot set up name lookups")?;
    Ok(NameLookup::new(move |host, port| {
        let resolver = resolver.clone();
        async move { resolve(&resolver, sources, &host, port).await }
    }))
}

fn name_server(address: &SocketAddr) -> NameServerConfig {
    let connections = [ConnectionConfig::udp(), ConnectionConfig::tcp()].map(|mut connection| {
        connection.port = address.port();
        connection
    });
    NameServerConfig::new(address.ip(), true, connections.into())
}

fn options() -> ResolverOpts {
    let mut options = ResolverOpts::default();
    options.timeout = TIMEOUT;
    options.attempts = RETRIES;
    options.ip_strategy = LookupIpStrategy::Ipv4AndIpv6;
    options.use_hosts_file = ResolveHosts::Never;
    // Ports that the resolver picks itself can make the Windows firewall ask the user.
    options.os_port_selection = true;
    options
}

async fn resolve(
    resolver: &Resolver<AdapterSockets>,
    sources: Sources,
    host: &str,
    port: u16,
) -> io::Result<Vec<SocketAddr>> {
    let mut name = host.into_name().map_err(io::Error::other)?;
    // As written, without trying it below other domains.
    name.set_fqdn(true);
    // The resolver would answer this one itself, with an address that no adapter leads to.
    if LOCALHOST.zone_of(&name) {
        return Err(io::Error::other("this computer is not behind the adapter"));
    }
    let found = resolver.lookup_ip(name).await.map_err(io::Error::other)?;
    let usable: Vec<_> = found
        .iter()
        .filter(|ip| sources.towards(*ip).is_some())
        .map(|ip| SocketAddr::new(ip, port))
        .collect();
    if usable.is_empty() {
        return Err(io::Error::other("no address that the adapter can reach"));
    }
    Ok(usable)
}

/// Opens the resolver's sockets on the adapter.
#[derive(Clone)]
struct AdapterSockets {
    device: BindDevice,
    sources: Sources,
    tasks: TokioHandle,
}

type Opening<S> = Pin<Box<dyn Future<Output = io::Result<S>> + Send>>;

impl RuntimeProvider for AdapterSockets {
    type Handle = TokioHandle;
    type Timer = TokioTime;
    type Udp = AdapterUdp;
    type Tcp = AsyncIoTokioAsStd<TcpStream>;

    fn create_handle(&self) -> TokioHandle {
        self.tasks.clone()
    }

    fn connect_tcp(
        &self,
        server: SocketAddr,
        _local: Option<SocketAddr>,
        patience: Option<Duration>,
    ) -> Opening<Self::Tcp> {
        let device = self.device.clone();
        Box::pin(async move {
            let options = ConnectOpts {
                bind_device: Some(&device),
                ..Default::default()
            };
            let connecting = tcp_connect(server, options);
            let stream = tokio::time::timeout(patience.unwrap_or(TIMEOUT), connecting)
                .await?
                .map_err(io::Error::other)?;
            Ok(AsyncIoTokioAsStd(stream))
        })
    }

    fn bind_udp(&self, local: SocketAddr, server: SocketAddr) -> Opening<AdapterUdp> {
        let sockets = self.clone();
        Box::pin(async move {
            let source = sockets
                .sources
                .towards(server.ip())
                .ok_or(io::ErrorKind::NetworkUnreachable)?;
            let options = BindOpts {
                device: Some(&sockets.device),
                ..Default::default()
            };
            // Two locks: the device, and the adapter's own address.
            UdpSocket::bind_udp((source, local.port()).into(), options)
                .map(AdapterUdp)
                .map_err(io::Error::other)
        })
    }
}

struct AdapterUdp(UdpSocket);

impl DnsUdpSocket for AdapterUdp {
    type Time = TokioTime;

    fn poll_recv_from(
        &self,
        context: &mut Context<'_>,
        buffer: &mut [u8],
    ) -> Poll<io::Result<(usize, SocketAddr)>> {
        let mut buffer = ReadBuf::new(buffer);
        self.0
            .socket()
            .poll_recv_from(context, &mut buffer)
            .map_ok(|sender| (buffer.filled().len(), sender))
    }

    fn poll_send_to(
        &self,
        context: &mut Context<'_>,
        packet: &[u8],
        target: SocketAddr,
    ) -> Poll<io::Result<usize>> {
        self.0.poll_send_to(context, packet, target)
    }
}
