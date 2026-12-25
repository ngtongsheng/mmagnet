//! The HTTP client that asks trackers, web seeds and the servers of links. It is built here only.

use std::net::IpAddr;
use std::time::Duration;

use anyhow::Context;
use librqbit_core::name_lookup::NameLookup;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect::{Attempt, Policy};
use reqwest::{Certificate, Client, ClientBuilder, Url};
use webpki_root_certs::TLS_SERVER_ROOT_CERTS;

use super::route::{Route, reachable};
use crate::safety::addresses::AddressRule;

const MAX_REDIRECTS: usize = 5;
/// Idle connections close within 5 s. The client looks for them only once per timeout, so one can
/// stay open for twice this long.
const IDLE_TIMEOUT: Duration = Duration::from_millis(2_500);

/// A client that connects only to addresses that `rule` allows. Exception: an IP address in the
/// first URL of a request is the caller's to check, with [`permits`].
///
/// With a `route`, everything leaves through its adapter. The client can be held to one address
/// only, so it connects to one IP family: the one of [`Sources::for_http`].
///
/// [`Sources::for_http`]: super::route::Sources::for_http
pub fn client(rule: AddressRule, route: Option<&Route>) -> anyhow::Result<Client> {
    let builder = builder(rule, route)?.redirect(redirects(rule, route));
    builder.build().context("cannot build the HTTP client")
}

/// [`client`] for the file behind a link of the user. No site learns the link from another one, and
/// the bytes come as the server stores them.
pub fn file_client(
    rule: AddressRule,
    route: Option<&Route>,
    https_only: bool,
) -> anyhow::Result<Client> {
    builder(rule, route)?
        .redirect(redirects(rule, route))
        .https_only(https_only)
        .referer(false)
        .no_gzip()
        .no_brotli()
        .no_zstd()
        .no_deflate()
        .build()
        .context("cannot build the HTTP client")
}

fn redirects(rule: AddressRule, route: Option<&Route>) -> Policy {
    let followed = reachable(rule, route.map(|route| route.sources().for_http()));
    Policy::custom(move |attempt: Attempt| {
        match check_redirect(attempt.url(), attempt.previous(), followed) {
            Ok(()) => attempt.follow(),
            Err(problem) => attempt.error(problem),
        }
    })
}

/// [`client`] before anything is said about redirects.
pub fn builder(rule: AddressRule, route: Option<&Route>) -> anyhow::Result<ClientBuilder> {
    let sources = route.map(|route| route.sources().for_http());
    let rule = reachable(rule, sources);
    let mut builder = Client::builder()
        .user_agent(librqbit::client_name_and_version())
        // A proxy would look names up itself, unchecked.
        .no_proxy()
        // A paused job must not stay connected.
        .pool_idle_timeout(IDLE_TIMEOUT)
        .dns_resolver(CheckedDns {
            lookup: route.map_or_else(NameLookup::system, |route| route.names().clone()),
            rule,
        });
    if let Some(sources) = sources {
        builder = builder
            .local_address(sources.first())
            // Windows would ask the certificate's issuer whether it was revoked, and fetch missing
            // certificates, through any adapter.
            .tls_certs_only(built_in_roots()?);
    }
    Ok(builder)
}

fn built_in_roots() -> anyhow::Result<Vec<Certificate>> {
    TLS_SERVER_ROOT_CERTS
        .iter()
        .map(|root| Certificate::from_der(root).context("bad built-in root certificate"))
        .collect()
}

/// Whether a URL may be asked for, as far as that shows without a DNS lookup.
pub fn permits(url: &Url, rule: impl Fn(IpAddr) -> bool) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    if url.port_or_known_default() == Some(0) {
        return false;
    }
    // Never handed to the resolver, unlike a name.
    let literal = host.trim_start_matches('[').trim_end_matches(']');
    literal.parse::<IpAddr>().map_or(true, rule)
}

/// `previous` starts with the URL that was asked for. reqwest itself refuses other schemes than
/// http and https.
fn check_redirect(
    next: &Url,
    previous: &[Url],
    rule: impl Fn(IpAddr) -> bool,
) -> Result<(), &'static str> {
    if previous.len() > MAX_REDIRECTS {
        return Err("too many redirects");
    }
    if previous.last().is_some_and(|url| url.scheme() == "https") && next.scheme() != "https" {
        return Err("redirect from https to http");
    }
    if !permits(next, rule) {
        return Err("redirect to an address that may not be contacted");
    }
    Ok(())
}

/// Looks a name up once and hands on only allowed addresses. The client connects to exactly those.
struct CheckedDns<R> {
    lookup: NameLookup,
    rule: R,
}

impl<R: Fn(IpAddr) -> bool + Copy + Send + Sync + 'static> Resolve for CheckedDns<R> {
    fn resolve(&self, name: Name) -> Resolving {
        let rule = self.rule;
        let lookup = self.lookup.clone();
        Box::pin(async move {
            // The client puts in the port.
            let mut allowed = lookup.lookup(name.as_str(), 0).await?;
            allowed.retain(|address| rule(address.ip()));
            if allowed.is_empty() {
                return Err(
                    format!("{} has no address that may be contacted", name.as_str()).into(),
                );
            }
            Ok(Box::new(allowed.into_iter()) as Addrs)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::safety::addresses::is_public;

    fn url(text: &str) -> Url {
        text.parse().expect(text)
    }

    #[test]
    fn an_ip_address_in_a_url_is_checked_however_it_is_written() {
        for text in [
            "http://127.0.0.1/a",
            "http://127.1/a",
            "http://2130706433/a",
            "http://0x7f.0.0.1./a",
            "https://192.168.1.1:8443/a",
            "http://[::1]:80/a",
            "http://[::ffff:10.0.0.1]/a",
            "udp://127.0.0.1:80",
            "udp://[fe80::1]:80",
            "http://8.8.8.8:0/a",
            "http://tracker.example:0/a",
        ] {
            assert!(!permits(&url(text), is_public), "{text}");
        }
        for text in [
            "http://8.8.8.8/a",
            "https://[2606:4700::1111]/a",
            "http://tracker.example:8080/a",
            "udp://tracker.example:80",
        ] {
            assert!(permits(&url(text), is_public), "{text}");
        }
    }

    #[test]
    fn redirects_are_limited() {
        let check = |next: &str, previous: &[&str]| {
            let previous: Vec<_> = previous.iter().map(|text| url(text)).collect();
            check_redirect(&url(next), &previous, is_public).is_ok()
        };
        let (http, https) = ("http://tracker.example/", "https://tracker.example/");
        assert!(check(http, &[http; 5]));
        assert!(!check(http, &[http; 6]));
        assert!(check(https, &[http]));
        assert!(check(https, &[https]));
        assert!(!check(http, &[https]));
        assert!(!check(http, &[http, https]));
        assert!(!check("http://10.0.0.1/", &[http]));
    }
}
