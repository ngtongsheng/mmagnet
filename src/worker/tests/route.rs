//! Sessions that are held to one adapter. The loopback adapter stands in for a VPN, so that local
//! servers can be behind it. Failure messages never contain an adapter of this PC.

#[cfg(not(windows))]
#[test]
fn a_route_is_not_supported_here() {
    let adapter = librqbit_dualstack_sockets::Adapter {
        name: "lo".to_owned(),
        if_type: 24,
        description: String::new(),
        index_v4: None,
        index_v6: None,
        connected: true,
        addresses: vec![std::net::Ipv4Addr::LOCALHOST.into()],
        dns_servers: Vec::new(),
        has_gateway: false,
        metric: 0,
        loopback: true,
        weak_host_send: false,
    };
    assert!(crate::worker::route::Route::new(&adapter).is_err());
}

#[cfg(windows)]
mod windows {
    use std::io::{Read, Write};
    use std::net::{IpAddr, Ipv6Addr, TcpListener, UdpSocket};
    use std::sync::mpsc::Receiver;
    use std::thread;

    use librqbit::DhtSessionConfig;
    use librqbit_dualstack_sockets::{Adapter, adapters};

    use super::super::addresses::{SILENCE, link, redirect_to, tcp_server, udp_server};
    use super::super::web_seeds::with_web_seeds;
    use super::super::*;
    use crate::safety::addresses::is_public;
    use crate::worker::route::Route;

