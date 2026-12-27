//! The leak check, with local servers as the service and stand-in adapters.

use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener};
use std::thread;

use librqbit_dualstack_sockets::Adapter;
use reqwest::Url;

use super::addresses::SILENCE;
use super::*;
use crate::worker::leak_check::Service;
use ipc::{LeakReport, LeakVerdict, Sighting};

const VPN: &str = "Test VPN";

/// A stand-in for the leak check service that counts its visits.
struct Server {
    url: Url,
    visits: Arc<AtomicUsize>,
}

impl Server {
    /// Replies with what `reply` makes of the asking address, or hangs up.
    fn at(ip: &str, reply: impl Fn(IpAddr) -> Option<Vec<u8>> + Send + 'static) -> Self {
        let ip: IpAddr = ip.parse().expect("address");
        let listener = TcpListener::bind((ip, 0)).expect("listen");
        let address = listener.local_addr().expect("address");
        let visits = Arc::new(AtomicUsize::new(0));
        let count = visits.clone();
        thread::spawn(move || {
            while let Ok((mut stream, asking)) = listener.accept() {
                count.fetch_add(1, Ordering::SeqCst);
                let mut request = Vec::new();
                let mut byte = [0];
                while !request.ends_with(b"\r\n\r\n") && stream.read_exact(&mut byte).is_ok() {
                    request.extend(byte);
                }
                if let Some(reply) = reply(asking.ip()) {
                    let _ = stream.write_all(&reply);
                }
            }
        });
        let url = format!("http://{address}/").parse().expect("URL");
        Self { url, visits }
    }

    /// Replies with the address it is asked from.
    fn echo(ip: &str) -> Self {
        Self::at(ip, |asking| Some(ok(&asking.to_string())))
    }

    fn visits(&self) -> usize {
        self.visits.load(Ordering::SeqCst)
    }

    fn service(&self) -> Service {
        Service {
            v4: self.url.clone(),
            v6: self.url.clone(),
            https_only: false,
            rule: |_| true,
            patience: LIMIT,
        }
    }
}

fn response(status: &str, headers: &str, body: &str) -> Vec<u8> {
    let length = body.len();
    let headers = format!("{headers}Content-Length: {length}\r\nConnection: close\r\n");
    format!("HTTP/1.1 {status}\r\n{headers}\r\n{body}").into_bytes()
}

fn ok(body: &str) -> Vec<u8> {
    response("200 OK", "", body)
}

fn adapters(list: Vec<Adapter>, chosen: Option<&str>) -> VpnSources {
    let chosen = chosen.map(str::to_owned);
    VpnSources {
        adapters: Arc::new(move || Ok(list.clone())),
        chosen: Arc::new(move || Ok(chosen.clone())),
    }
}

/// A service whose `v4` URL takes connections and never replies.
fn silent_service(listener: &TcpListener, patience: Duration) -> Service {
    let url = format!("http://{}/", listener.local_addr().expect("address"));
    Service {
        v4: url.parse().expect("URL"),
        patience,
        ..Server::echo("127.0.0.1").service()
    }
}

fn address(text: &str) -> Sighting {
    Sighting::Seen(text.parse().expect("address"))
}

fn assert_unknown(sighting: &Sighting, expected: &str) {
    let Sighting::Unknown(reason) = sighting else {
        panic!("an address: {sighting:?}");
    };
    assert!(reason.contains(expected), "{reason}");
}

impl Home {
    async fn start_checking(&self, service: Service, vpn: VpnSources) {
        let network = Network::Peers(Vec::new());
        let mut opened = self.open_with(NO_THREAT, network, vpn).await;
        let worker = Arc::get_mut(&mut opened.0).expect("not shared yet");
        worker.leak_service = service;
        Self::serve(opened);
    }

    async fn leak_check(&self) -> LeakReport {
        match self.ask(Request::LeakCheck).await {
            Ok(Response::LeakCheck(report)) => report,
            other => panic!("no report: {other:?}"),
        }
    }
}

