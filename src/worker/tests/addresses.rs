//! Trackers, redirects, peers and DHT nodes that point at addresses which must not be contacted.
//! The rule is a stand-in that allows one loopback address, so that local servers can be on both
//! sides of it.

use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, UdpSocket};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use librqbit::DhtSessionConfig;

use super::*;
use crate::safety::addresses::AddressRule;

const FIRST: Ipv4Addr = Ipv4Addr::LOCALHOST;
const SECOND: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 2);
/// How long a refused address must stay silent.
pub(super) const SILENCE: Duration = Duration::from_secs(2);

const ONLY_FIRST: AddressRule = |ip| ip == FIRST;
pub(super) const ONLY_SECOND: AddressRule = |ip| ip == SECOND;
pub(super) const ANY: AddressRule = |_| true;

/// A server that reports every connection. It reads one HTTP request from each if it has a reply,
/// and hangs up.
pub(super) fn tcp_server(
    ip: impl Into<IpAddr>,
    reply: Option<Vec<u8>>,
) -> (SocketAddr, Receiver<()>) {
    let listener = TcpListener::bind((ip.into(), 0)).expect("listen");
    let address = listener.local_addr().expect("address");
    let (visit, visits) = mpsc::channel();
    thread::spawn(move || {
        while let Ok((mut stream, _)) = listener.accept() {
            // Not every test counts.
            let _ = visit.send(());
            let Some(reply) = &reply else { continue };
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") && stream.read_exact(&mut byte).is_ok() {
                request.extend(byte);
            }
            let _ = stream.write_all(reply);
        }
    });
    (address, visits)
}

fn bind(ip: Ipv4Addr) -> UdpSocket {
    UdpSocket::bind((ip, 0)).expect("bind")
}

/// A server that reports every packet and answers with what `reply` makes of it.
pub(super) fn udp_server(
    socket: UdpSocket,
    reply: impl Fn(&[u8]) -> Option<Vec<u8>> + Send + 'static,
) -> (SocketAddr, Receiver<()>) {
    let address = socket.local_addr().expect("address");
    let (visit, visits) = mpsc::channel();
    thread::spawn(move || {
        let mut packet = [0; 2048];
        loop {
            // Windows reports here that an earlier answer found nobody.
            let Ok((length, sender)) = socket.recv_from(&mut packet) else {
                continue;
            };
            let _ = visit.send(());
            if let Some(reply) = reply(&packet[..length]) {
                let _ = socket.send_to(&reply, sender);
            }
        }
    });
    (address, visits)
}

fn compact(address: SocketAddr) -> Vec<u8> {
    let IpAddr::V4(ip) = address.ip() else {
        panic!("not IPv4: {address}");
    };
    [&ip.octets()[..], &address.port().to_be_bytes()].concat()
}

/// A tracker's reply that names one peer.
fn naming(peer: SocketAddr) -> Vec<u8> {
    let head = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nd8:intervali1800e5:peers6:";
    [&head[..], &compact(peer), b"e"].concat()
}

pub(super) fn redirect_to(url: &str) -> Vec<u8> {
    let head = "HTTP/1.1 302 Found\r\nContent-Length: 0\r\nConnection: close";
    format!("{head}\r\nLocation: {url}\r\n\r\n").into_bytes()
}

pub(super) fn link(info_hash: &str, trackers: &[String]) -> String {
    let mut link = format!("magnet:?xt=urn:btih:{info_hash}");
    for tracker in trackers {
        link += &format!("&tr={tracker}");
    }
    link
}

pub(super) async fn guarded_session(
    rule: AddressRule,
    bootstrap: Option<SocketAddr>,
) -> Arc<Session> {
    let options = SessionOptions {
        dht: bootstrap.map(|node| DhtSessionConfig {
            bootstrap_addrs: Some(vec![node.to_string()]),
            persistence: None,
            port: None,
        }),
        disable_local_service_discovery: true,
        listen: None,
        ..Default::default()
    };
    let options = torrent::guard_on(options, rule, None).expect("options");
    Session::new_with_opts(PathBuf::from("unused"), options)
        .await
        .expect("session")
}

