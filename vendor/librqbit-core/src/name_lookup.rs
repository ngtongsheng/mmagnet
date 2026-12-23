//! Host-defined name lookup for UDP trackers and DHT start-up.
//!
//! HTTP is not covered: the host gives the session an HTTP client with its own resolver.
use std::{
    fmt,
    future::Future,
    io,
    net::{IpAddr, SocketAddr},
    pin::Pin,
    sync::Arc,
};

type Lookup = Pin<Box<dyn Future<Output = io::Result<Vec<SocketAddr>>> + Send>>;

/// Turns a host name and a port into addresses. Cheap to clone.
#[derive(Clone)]
pub struct NameLookup(Arc<dyn Fn(String, u16) -> Lookup + Send + Sync>);

impl NameLookup {
    pub fn new<F>(lookup: impl Fn(String, u16) -> F + Send + Sync + 'static) -> Self
    where
        F: Future<Output = io::Result<Vec<SocketAddr>>> + Send + 'static,
    {
        Self(Arc::new(move |host, port| Box::pin(lookup(host, port))))
    }

    /// The resolver of the operating system, which may use any network adapter.
    pub fn system() -> Self {
        Self::new(|host, port| async move {
            Ok(tokio::net::lookup_host((host, port)).await?.collect())
        })
    }

    /// The lookup for a socket. One that is bound to a network adapter never gets the system
    /// resolver: without a lookup of its own, every name fails.
    pub fn for_socket(given: Option<Self>, bound: bool) -> Self {
        match given {
            Some(lookup) => lookup,
            None if bound => Self::new(|_, _| async {
                Err(io::Error::other(
                    "no name lookup was given for the network adapter",
                ))
            }),
            None => Self::system(),
        }
    }

    /// An IP address is returned as it is.
    pub async fn lookup(&self, host: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
        match host.parse::<IpAddr>() {
            Ok(ip) => Ok(vec![(ip, port).into()]),
            Err(_) => (self.0)(host.to_owned(), port).await,
        }
    }

    /// Takes `host:port`.
    pub async fn lookup_host_port(&self, address: &str) -> io::Result<Vec<SocketAddr>> {
        if let Ok(address) = address.parse() {
            return Ok(vec![address]);
        }
        let (host, port) = address
            .rsplit_once(':')
            .and_then(|(host, port)| Some((host, port.parse().ok()?)))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "expected host:port"))?;
        self.lookup(host, port).await
    }
}

impl fmt::Debug for NameLookup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("NameLookup").finish_non_exhaustive()
    }
}
