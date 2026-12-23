//! The vendored socket crate's own tests do not run here, so its adapter lock is tested from outside.
//! Failure messages never contain an adapter: its name and addresses belong to the user of this PC.

use librqbit_dualstack_sockets::{Error, adapters};

#[cfg(not(windows))]
#[test]
fn listing_adapters_is_not_supported_here() {
    assert!(matches!(adapters(), Err(Error::BindDeviceNotSupported)));
}

#[cfg(windows)]
mod windows {
    use std::net::{IpAddr, Ipv6Addr};

    use librqbit_dualstack_sockets::{
        Adapter, BindDevice, BindOpts, ConnectOpts, UdpSocket, tcp_connect,
    };
    use tokio::net::TcpListener;

    use super::super::*;
    use super::{Error, adapters};

    /// From the ranges for documentation: routed like any public address, but nobody has them.
    const PUBLIC: [&str; 2] = ["192.0.2.1:9", "[2001:db8::1]:9"];
    /// A refusal comes at once. Packets that leave get no answer for longer than this.
    const PATIENCE: Duration = Duration::from_secs(2);

    fn loopback() -> Adapter {
        let mut adapters = adapters().expect("adapters").into_iter();
        adapters.find(|a| a.loopback).expect("loopback adapter")
    }

    /// An adapter that can reach other computers.
    fn outward() -> Option<Adapter> {
        let mut adapters = adapters().expect("adapters").into_iter();
        let found = adapters.find(|a| {
            a.connected && !a.loopback && a.has_gateway && a.addresses.iter().any(IpAddr::is_ipv4)
        });
        if found.is_none() {
            eprintln!("skipped: no connected adapter with IPv4 and a gateway");
        }
        found
    }

    fn device(adapter: &Adapter) -> BindDevice {
        BindDevice::try_from(adapter).expect("device")
    }

    async fn connects(device: &BindDevice, target: SocketAddr) -> bool {
        let options = ConnectOpts {
            bind_device: Some(device),
            ..Default::default()
        };
        tokio::time::timeout(PATIENCE, tcp_connect(target, options))
            .await
            .expect("neither connected nor refused")
            .is_ok()
    }

    /// The sockets that the engine opens for UDP: IPv4 only, and IPv6 that carries IPv4 too.
    fn udp_sockets(device: &BindDevice) -> [UdpSocket; 2] {
        ["0.0.0.0:0", "[::]:0"].map(|address| {
            let options = BindOpts {
                device: Some(device),
                ..Default::default()
            };
            UdpSocket::bind_udp(address.parse().expect("address"), options).expect("UDP socket")
        })
    }

    async fn sends(socket: &UdpSocket, target: SocketAddr) -> bool {
        socket.send_to(b"x", target).await.is_ok()
    }

    fn public() -> [SocketAddr; 2] {
        PUBLIC.map(|address| address.parse().expect("address"))
    }

    #[test]
    fn the_list_has_the_loopback_adapter_and_only_usable_addresses() {
        let loopback = loopback();
        assert!(loopback.connected);
        assert!(loopback.addresses.contains(&Ipv4Addr::LOCALHOST.into()));
        // The lock relies on this number for a family that an adapter does not carry.
        assert_eq!(loopback.index_v4, NonZeroU32::new(1));

        let all = adapters().expect("adapters");
        let link_local = all.iter().flat_map(|a| &a.addresses).any(|ip| match ip {
            IpAddr::V4(ip) => ip.is_link_local(),
            IpAddr::V6(ip) => ip.is_unicast_link_local(),
        });
        assert!(!link_local, "a link-local address is listed");
        let placeholder = all
            .iter()
            .flat_map(|a| &a.dns_servers)
            .any(|ip| matches!(ip, IpAddr::V6(ip) if ip.segments()[..4] == [0xfec0, 0, 0, 0xffff]));
        assert!(!placeholder, "a placeholder DNS server is listed");
    }

    #[test]
    fn a_device_is_found_by_the_adapter_name() {
        assert!(BindDevice::new_from_name(&loopback().name).is_ok());
        let unknown = BindDevice::new_from_name("no adapter has this name");
        assert!(matches!(unknown, Err(Error::BindDeviceInvalid)));
    }

    #[tokio::test]
    async fn tcp_on_the_loopback_adapter_reaches_only_this_computer() {
        let adapter = loopback();
        let device = device(&adapter);
        for ip in &adapter.addresses {
            let server = TcpListener::bind((*ip, 0)).await.expect("server");
            assert!(connects(&device, server.local_addr().expect("address")).await);
        }
        for target in public() {
            assert!(!connects(&device, target).await, "{target}");
        }
    }

