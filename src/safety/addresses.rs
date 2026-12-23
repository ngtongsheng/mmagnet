//! Which network addresses a torrent may make rsmagnet contact.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// Says whether an IP address may be contacted.
pub type AddressRule = fn(IpAddr) -> bool;

/// Everything in the IANA special-purpose registry, and what is not unicast. Prefix and its length.
const NOT_PUBLIC_V4: [(Ipv4Addr, u32); 15] = [
    // This network, unspecified
    (Ipv4Addr::new(0, 0, 0, 0), 8),
    // Private
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    // Shared by the customers of a provider
    (Ipv4Addr::new(100, 64, 0, 0), 10),
    // Loopback
    (Ipv4Addr::new(127, 0, 0, 0), 8),
    // Link-local
    (Ipv4Addr::new(169, 254, 0, 0), 16),
    // Protocol assignments
    (Ipv4Addr::new(192, 0, 0, 0), 24),
    // Documentation
    (Ipv4Addr::new(192, 0, 2, 0), 24),
    (Ipv4Addr::new(198, 51, 100, 0), 24),
    (Ipv4Addr::new(203, 0, 113, 0), 24),
    // Former 6to4 relays
    (Ipv4Addr::new(192, 88, 99, 0), 24),
    // Benchmarking
    (Ipv4Addr::new(198, 18, 0, 0), 15),
    // Multicast
    (Ipv4Addr::new(224, 0, 0, 0), 4),
    // Reserved, broadcast
    (Ipv4Addr::new(240, 0, 0, 0), 4),
];

/// The only block that global unicast addresses are given out from. Unique local, link-local,
/// site-local, multicast, loopback and local NAT64 addresses are outside.
const GLOBAL_UNICAST_V6: (Ipv6Addr, u32) = (Ipv6Addr::new(0x2000, 0, 0, 0, 0, 0, 0, 0), 3);

/// Exceptions inside the global unicast block.
const NOT_PUBLIC_V6: [(Ipv6Addr, u32); 3] = [
    // Protocol assignments: Teredo tunnels, benchmarking and others
    (Ipv6Addr::new(0x2001, 0, 0, 0, 0, 0, 0, 0), 23),
    // Documentation
    (Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x3fff, 0, 0, 0, 0, 0, 0, 0), 20),
];

/// Whether `rule` lets this address be contacted at this port. Port 0 never is.
pub fn allows(rule: AddressRule, address: SocketAddr) -> bool {
    address.port() != 0 && rule(address.ip())
}

/// Whether an address is on the public internet, as opposed to this machine, its network, or
/// nowhere.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => match embedded_v4(ip) {
            Some(inner) => is_public_v4(inner),
            None => is_public_v6(ip),
        },
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    !NOT_PUBLIC_V4
        .iter()
        .any(|(prefix, length)| (ip.to_bits() ^ prefix.to_bits()) >> (32 - length) == 0)
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let within = |(prefix, length): (Ipv6Addr, u32)| {
        (ip.to_bits() ^ prefix.to_bits()) >> (128 - length) == 0
    };
    within(GLOBAL_UNICAST_V6) && !NOT_PUBLIC_V6.into_iter().any(within)
}

