//! The HTTP client that asks trackers. It is built here only.

use std::net::IpAddr;

use anyhow::Context;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect::{Attempt, Policy};
use reqwest::{Client, Url};

use crate::safety::addresses::AddressRule;

const MAX_REDIRECTS: usize = 5;

/// A client that connects only to addresses that `rule` allows. Exception: an IP address in the
/// first URL of a request is the caller's to check, with [`permits`].
pub fn client(rule: AddressRule) -> anyhow::Result<Client> {
    let redirects = Policy::custom(move |attempt: Attempt| {
        match check_redirect(attempt.url(), attempt.previous(), rule) {
            Ok(()) => attempt.follow(),
            Err(problem) => attempt.error(problem),
        }
    });
    Client::builder()
        .user_agent(librqbit::client_name_and_version())
        // A proxy would look names up itself, unchecked.
        .no_proxy()
        .dns_resolver(CheckedDns { rule })
        .redirect(redirects)
        .build()
        .context("cannot build the HTTP client")
}

/// Whether a URL may be asked for, as far as that shows without a DNS lookup.
pub fn permits(url: &Url, rule: AddressRule) -> bool {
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
fn check_redirect(next: &Url, previous: &[Url], rule: AddressRule) -> Result<(), &'static str> {
    if previous.len() > MAX_REDIRECTS {
        return Err("too many redirects");
    }
    if previous.last().is_some_and(|url| url.scheme() == "https") && next.scheme() != "https" {
        return Err("redirect from https to http");
    }
    if !permits(next, rule) {
        return Err("redirect to a local address");
    }
    Ok(())
}

/// Looks a name up once and hands on only allowed addresses. The client connects to exactly those.
struct CheckedDns {
    rule: AddressRule,
}

impl Resolve for CheckedDns {
    fn resolve(&self, name: Name) -> Resolving {
        let rule = self.rule;
        Box::pin(async move {
            // The client puts in the port.
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let allowed: Vec<_> = found.filter(|address| rule(address.ip())).collect();
            if allowed.is_empty() {
                return Err(format!("{} has no public address", name.as_str()).into());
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
