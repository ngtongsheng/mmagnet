//! Fetching the .torrent file that a link names.

use std::net::TcpListener;

use super::addresses::{ONLY_SECOND, redirect_to, tcp_server};
use super::vpn::{Pc, VPN};
use super::*;
use crate::worker::torrent_link::Rules;

fn answer(body: &[u8]) -> Vec<u8> {
    [&b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n"[..], body].concat()
}

/// The public rules, but the servers of this machine speak plain http.
fn local() -> Rules {
    Rules {
        address: |ip| ip.is_loopback(),
        https_only: false,
        patience: Duration::from_secs(20),
    }
}

impl Home {
    async fn start_fetching(&self, rules: Rules, vpn: VpnSources) {
        let mut opened = self
            .open_with(NO_THREAT, Network::Peers(Vec::new()), vpn)
            .await;
        Arc::get_mut(&mut opened.0).expect("not shared yet").links = rules;
        Self::serve(opened);
    }

    async fn fetch_link(&self, url: String) -> Reply {
        self.ask(Request::FetchTorrent { url }).await
    }

    /// Why a link was not fetched. It must not quote the link.
    async fn not_fetched(&self, url: String) -> (FailureKind, String) {
        let failure = self.fetch_link(url).await.expect_err("fetched");
        assert!(!failure.message.contains("secret"), "{}", failure.message);
        (failure.kind, failure.message)
    }
}

fn link_to(address: SocketAddr) -> String {
    format!("http://{address}/a.torrent?key=secret")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_good_link_gives_the_bytes_of_the_file() {
    bounded(async {
        let home = Home::new();
        let torrent = home.torrent("Show", &[("a.srt", "text")]).await;
        let (server, _visits) = tcp_server(Ipv4Addr::LOCALHOST, Some(answer(&torrent.bytes)));
        home.start_fetching(local(), no_vpn_lock()).await;
        let fetched = home.fetch_link(link_to(server)).await;
        assert_eq!(fetched, Ok(Response::Torrent(torrent.bytes)));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_a_slow_and_a_wrong_answer_are_refused() {
    bounded(async {
        let home = Home::new();
        let large = answer(&vec![b'd'; ipc::MAX_TORRENT_BYTES + 1]);
        let (large, _visits) = tcp_server(Ipv4Addr::LOCALHOST, Some(large));
        let page = answer(b"<html>secret</html>");
        let (page, _visits) = tcp_server(Ipv4Addr::LOCALHOST, Some(page));
        // Connections wait here and are never answered.
        let silent = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("listen");
        let rules = Rules {
            patience: Duration::from_secs(5),
            ..local()
        };
        home.start_fetching(rules, no_vpn_lock()).await;

        let (_, problem) = home.not_fetched(link_to(large)).await;
        assert!(problem.contains("too large"), "{problem}");
        let (_, problem) = home.not_fetched(link_to(page)).await;
        assert!(problem.contains("did not send a .torrent"), "{problem}");
        let silent = silent.local_addr().expect("address");
        let (_, problem) = home.not_fetched(link_to(silent)).await;
        assert!(problem.contains("too long"), "{problem}");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_to_a_refused_address_is_not_followed_for_a_file() {
    bounded(async {
        let home = Home::new();
        let (target, visits) = tcp_server(Ipv4Addr::LOCALHOST, None);
        let redirect = redirect_to(&link_to(target));
        let (server, asked) = tcp_server(Ipv4Addr::new(127, 0, 0, 2), Some(redirect));
        let rules = Rules {
            address: ONLY_SECOND,
            ..local()
        };
        home.start_fetching(rules, no_vpn_lock()).await;

        let (_, problem) = home.not_fetched(link_to(server)).await;
        assert!(problem.contains("redirected"), "{problem}");
        assert!(asked.try_recv().is_ok());
        assert!(visits.try_recv().is_err());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_https_links_to_public_torrent_files_are_asked() {
    bounded(async {
        let home = Home::new();
        home.start_fetching(Rules::public(), no_vpn_lock()).await;
        for (link, why) in [
            ("http://example.org/a.torrent", "https"),
            ("https://192.168.1.1/a.torrent?key=secret", "address"),
            ("https://secret@example.org/a.torrent", "user name"),
            ("https://example.org/a.iso?secret=.torrent", "does not name"),
        ] {
            let (kind, problem) = home.not_fetched(link.to_owned()).await;
            assert_eq!(kind, FailureKind::Refused, "{link}");
            assert!(problem.contains(why), "{link}: {problem}");
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_held_vpn_lock_asks_nobody_for_a_file() {
    bounded(async {
        let home = Home::new();
        let (server, visits) = tcp_server(Ipv4Addr::LOCALHOST, Some(answer(b"de")));
        // The adapter of the lock is not there.
        let vpn = Pc::default().sources(Some(VPN));
        home.start_fetching(local(), vpn).await;
        home.not_fetched(link_to(server)).await;
        assert!(visits.recv_timeout(Duration::from_secs(1)).is_err());
    })
    .await;
}