    #[tokio::test]
    async fn udp_on_the_loopback_adapter_reaches_only_this_computer() {
        let server = tokio::net::UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("server");
        let address = server.local_addr().expect("address");
        for socket in udp_sockets(&device(&loopback())) {
            assert!(sends(&socket, address).await);
            let mut packet = [0; 8];
            let received = tokio::time::timeout(PATIENCE, server.recv_from(&mut packet)).await;
            assert_eq!(received.expect("arrives").expect("packet").0, 1);
            for target in public() {
                assert!(!sends(&socket, target).await, "{target}");
            }
        }
    }

    #[tokio::test]
    async fn another_adapter_does_not_reach_the_loopback_address() {
        let Some(adapter) = outward() else { return };
        let device = device(&adapter);
        let server = TcpListener::bind("127.0.0.1:0").await.expect("server");
        let address = server.local_addr().expect("address");
        assert!(!connects(&device, address).await);
        for socket in udp_sockets(&device) {
            assert!(!sends(&socket, address).await);
        }
    }

    #[tokio::test]
    async fn a_family_that_the_adapter_lacks_is_refused() {
        let Some(adapter) = outward() else { return };
        let [v4, v6] = public();

        let mut without_v6 = adapter.clone();
        without_v6.index_v6 = None;
        without_v6.addresses.retain(IpAddr::is_ipv4);
        let without_v6 = device(&without_v6);
        assert!(!connects(&without_v6, v6).await);
        let [_, dual_stack] = udp_sockets(&without_v6);
        assert!(!sends(&dual_stack, v6).await);
        assert!(sends(&dual_stack, v4).await, "IPv4 still works");

        let mut without_v4 = adapter;
        without_v4.index_v4 = None;
        // Any index will do: only IPv4 is tried.
        without_v4.index_v6 = NonZeroU32::new(1);
        without_v4.addresses = vec![Ipv6Addr::LOCALHOST.into()];
        let without_v4 = device(&without_v4);
        assert!(!connects(&without_v4, v4).await);
        for socket in udp_sockets(&without_v4) {
            assert!(!sends(&socket, v4).await);
        }
    }

    async fn session_error(options: SessionOptions) -> String {
        let options = SessionOptions {
            dht: None,
            disable_local_service_discovery: true,
            ..options
        };
        match Session::new_with_opts(PathBuf::from("unused"), options).await {
            Ok(_) => panic!("the session started"),
            Err(error) => format!("{error:#}"),
        }
    }

    #[tokio::test]
    async fn a_bound_session_refuses_options_that_would_go_around_the_adapter() {
        let device = device(&loopback());
        let error = session_error(SessionOptions {
            bind_device: Some(device.clone()),
            ..Default::default()
        });
        assert!(error.await.contains("http_client"));

        let error = session_error(SessionOptions {
            bind_device: Some(device),
            bind_device_name: Some("another".to_owned()),
            ..Default::default()
        });
        assert!(error.await.contains("cannot be used together"));
    }

    #[tokio::test]
    async fn a_session_connects_to_peers_through_its_device() {
        let Some(adapter) = outward() else { return };
        let server = TcpListener::bind("127.0.0.1:0").await.expect("server");
        let address = server.local_addr().expect("address");
        for (adapter, reached) in [(loopback(), true), (adapter, false)] {
            let options = SessionOptions {
                bind_device: Some(device(&adapter)),
                disable_local_service_discovery: true,
                dht: None,
                ..Default::default()
            };
            let options = torrent::guard_on(options, |_| true, None).expect("options");
            let session = Session::new_with_opts(PathBuf::from("unused"), options)
                .await
                .expect("session");
            let asking = session.clone();
            let lookup = tokio::spawn(async move {
                let options = AddTorrentOptions {
                    list_only: true,
                    initial_peers: Some(vec![address]),
                    ..Default::default()
                };
                let link = format!("magnet:?xt=urn:btih:{}", "ab".repeat(20));
                let _ = asking
                    .add_torrent(AddTorrent::from_url(link), Some(options))
                    .await;
            });
            let visit = tokio::time::timeout(PATIENCE, server.accept()).await;
            assert_eq!(visit.is_ok(), reached);
            lookup.abort();
            session.stop().await;
        }
    }
}