#[test]
fn the_real_service_is_asked_over_https_only() {
    let service = Service::ipify();
    assert_eq!(service.v4.as_str(), "https://api.ipify.org/");
    assert_eq!(service.v6.as_str(), "https://api6.ipify.org/");
    assert!(service.https_only);
    assert_eq!(service.patience, Duration::from_secs(10));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_lock_only_the_normal_address_is_asked() {
    bounded(async {
        let home = Home::new();
        let server = Server::echo("127.0.0.1");
        home.start_checking(server.service(), no_vpn_lock()).await;
        let expected = LeakReport {
            service: "127.0.0.1".to_owned(),
            vpn_adapter: None,
            locked: None,
            normal: address("127.0.0.1"),
            verdict: LeakVerdict::Off,
        };
        assert_eq!(home.leak_check().await, expected);
        assert_eq!(server.visits(), 1);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bad_reply_is_a_reason_and_never_an_address() {
    bounded(async {
        let target = Server::echo("127.0.0.1");
        let location = format!("Location: {}\r\n", target.url);
        // Valid but for its length.
        let long = format!("{:<65}", "203.0.113.7");
        for (reply, expected) in [
            (ok("<html>203.0.113.7</html>"), "not an IPv4 address"),
            (ok(&long), "too long"),
            (ok("2001:db8::7"), "not an IPv4 address"),
            (ok("203.0.113.7 203.0.113.8"), "not an IPv4 address"),
            (ok(""), "not an IPv4 address"),
            (response("302 Found", &location, ""), "status 302"),
            (response("503 Busy", "", "203.0.113.7"), "status 503"),
        ] {
            let home = Home::new();
            let server = Server::at("127.0.0.1", move |_| Some(reply.clone()));
            home.start_checking(server.service(), no_vpn_lock()).await;
            assert_unknown(&home.leak_check().await.normal, expected);
        }
        assert_eq!(target.visits(), 0, "a redirect was followed");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn plain_http_is_refused() {
    bounded(async {
        let home = Home::new();
        let server = Server::echo("127.0.0.1");
        let service = Service {
            https_only: true,
            ..server.service()
        };
        home.start_checking(service, no_vpn_lock()).await;
        let normal = home.leak_check().await.normal;
        assert!(matches!(normal, Sighting::Unknown(_)), "{normal:?}");
        assert_eq!(server.visits(), 0);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_silent_service_is_given_up() {
    bounded(async {
        let home = Home::new();
        let silent = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("listen");
        let service = silent_service(&silent, Duration::from_millis(200));
        home.start_checking(service, no_vpn_lock()).await;
        assert_unknown(&home.leak_check().await.normal, "no reply");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_sent_without_the_request() {
    bounded(async {
        let home = Home::new();
        let server = Server::echo("127.0.0.1");
        home.start_checking(server.service(), adapters(Vec::new(), None))
            .await;
        for adapter in [Some(VPN.to_owned()), None] {
            let answer = home.ask(Request::SetVpnLock { adapter }).await;
            assert!(matches!(answer, Ok(Response::Network(_))), "{answer:?}");
        }
        let answer = home.ask(Request::Network).await;
        assert!(matches!(answer, Ok(Response::Network(_))), "{answer:?}");
        let magnet = format!("magnet:?xt=urn:btih:{:040x}", 1);
        home.add(Source::Magnet(magnet), None).await;
        // Longer than the worker's look at the adapters.
        tokio::time::sleep(SILENCE).await;
        assert_eq!(server.visits(), 0);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_held_lock_contacts_nobody() {
    bounded(async {
        let home = Home::new();
        let server = Server::echo("127.0.0.1");
        // The normal connection could use this one, if it were asked.
        let other = Adapter {
            name: "LAN".to_owned(),
            if_type: 6,
            description: String::new(),
            index_v4: NonZeroU32::new(1),
            index_v6: None,
            connected: true,
            addresses: vec![Ipv4Addr::LOCALHOST.into()],
            dns_servers: Vec::new(),
            has_gateway: true,
            metric: 1,
            loopback: false,
            weak_host_send: false,
        };
        home.start_checking(server.service(), adapters(vec![other], Some(VPN)))
            .await;
        let report = home.leak_check().await;
        assert_eq!(report.verdict, LeakVerdict::NoConnection);
        assert_eq!(report.vpn_adapter.as_deref(), Some(VPN));
        assert_unknown(&report.locked.expect("a lock"), "not connected");
        assert_unknown(&report.normal, "not asked");
        assert_eq!(server.visits(), 0);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_check_ends_when_the_network_changes_under_it() {
    bounded(async {
        let home = Home::new();
        let silent = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("listen");
        let service = silent_service(&silent, LIMIT);
        home.start_checking(service, adapters(Vec::new(), None))
            .await;
        let (report, ()) = tokio::join!(home.leak_check(), async {
            let asked = tokio::task::spawn_blocking(move || silent.accept());
            let connection = asked.await.expect("accept");
            let adapter = Some(VPN.to_owned());
            let _ = home.ask(Request::SetVpnLock { adapter }).await;
            drop(connection);
        });
        assert_eq!(report.verdict, LeakVerdict::NoConnection);
        assert_unknown(&report.normal, "not asked");
    })
    .await;
}

/// Real sockets. Addresses of the loopback adapter stand in for those of a VPN and a LAN.
#[cfg(windows)]
mod windows {
    use super::*;

    /// The loopback adapter under another name, as a connection with a gateway.
    fn adapter(name: &str, addresses: &[&str], metric: u32) -> Adapter {
        let mut found = librqbit_dualstack_sockets::adapters()
            .expect("adapters")
            .into_iter();
        let addresses = addresses.iter().map(|ip| ip.parse().expect("address"));
        Adapter {
            name: name.to_owned(),
            addresses: addresses.collect(),
            dns_servers: Vec::new(),
            has_gateway: true,
            metric,
            loopback: false,
            weak_host_send: false,
            ..found.find(|a| a.loopback).expect("loopback adapter")
        }
    }

    fn vpn() -> Adapter {
        adapter(VPN, &["127.0.0.2"], 0)
    }

    fn lan() -> Adapter {
        adapter("LAN", &["127.0.0.3"], 20)
    }

    /// Replies to this asking address only, always with the same address.
    fn answers_only(source: [u8; 4]) -> Server {
        Server::at("127.0.0.1", move |asking| {
            (asking == IpAddr::from(source)).then(|| ok("203.0.113.7"))
        })
    }

    async fn report(server: &Server, list: Vec<Adapter>) -> LeakReport {
        let home = Home::new();
        home.start_checking(server.service(), adapters(list, Some(VPN)))
            .await;
        home.leak_check().await
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn each_address_is_asked_from_its_own_adapter() {
        bounded(async {
            let server = Server::echo("127.0.0.1");
            let list = vec![
                vpn(),
                adapter("worse", &["127.0.0.7"], 30),
                lan(),
                // Better metrics, but none of these is a normal connection.
                Adapter {
                    has_gateway: false,
                    ..adapter("no gateway", &["127.0.0.4"], 1)
                },
                Adapter {
                    connected: false,
                    ..adapter("away", &["127.0.0.5"], 2)
                },
                Adapter {
                    weak_host_send: true,
                    ..adapter("weak", &["127.0.0.6"], 3)
                },
                adapter("IPv6 only", &["::1"], 4),
            ];
            let expected = LeakReport {
                service: "127.0.0.1".to_owned(),
                vpn_adapter: Some(VPN.to_owned()),
                locked: Some(address("127.0.0.2")),
                normal: address("127.0.0.3"),
                verdict: LeakVerdict::Hidden,
            };
            assert_eq!(report(&server, list).await, expected);
            assert_eq!(server.visits(), 2);
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_same_address_on_both_is_exposed() {
        bounded(async {
            let server = Server::at("127.0.0.1", |_| Some(ok("203.0.113.7\n")));
            let report = report(&server, vec![vpn(), lan()]).await;
            assert_eq!(report.locked, Some(address("203.0.113.7")));
            assert_eq!(report.verdict, LeakVerdict::Exposed);
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn without_a_normal_address_the_verdict_is_unknown() {
        bounded(async {
            let server = Server::echo("127.0.0.1");
            let alone = report(&server, vec![vpn()]).await;
            assert_eq!(alone.locked, Some(address("127.0.0.2")));
            assert_unknown(&alone.normal, "gateway");
            assert_eq!(alone.verdict, LeakVerdict::Unknown);
            assert_eq!(server.visits(), 1);

            // As a kill switch would.
            let server = answers_only([127, 0, 0, 2]);
            let blocked = report(&server, vec![vpn(), lan()]).await;
            assert!(matches!(blocked.normal, Sighting::Unknown(_)));
            assert_eq!(blocked.verdict, LeakVerdict::Unknown);
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn nothing_through_the_lock_is_no_connection() {
        bounded(async {
            let server = answers_only([127, 0, 0, 3]);
            let report = report(&server, vec![vpn(), lan()]).await;
            assert!(matches!(report.locked, Some(Sighting::Unknown(_))));
            assert_eq!(report.normal, address("203.0.113.7"));
            assert_eq!(report.verdict, LeakVerdict::NoConnection);
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_adapter_with_ipv6_only_is_compared_over_ipv6() {
        bounded(async {
            let home = Home::new();
            let (v4, v6) = (Server::echo("127.0.0.1"), Server::echo("::1"));
            let service = Service {
                v6: v6.url.clone(),
                ..v4.service()
            };
            // The normal connection has both families.
            let list = vec![
                adapter(VPN, &["::1"], 0),
                adapter("LAN", &["127.0.0.3", "::1"], 20),
            ];
            home.start_checking(service, adapters(list, Some(VPN)))
                .await;
            let report = home.leak_check().await;
            assert_eq!(report.locked, Some(address("::1")));
            assert_eq!(report.normal, address("::1"));
            assert_eq!((v4.visits(), v6.visits()), (0, 2));
        })
        .await;
    }
}