    /// Reserved for tests, so no real DNS server knows it.
    const NAME: &str = "tracker.test";
    const V4: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
    const V6: IpAddr = IpAddr::V6(Ipv6Addr::LOCALHOST);
    /// Nobody has this address, and the loopback adapter does not lead there.
    const UNREACHABLE: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));

    /// The loopback adapter, as if it had only these addresses.
    fn loopback(addresses: &[IpAddr]) -> Adapter {
        let mut adapters = adapters().expect("adapters").into_iter();
        let found = adapters.find(|a| a.loopback).expect("loopback adapter");
        Adapter {
            addresses: addresses.to_vec(),
            ..found
        }
    }

    fn route(addresses: &[IpAddr], dns_server: SocketAddr) -> Route {
        Route::with_dns_servers(&loopback(addresses), &[dns_server]).expect("route")
    }

    /// Where the records of a DNS question start, if it asks for [`NAME`]. Then its type.
    fn question(query: &[u8]) -> Option<(usize, u16)> {
        let name = b"\x07tracker\x04test\x00";
        let end = 12 + name.len() + 4;
        let asked = query.get(12..end)?;
        let kind = u16::from_be_bytes([asked[name.len()], asked[name.len() + 1]]);
        asked
            .to_ascii_lowercase()
            .starts_with(name)
            .then_some((end, kind))
    }

    /// Answers a question for [`NAME`] with the addresses of the wanted family.
    fn answer(query: &[u8], addresses: &[IpAddr]) -> Option<Vec<u8>> {
        let (end, kind) = question(query)?;
        let records: Vec<_> = addresses
            .iter()
            .filter_map(|ip| match (ip, kind) {
                (IpAddr::V4(ip), 1) => Some(ip.octets().to_vec()),
                (IpAddr::V6(ip), 28) => Some(ip.octets().to_vec()),
                _ => None,
            })
            .collect();
        let count = u8::try_from(records.len()).expect("few records");
        let mut reply = [&query[..2], &[0x81, 0x80, 0, 1, 0, count, 0, 0, 0, 0]].concat();
        reply.extend(&query[12..end]);
        for record in records {
            // The name of the question, type, class IN, 60 s.
            reply.extend([0xc0, 12]);
            reply.extend(kind.to_be_bytes());
            reply.extend([0, 1, 0, 0, 0, 60, 0]);
            reply.push(u8::try_from(record.len()).expect("an address"));
            reply.extend(record);
        }
        Some(reply)
    }

    /// A DNS server at `ip` that knows [`NAME`] and reports every query.
    fn dns_server(ip: IpAddr, addresses: &[IpAddr]) -> (SocketAddr, Receiver<()>) {
        let addresses = addresses.to_vec();
        let socket = UdpSocket::bind((ip, 0)).expect("DNS server");
        udp_server(socket, move |query| answer(query, &addresses))
    }

    enum Ask {
        Tracker(String),
        WebSeed(String),
        DhtNode(String),
    }

    /// What is asked over HTTP.
    const OVER_HTTP: [fn(String) -> Ask; 2] = [Ask::Tracker, Ask::WebSeed];

    /// Whether a session leads to a visit within `patience`.
    async fn visited(
        route: Option<&Route>,
        ask: Ask,
        visits: &Receiver<()>,
        patience: Duration,
    ) -> bool {
        let options = torrent::guard_on(SessionOptions::default(), |_| true, route);
        visited_with(options.expect("options"), ask, visits, patience).await
    }

    async fn visited_with(
        options: SessionOptions,
        ask: Ask,
        visits: &Receiver<()>,
        patience: Duration,
    ) -> bool {
        let magnet = |trackers: &[String]| {
            // Only looked up.
            (AddTorrent::from_url(link(&"ab".repeat(20), trackers)), true)
        };
        let mut dht = None;
        let (torrent, list_only) = match ask {
            Ask::Tracker(url) => magnet(&[url]),
            Ask::WebSeed(url) => {
                let torrent = with_web_seeds(raw_torrent(&["a.srt"], 1, 16 << 10), &[&url]);
                (AddTorrent::from_bytes(torrent), false)
            }
            Ask::DhtNode(address) => {
                dht = Some(DhtSessionConfig {
                    bootstrap_addrs: Some(vec![address]),
                    persistence: None,
                    port: None,
                });
                magnet(&[])
            }
        };
        let folder = tempfile::tempdir().expect("temp dir");
        let output_folder = Some(folder.path().to_str().expect("unicode").to_owned());
        let options = SessionOptions {
            dht,
            disable_local_service_discovery: true,
            listen: None,
            ..options
        };
        let session = Session::new_with_opts(PathBuf::from("unused"), options)
            .await
            .expect("session");
        let asking = session.clone();
        let lookup = tokio::spawn(async move {
            let options = AddTorrentOptions {
                list_only,
                output_folder,
                ..Default::default()
            };
            let _ = asking.add_torrent(torrent, Some(options)).await;
        });
        let visited = visits.recv_timeout(patience).is_ok();
        lookup.abort();
        session.stop().await;
        visited
    }

    /// How to ask for it at a host name, its port, and its visits.
    type Server = (fn(&str, u16) -> Ask, u16, Receiver<()>);

    /// An HTTP tracker, a web seed, a UDP tracker and a DHT node on this computer, each with its
    /// visits.
    fn servers() -> [Server; 4] {
        let udp = || udp_server(UdpSocket::bind((V4, 0)).expect("bind"), |_| None);
        let (http, http_visits) = tcp_server(V4, None);
        let (web_seed, web_seed_visits) = tcp_server(V4, None);
        let (tracker, tracker_visits) = udp();
        let (node, node_visits) = udp();
        [
            (
                |host, port| Ask::Tracker(format!("http://{host}:{port}/announce")),
                http.port(),
                http_visits,
            ),
            (
                |host, port| Ask::WebSeed(format!("http://{host}:{port}/")),
                web_seed.port(),
                web_seed_visits,
            ),
            (
                |host, port| Ask::Tracker(format!("udp://{host}:{port}/announce")),
                tracker.port(),
                tracker_visits,
            ),
            (
                |host, port| Ask::DhtNode(format!("{host}:{port}")),
                node.port(),
                node_visits,
            ),
        ]
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn every_name_is_asked_at_the_dns_server_of_the_route() {
        for (ask, port, visits) in servers() {
            let (dns, queries) = dns_server(V4, &[V4]);
            let route = route(&[V4], dns);
            assert!(visited(Some(&route), ask(NAME, port), &visits, LIMIT).await);
            assert!(queries.try_iter().count() > 0, "port {port}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn no_name_falls_back_to_the_system_resolver() {
        let route = route(&[V4], (UNREACHABLE, 53).into());
        assert!(route.names().lookup(NAME, 1).await.is_err());
        for (ask, port, visits) in servers() {
            let refused = visited(Some(&route), ask("localhost", port), &visits, SILENCE).await;
            assert!(!refused, "port {port}");
            // Without the route the system resolver finds it, or the silence would prove nothing.
            assert!(visited(None, ask("localhost", port), &visits, LIMIT).await);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_bound_session_without_a_lookup_resolves_no_names() {
        let [_, _, servers @ ..] = servers();
        for (ask, port, visits) in servers {
            for (host, expected, patience) in
                [("localhost", false, SILENCE), ("127.0.0.1", true, LIMIT)]
            {
                let options = SessionOptions {
                    bind_device: Some((&loopback(&[V4])).try_into().expect("device")),
                    ..Default::default()
                };
                let options = torrent::guard_on(options, |_| true, None).expect("options");
                let found = visited_with(options, ask(host, port), &visits, patience).await;
                assert_eq!(found, expected, "{host}:{port}");
            }
        }
    }

    #[tokio::test]
    async fn without_a_usable_dns_server_the_error_says_so() {
        let none = Route::with_dns_servers(&loopback(&[V4]), &[]).expect("route");
        let other_family = route(&[V4], (V6, 53).into());
        for route in [none, other_family] {
            let error = route.names().lookup(NAME, 1).await.expect_err("no server");
            assert!(error.to_string().contains("no DNS server"), "{error}");
        }
    }

    #[test]
    fn an_adapter_without_an_address_is_no_route() {
        assert!(Route::new(&loopback(&[])).is_err());
    }

    fn tcp_and_udp(ip: IpAddr) -> (TcpListener, UdpSocket) {
        (0..256)
            .find_map(|_| {
                let listener = TcpListener::bind((ip, 0)).expect("TCP");
                let address = listener.local_addr().expect("address");
                let socket = UdpSocket::bind(address).ok()?;
                Some((listener, socket))
            })
            .expect("a port free for TCP and UDP")
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_long_answer_is_fetched_over_tcp() {
        let (listener, socket) = tcp_and_udp(V4);
        let address = listener.local_addr().expect("address");
        let (_, _queries) = udp_server(socket, |query| {
            let mut reply = answer(query, &[])?;
            // Truncated.
            reply[2] |= 2;
            Some(reply)
        });
        thread::spawn(move || {
            while let Ok((mut stream, _)) = listener.accept() {
                thread::spawn(move || {
                    let mut length = [0; 2];
                    while stream.read_exact(&mut length).is_ok() {
                        let mut query = vec![0; u16::from_be_bytes(length).into()];
                        stream.read_exact(&mut query).expect("query");
                        let reply = answer(&query, &[V4]).expect("known name");
                        let length = u16::try_from(reply.len()).expect("short").to_be_bytes();
                        let reply = [&length[..], &reply].concat();
                        stream.write_all(&reply).expect("reply");
                    }
                });
            }
        });
        let found = route(&[V4], address).names().lookup(NAME, 7).await;
        assert_eq!(found.expect("found"), [SocketAddr::new(V4, 7)]);
    }

    /// For each route: the family that HTTP uses, and the one that must stay silent.
    type Families = (&'static [IpAddr], IpAddr, IpAddr);
    const HTTP_FAMILIES: [Families; 3] = [(&[V4], V4, V6), (&[V6], V6, V4), (&[V6, V4], V4, V6)];

    fn asked_on_each_route() -> impl Iterator<Item = (fn(String) -> Ask, Families)> {
        OVER_HTTP
            .into_iter()
            .flat_map(|ask| HTTP_FAMILIES.map(|families| (ask, families)))
    }

    fn tracker_url(address: SocketAddr) -> String {
        format!("http://{address}/announce")
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn http_drops_the_other_family_in_dns_answers() {
        for (ask, (addresses, used, dropped)) in asked_on_each_route() {
            for (ip, expected, patience) in [(used, true, LIMIT), (dropped, false, SILENCE)] {
                let (server, visits) = tcp_server(ip, None);
                let (dns, _queries) = dns_server(used, &[ip]);
                let route = route(addresses, dns);
                let ask = ask(format!("http://{NAME}:{}/announce", server.port()));
                let found = visited(Some(&route), ask, &visits, patience).await;
                assert_eq!(found, expected, "{ip} from {addresses:?}");
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn http_drops_the_other_family_in_the_first_url() {
        for (ask, (addresses, used, dropped)) in asked_on_each_route() {
            let route = route(addresses, (used, 53).into());
            for (ip, expected, patience) in [(used, true, LIMIT), (dropped, false, SILENCE)] {
                let (server, visits) = tcp_server(ip, None);
                let ask = ask(tracker_url(server));
                let found = visited(Some(&route), ask, &visits, patience).await;
                assert_eq!(found, expected, "{ip} from {addresses:?}");
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn http_drops_the_other_family_in_redirects() {
        for (ask, (addresses, used, dropped)) in asked_on_each_route() {
            let route = route(addresses, (used, 53).into());
            for (ip, expected, patience) in [(used, true, LIMIT), (dropped, false, SILENCE)] {
                let (target, visits) = tcp_server(ip, None);
                let (first, asked) = tcp_server(used, Some(redirect_to(&tracker_url(target))));
                let ask = ask(tracker_url(first));
                let found = visited(Some(&route), ask, &visits, patience).await;
                assert_eq!(found, expected, "{ip} from {addresses:?}");
                assert!(asked.try_recv().is_ok(), "the first server was asked");
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_web_seed_is_asked_from_the_address_of_the_route() {
        // Without the route Windows would take 127.0.0.1.
        let own = IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2));
        let listener = TcpListener::bind((V4, 0)).expect("listen");
        let port = listener.local_addr().expect("address").port();
        let (visit, visits) = std::sync::mpsc::channel();
        let (source, sources) = std::sync::mpsc::channel();
        thread::spawn(move || {
            while let Ok((_, from)) = listener.accept() {
                // The test ends after the first.
                let _ = source.send(from.ip());
                let _ = visit.send(());
            }
        });
        let (dns, _queries) = dns_server(V4, &[V4]);
        let route = route(&[own], dns);
        let ask = Ask::WebSeed(format!("http://{NAME}:{port}/"));
        assert!(visited(Some(&route), ask, &visits, LIMIT).await);
        assert_eq!(sources.try_recv(), Ok(own));
    }

    #[test]
    fn peers_and_udp_trackers_of_a_missing_family_are_refused() {
        for (addresses, v4, v6) in [
            (&[V4][..], true, false),
            (&[V6], false, true),
            (&[V6, V4], true, true),
        ] {
            let route = route(addresses, (V4, 53).into());
            let options = torrent::guard_on(SessionOptions::default(), is_public, Some(&route));
            let options = options.expect("options");
            let policy = options.outbound_policy.expect("policy");
            let filter = options.url_filter.expect("filter");
            for (address, expected) in [
                ("8.8.8.8:80", v4),
                ("[2606:4700::1111]:80", v6),
                // The address rule still holds.
                ("127.0.0.1:80", false),
                ("[::1]:80", false),
            ] {
                let allowed = policy.check(address.parse().expect(address)).is_ok();
                assert_eq!(allowed, expected, "{address} from {addresses:?}");
                let url = format!("udp://{address}").parse().expect(address);
                assert_eq!(filter(&url), expected, "{url} from {addresses:?}");
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn another_adapter_reaches_neither_a_local_dns_server_nor_a_local_http_server() {
        let mut adapters = adapters().expect("adapters").into_iter();
        let Some(adapter) = adapters.find(|a| {
            a.connected && !a.loopback && a.has_gateway && a.addresses.iter().any(IpAddr::is_ipv4)
        }) else {
            eprintln!("skipped: no connected adapter with IPv4 and a gateway");
            return;
        };
        let (dns, queries) = dns_server(V4, &[V4]);
        let route = Route::with_dns_servers(&adapter, &[dns]).expect("route");
        assert!(route.names().lookup(NAME, 1).await.is_err());
        assert!(queries.try_recv().is_err());

        let (server, visits) = tcp_server(V4, None);
        for ask in OVER_HTTP {
            let ask = || ask(tracker_url(server));
            assert!(!visited(Some(&route), ask(), &visits, SILENCE).await);
            assert!(visited(None, ask(), &visits, LIMIT).await);
            while visits.try_recv().is_ok() {}
        }
    }
}