/// Whether a lookup that asks these trackers leads to a visit within `patience`.
async fn visited(
    rule: AddressRule,
    trackers: &[String],
    visits: &Receiver<()>,
    patience: Duration,
) -> bool {
    let session = guarded_session(rule, None).await;
    let asking = session.clone();
    let link = link(&"ab".repeat(20), trackers);
    let lookup = tokio::spawn(async move {
        let options = AddTorrentOptions {
            list_only: true,
            ..Default::default()
        };
        let _ = asking
            .add_torrent(AddTorrent::from_url(link), Some(options))
            .await;
    });
    let visited = visits.recv_timeout(patience).is_ok();
    lookup.abort();
    session.stop().await;
    visited
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tracker_at_a_refused_address_is_not_asked() {
    let (http, http_visits) = tcp_server(FIRST, None);
    let (udp, udp_visits) = udp_server(bind(FIRST), |_| None);
    for (scheme, port, visits) in [
        ("http", http.port(), http_visits),
        ("udp", udp.port(), udp_visits),
    ] {
        for host in ["127.0.0.1", "localhost"] {
            let tracker = [format!("{scheme}://{host}:{port}/announce")];
            let refused = visited(ONLY_SECOND, &tracker, &visits, SILENCE).await;
            assert!(!refused, "{tracker:?}");
            // The same without the rule, or the silence would prove nothing.
            assert!(visited(ANY, &tracker, &visits, LIMIT).await, "{tracker:?}");
            while visits.try_recv().is_ok() {}
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_to_a_refused_address_is_not_followed() {
    let (target, visits) = tcp_server(FIRST, None);
    for host in ["127.0.0.1", "localhost"] {
        let url = format!("http://{host}:{}/", target.port());
        let (tracker, asked) = tcp_server(SECOND, Some(redirect_to(&url)));
        let tracker = [format!("http://{tracker}/announce")];
        assert!(!visited(ONLY_SECOND, &tracker, &visits, SILENCE).await);
        assert!(asked.try_recv().is_ok(), "the tracker is allowed");
        assert!(visited(ANY, &tracker, &visits, LIMIT).await);
        while visits.try_recv().is_ok() {}
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_peer_at_a_refused_address_is_not_connected_to() {
    let (peer, visits) = tcp_server(FIRST, None);
    let (tracker, asked) = tcp_server(SECOND, Some(naming(peer)));
    let tracker = [format!("http://{tracker}/announce")];
    assert!(!visited(ONLY_SECOND, &tracker, &visits, SILENCE).await);
    assert!(asked.try_recv().is_ok(), "the tracker is allowed");
    assert!(visited(ANY, &tracker, &visits, LIMIT).await);
}

/// A DHT node that answers every request with itself, one other node and, if asked for them, peers.
fn dht_node(ip: Ipv4Addr, other: SocketAddr, peers: &[SocketAddr]) -> (SocketAddr, Receiver<()>) {
    const TRANSACTION: &[u8] = b"1:t2:";
    let contains = |request: &[u8], part: &[u8]| request.windows(part.len()).any(|w| w == part);
    let other = [&[b'o'; 20], &compact(other)[..]].concat();
    let peers = peers
        .iter()
        .map(|peer| [b"6:", &compact(*peer)[..]].concat());
    let peers = peers.collect::<Vec<_>>().concat();
    let socket = bind(ip);
    let own = compact(socket.local_addr().expect("address"));
    udp_server(socket, move |request| {
        let start = request
            .windows(TRANSACTION.len())
            .rposition(|part| part == TRANSACTION)?;
        let id = request.get(start + TRANSACTION.len()..)?.get(..2)?;
        let nodes = [&b"5:nodes52:"[..], &[b'b'; 20], &own, &other].concat();
        let mut reply = [&b"d1:rd2:id20:"[..], &[b'b'; 20], &nodes, b"5:token1:x"].concat();
        if contains(request, b"9:get_peers") {
            reply.extend([b"6:valuesl", &peers[..], b"e"].concat());
        }
        reply.extend([b"e1:t2:", id, b"1:y1:re"].concat());
        Some(reply)
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_torrent_with_only_refused_trackers_downloads_through_the_dht() {
    bounded(async {
        let home = Home::new();
        let torrent = home.torrent("Show", &[("a.srt", "content")]).await;
        let (_seeder, seeder) = peer(&[&torrent], None).await;
        let (refused_peer, peer_visits) = tcp_server(SECOND, None);
        let (refused_node, node_visits) = udp_server(bind(SECOND), |_| None);
        let (tracker, tracker_visits) = tcp_server(SECOND, None);
        let (node, _) = dht_node(FIRST, refused_node, &[refused_peer, seeder]);
        let link = link(&torrent.info_hash, &[format!("http://{tracker}/announce")]);

        let session = guarded_session(ONLY_FIRST, Some(node)).await;
        let folder = home.root.path().join("download");
        let options = AddTorrentOptions {
            output_folder: Some(folder.to_str().expect("unicode").to_owned()),
            ..Default::default()
        };
        session
            .add_torrent(AddTorrent::from_url(link), Some(options))
            .await
            .expect("add")
            .into_handle()
            .expect("handle")
            .wait_until_completed()
            .await
            .expect("completed");
        let content = fs::read_to_string(folder.join("a.srt")).expect("read");
        assert_eq!(content, "content");
        tokio::time::sleep(SILENCE).await;
        for visits in [&peer_visits, &node_visits, &tracker_visits] {
            assert!(visits.try_recv().is_err());
        }
        session.stop().await;

        // Without the rule, the other node is asked.
        let session = guarded_session(ANY, Some(node)).await;
        assert!(node_visits.recv_timeout(LIMIT).is_ok());
        session.stop().await;
    })
    .await;
}

#[test]
fn only_the_test_network_may_contact_this_machine() {
    let home = Home::new();
    let options = |network| {
        Torrents::new(&home.config, network, Ok(None))
            .line()
            .options()
            .expect("options")
    };
    let public = options(Network::Public);
    let policy = public.outbound_policy.expect("policy");
    let allowed = |address: &str| policy.check(address.parse().expect(address)).is_ok();
    assert!(allowed("8.8.8.8:6881"));
    for address in ["127.0.0.1:6881", "192.168.1.1:80", "[::1]:80", "8.8.8.8:0"] {
        assert!(!allowed(address), "{address}");
    }
    let filter = public.url_filter.expect("filter");
    assert!(filter(&"http://8.8.8.8/".parse().expect("url")));
    assert!(filter(&"udp://8.8.8.8:80".parse().expect("url")));
    for refused in ["http://127.0.0.1:8080/", "ftp://8.8.8.8/", "file:///a"] {
        assert!(!filter(&refused.parse().expect(refused)), "{refused}");
    }
    assert!(public.http_client.is_some());

    let test = options(Network::Peers(vec![]));
    let policy = test.outbound_policy.expect("policy");
    assert!(
        policy
            .check("127.0.0.1:6881".parse().expect("address"))
            .is_ok()
    );
    assert!(test.disable_trackers && test.dht.is_none());
}
