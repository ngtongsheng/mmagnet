//! Fetches the .torrent file that a link names. The link can come from anybody and its query can hold a private key,
//! so no message here quotes it or the server, and nothing is logged.

use std::time::Duration;

use reqwest::Url;

use super::Worker;
use super::http;
use super::ipc::{Failure, FailureKind, MAX_TORRENT_BYTES};
use super::route::{Route, reachable};
use super::torrent::{Metadata, MetadataError};
use crate::gate::scanner::Scanner;
use crate::safety::addresses::{AddressRule, is_public};

/// For every link that the user gives, to a .torrent file or to another one.
#[derive(Clone, Copy)]
pub(super) struct Rules {
    pub(super) address: AddressRule,
    pub(super) https_only: bool,
    /// For everything, from the request to the last byte.
    pub(super) patience: Duration,
}

impl Rules {
    pub(super) fn public() -> Self {
        Self {
            address: is_public,
            https_only: true,
            patience: Duration::from_secs(30),
        }
    }

    /// The link, if it may be asked for.
    pub(super) fn permitted(&self, link: &str, route: Option<&Route>) -> Result<Url, &'static str> {
        let url: Url = link.parse().map_err(|_| "that is not a link")?;
        if url.scheme() != "https" && (self.https_only || url.scheme() != "http") {
            return Err("only https links are fetched");
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err("a link with a user name is not fetched");
        }
        let sources = route.map(|route| route.sources().for_http());
        if !http::permits(&url, reachable(self.address, sources)) {
            return Err("the link's address may not be contacted");
        }
        Ok(url)
    }

    fn url(&self, link: &str, route: Option<&Route>) -> Result<Url, &'static str> {
        let url = self.permitted(link, route)?;
        if !url.path().to_ascii_lowercase().ends_with(".torrent") {
            return Err("the link does not name a .torrent file");
        }
        Ok(url)
    }

    async fn get(&self, link: &str, route: Option<&Route>) -> Result<Vec<u8>, Failure> {
        let url = self.url(link, route).map_err(refused)?;
        let client = http::client(self.address, route)
            .map_err(|_| failed("cannot build the HTTP client"))?;
        let mut answer = client.get(url).send().await.map_err(|e| {
            failed(if e.is_redirect() {
                "the server redirected to a place that may not be used"
            } else {
                "cannot reach the server"
            })
        })?;
        if !answer.status().is_success() {
            let status = answer.status().as_u16();
            return Err(failed(format!("the server answered with status {status}")));
        }
        let mut torrent = Vec::new();
        while let Some(piece) = answer
            .chunk()
            .await
            .map_err(|_| failed("the connection to the server broke off"))?
        {
            if torrent.len() + piece.len() > MAX_TORRENT_BYTES {
                return Err(refused("the .torrent file is too large"));
            }
            torrent.extend_from_slice(&piece);
        }
        // An unsafe torrent is still one: adding it shows why it is rejected.
        match Metadata::parse(torrent.clone()) {
            Err(MetadataError::Unavailable(_)) => {
                Err(failed("the server did not send a .torrent file"))
            }
            _ => Ok(torrent),
        }
    }
}

fn refused(problem: impl ToString) -> Failure {
    Failure::new(FailureKind::Refused, problem)
}

fn failed(problem: impl ToString) -> Failure {
    Failure::new(FailureKind::Failed, problem)
}

impl<S: Scanner + 'static> Worker<S> {
    pub(super) async fn fetch_torrent(&self, link: &str) -> Result<Vec<u8>, Failure> {
        let line = self.torrents.line();
        let rules = self.links;
        tokio::select! {
            // First, so that a held line asks nobody.
            biased;
            () = line.refused() => Err(failed(line.held().unwrap_or("all traffic is held"))),
            got = tokio::time::timeout(rules.patience, rules.get(link, line.route())) => {
                got.unwrap_or_else(|_| Err(failed("the server took too long")))
            }
        }
    }
}