/// The IPv4 address that a packet to this address ends up at.
fn embedded_v4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let from = |high: u16, low: u16| Ipv4Addr::from_bits(u32::from(high) << 16 | u32::from(low));
    match ip.segments() {
        // Compatible (::a.b.c.d), mapped (::ffff:a.b.c.d), NAT64 (64:ff9b::a.b.c.d)
        [0, 0, 0, 0, 0, 0 | 0xffff, high, low] | [0x64, 0xff9b, 0, 0, 0, 0, high, low] => {
            Some(from(high, low))
        }
        // 6to4
        [0x2002, high, low, ..] => Some(from(high, low)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn public(ip: &str) -> bool {
        is_public(ip.parse().expect(ip))
    }

    /// First and last address of each refused range, then the public neighbours it has.
    const V4: &[(&str, &str, &[&str])] = &[
        ("0.0.0.0", "0.255.255.255", &["1.0.0.0"]),
        ("10.0.0.0", "10.255.255.255", &["9.255.255.255", "11.0.0.0"]),
        (
            "100.64.0.0",
            "100.127.255.255",
            &["100.63.255.255", "100.128.0.0"],
        ),
        (
            "127.0.0.0",
            "127.255.255.255",
            &["126.255.255.255", "128.0.0.0"],
        ),
        (
            "169.254.0.0",
            "169.254.255.255",
            &["169.253.255.255", "169.255.0.0"],
        ),
        (
            "172.16.0.0",
            "172.31.255.255",
            &["172.15.255.255", "172.32.0.0"],
        ),
        (
            "192.0.0.0",
            "192.0.0.255",
            &["191.255.255.255", "192.0.1.0"],
        ),
        ("192.0.2.0", "192.0.2.255", &["192.0.1.255", "192.0.3.0"]),
        (
            "192.88.99.0",
            "192.88.99.255",
            &["192.88.98.255", "192.88.100.0"],
        ),
        (
            "192.168.0.0",
            "192.168.255.255",
            &["192.167.255.255", "192.169.0.0"],
        ),
        (
            "198.18.0.0",
            "198.19.255.255",
            &["198.17.255.255", "198.20.0.0"],
        ),
        (
            "198.51.100.0",
            "198.51.100.255",
            &["198.51.99.255", "198.51.101.0"],
        ),
        (
            "203.0.113.0",
            "203.0.113.255",
            &["203.0.112.255", "203.0.114.0"],
        ),
        ("224.0.0.0", "239.255.255.255", &["223.255.255.255"]),
        ("240.0.0.0", "255.255.255.255", &[]),
    ];

    const V6: &[(&str, &str, &[&str])] = &[
        // Unspecified, loopback and unassigned
        ("::", "::1", &[]),
        ("::1:0:0:0", "1fff:ffff::", &["2000::"]),
        ("64:ff9b:1::", "64:ff9b:1:ffff:ffff:ffff:ffff:ffff", &[]),
        (
            "2001::",
            "2001:1ff:ffff:ffff:ffff:ffff:ffff:ffff",
            &["2000:ffff:ffff:ffff:ffff:ffff:ffff:ffff", "2001:200::"],
        ),
        (
            "2001:db8::",
            "2001:db8:ffff:ffff:ffff:ffff:ffff:ffff",
            &["2001:db7:ffff:ffff:ffff:ffff:ffff:ffff", "2001:db9::"],
        ),
        (
            "3fff::",
            "3fff:fff:ffff:ffff:ffff:ffff:ffff:ffff",
            &["3ffe:ffff:ffff:ffff:ffff:ffff:ffff:ffff", "3fff:1000::"],
        ),
        // Unassigned, unique local, link-local, site-local, multicast
        (
            "4000::",
            "fbff:ffff:ffff:ffff:ffff:ffff:ffff:ffff",
            &["3fff:ffff:ffff:ffff:ffff:ffff:ffff:ffff"],
        ),
        ("fc00::", "fdff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", &[]),
        ("fe80::", "febf:ffff:ffff:ffff:ffff:ffff:ffff:ffff", &[]),
        ("fec0::", "feff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", &[]),
        ("ff00::", "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", &[]),
    ];

    #[test]
    fn special_ranges_are_refused_and_their_neighbours_are_not() {
        for (first, last, neighbours) in V4.iter().chain(V6) {
            assert!(!public(first), "{first}");
            assert!(!public(last), "{last}");
            for neighbour in *neighbours {
                assert!(public(neighbour), "{neighbour}");
            }
        }
        for ip in ["8.8.8.8", "192.0.1.1", "2606:4700::1111", "2a00:1450::1"] {
            assert!(public(ip), "{ip}");
        }
        for ip in ["127.0.0.1", "192.168.1.1", "fe80::1", "fd00::1", "ff02::1"] {
            assert!(!public(ip), "{ip}");
        }
    }

    #[test]
    fn ipv4_inside_ipv6_is_judged_by_the_inner_address() {
        let wrapped = |ip: Ipv4Addr| {
            let [a, b, c, d] = ip.octets();
            [
                format!("::{ip}"),
                format!("::ffff:{ip}"),
                format!("64:ff9b::{ip}"),
                format!("2002:{a:02x}{b:02x}:{c:02x}{d:02x}::1"),
            ]
        };
        for (first, last, neighbours) in V4 {
            for (ips, expected) in [(&[*first, *last][..], false), (neighbours, true)] {
                for ip in ips {
                    for ip in wrapped(ip.parse().expect(ip)) {
                        assert_eq!(public(&ip), expected, "{ip}");
                    }
                }
            }
        }
    }

    #[test]
    fn port_0_is_refused() {
        for (address, expected) in [
            ("8.8.8.8:0", false),
            ("[2606:4700::1111]:0", false),
            ("8.8.8.8:1", true),
            ("127.0.0.1:1", false),
        ] {
            let address = address.parse().expect(address);
            assert_eq!(allows(is_public, address), expected, "{address}");
        }
    }
}
