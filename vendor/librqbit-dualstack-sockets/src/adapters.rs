//! The network adapters of this computer, as far as they matter for keeping sockets on one of them.

use std::{net::IpAddr, num::NonZeroU32};

/// A snapshot of one network adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    /// The name that Windows shows ("FriendlyName").
    pub name: String,
    /// The interface type that Windows gives it (IANA ifType).
    pub if_type: u32,
    /// What the driver calls it ("Description").
    pub description: String,
    /// None if the adapter does not carry IPv4.
    pub index_v4: Option<NonZeroU32>,
    /// None if the adapter does not carry IPv6.
    pub index_v6: Option<NonZeroU32>,
    pub connected: bool,
    /// Addresses that a socket can use now, without link-local ones.
    pub addresses: Vec<IpAddr>,
    pub dns_servers: Vec<IpAddr>,
    pub has_gateway: bool,
    /// Lower is preferred. The IPv6 metric if the adapter does not carry IPv4.
    pub metric: u32,
    pub loopback: bool,
    /// Windows may send packets that carry this adapter's address through another adapter.
    /// Also true if Windows does not tell.
    pub weak_host_send: bool,
}

/// Lists the network adapters, disconnected ones included.
#[cfg(windows)]
pub fn adapters() -> crate::Result<Vec<Adapter>> {
    windows::adapters().map_err(crate::Error::ListAdapters)
}

/// Not supported on this system.
#[cfg(not(windows))]
pub fn adapters() -> crate::Result<Vec<Adapter>> {
    Err(crate::Error::BindDeviceNotSupported)
}

#[cfg(windows)]
mod windows {
    use std::{
        io,
        iter::successors,
        net::{IpAddr, Ipv4Addr, Ipv6Addr},
        num::NonZeroU32,
        ptr,
    };

    use windows_sys::Win32::{
        Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_NO_DATA, ERROR_SUCCESS},
        NetworkManagement::{
            IpHelper::{
                GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
                GetAdaptersAddresses, GetIpInterfaceEntry, IF_TYPE_SOFTWARE_LOOPBACK,
                IP_ADAPTER_ADDRESSES_LH, InitializeIpInterfaceEntry, MIB_IPINTERFACE_ROW,
            },
            Ndis::{IfOperStatusUp, NET_LUID_LH},
        },
        Networking::WinSock::{
            ADDRESS_FAMILY, AF_INET, AF_INET6, AF_UNSPEC, IpDadStatePreferred, SOCKADDR_IN,
            SOCKADDR_IN6, SOCKET_ADDRESS,
        },
    };

    use super::Adapter;

    /// The list can grow between asking for its size and reading it.
    const ATTEMPTS: usize = 5;

    pub(super) fn adapters() -> io::Result<Vec<Adapter>> {
        let mut size = 32 * 1024;
        for _ in 0..ATTEMPTS {
            // u64 gives the alignment that the structures need.
            let mut buffer = vec![0u64; (size as usize).div_ceil(size_of::<u64>())];
            let first: *mut IP_ADAPTER_ADDRESSES_LH = buffer.as_mut_ptr().cast();
            // SAFETY: the buffer is writable, aligned and at least `size` bytes long.
            let result = unsafe {
                GetAdaptersAddresses(
                    AF_UNSPEC.into(),
                    GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST,
                    ptr::null(),
                    first,
                    &mut size,
                )
            };
            match result {
                ERROR_SUCCESS => {
                    // SAFETY: Windows filled the buffer with a list whose pointers all lead into
                    // the buffer, which outlives this block. The result owns its data.
                    return Ok(unsafe {
                        linked(first.cast_const(), |a| a.Next)
                            .map(|entry| read_adapter(entry))
                            .collect()
                    });
                }
                ERROR_NO_DATA => return Ok(Vec::new()),
                ERROR_BUFFER_OVERFLOW => continue,
                error => return Err(io::Error::from_raw_os_error(error as i32)),
            }
        }
        Err(io::Error::other("the list of adapters keeps growing"))
    }

    /// Walks a linked list of the Windows API.
    ///
    /// # Safety
    /// `first` and every pointer that `next` returns must be null or valid for `'a`.
    unsafe fn linked<'a, T: 'a>(
        first: *const T,
        next: impl Fn(&T) -> *mut T,
    ) -> impl Iterator<Item = &'a T> {
        // SAFETY: promised by the caller.
        successors(unsafe { first.as_ref() }, move |node| unsafe {
            next(node).as_ref()
        })
    }

    /// # Safety
    /// `entry` must come from `GetAdaptersAddresses`, with its buffer still alive.
    unsafe fn read_adapter(entry: &IP_ADAPTER_ADDRESSES_LH) -> Adapter {
        // SAFETY: Windows fills this member of the union.
        let index_v4 = NonZeroU32::new(unsafe { entry.Anonymous1.Anonymous.IfIndex });
        let index_v6 = NonZeroU32::new(entry.Ipv6IfIndex);
        // SAFETY: the lists and addresses lie in the caller's buffer.
        let (addresses, dns_servers) = unsafe {
            (
                linked(entry.FirstUnicastAddress, |a| a.Next)
                    .filter(|a| a.DadState == IpDadStatePreferred)
                    .filter_map(|a| read_address(&a.Address))
                    .filter(|address| !is_link_local(address))
                    .collect(),
                linked(entry.FirstDnsServerAddress, |a| a.Next)
                    .filter_map(|a| read_address(&a.Address))
                    .filter(|address| !is_placeholder_dns(address))
                    .collect(),
            )
        };
        let weak_host_send = (index_v4.is_some() && sends_as_weak_host(entry.Luid, AF_INET))
            || (index_v6.is_some() && sends_as_weak_host(entry.Luid, AF_INET6));
        Adapter {
            // SAFETY: FriendlyName is a null-terminated string in the caller's buffer.
            name: unsafe { read_name(entry.FriendlyName) },
            if_type: entry.IfType,
            // SAFETY: Description is a null-terminated string in the caller's buffer.
            description: unsafe { read_name(entry.Description) },
            index_v4,
            index_v6,
            connected: entry.OperStatus == IfOperStatusUp,
            addresses,
            dns_servers,
            has_gateway: !entry.FirstGatewayAddress.is_null(),
            metric: if index_v4.is_some() {
                entry.Ipv4Metric
            } else {
                entry.Ipv6Metric
            },
            loopback: entry.IfType == IF_TYPE_SOFTWARE_LOOPBACK,
            weak_host_send,
        }
    }

    fn sends_as_weak_host(adapter: NET_LUID_LH, family: ADDRESS_FAMILY) -> bool {
        let mut row = MIB_IPINTERFACE_ROW::default();
        // SAFETY: `row` is a valid structure that both calls may write to.
        let result = unsafe {
            InitializeIpInterfaceEntry(&mut row);
            row.Family = family;
            row.InterfaceLuid = adapter;
            GetIpInterfaceEntry(&mut row)
        };
        result != ERROR_SUCCESS || row.WeakHostSend
    }

    /// # Safety
    /// The pointer in `address` must be null or lead to a socket address of its family.
    unsafe fn read_address(address: &SOCKET_ADDRESS) -> Option<IpAddr> {
        // SAFETY: promised by the caller; the family tells which structure it is.
        unsafe {
            match address.lpSockaddr.as_ref()?.sa_family {
                AF_INET => {
                    let v4 = &*address.lpSockaddr.cast::<SOCKADDR_IN>();
                    // Kept in network byte order, so the bytes are in reading order.
                    Some(Ipv4Addr::from(v4.sin_addr.S_un.S_addr.to_ne_bytes()).into())
                }
                AF_INET6 => {
                    let v6 = &*address.lpSockaddr.cast::<SOCKADDR_IN6>();
                    Some(Ipv6Addr::from(v6.sin6_addr.u.Byte).into())
                }
                _ => None,
            }
        }
    }

    /// # Safety
    /// `name` must point to a null-terminated UTF-16 string.
    unsafe fn read_name(name: *const u16) -> String {
        // SAFETY: promised by the caller.
        let units = unsafe {
            let length = (0..).take_while(|&i| *name.add(i) != 0).count();
            std::slice::from_raw_parts(name, length)
        };
        String::from_utf16_lossy(units)
    }

    fn is_link_local(address: &IpAddr) -> bool {
        match address {
            IpAddr::V4(v4) => v4.is_link_local(),
            IpAddr::V6(v6) => v6.is_unicast_link_local(),
        }
    }

    /// Windows lists fec0:0:0:ffff::1 to ::3 for adapters without an IPv6 DNS server.
    fn is_placeholder_dns(address: &IpAddr) -> bool {
        matches!(address, IpAddr::V6(v6) if v6.segments()[..4] == [0xfec0, 0, 0, 0xffff])
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn link_local_addresses_and_placeholder_dns_servers_are_recognised() {
            let ip = |text: &str| text.parse::<IpAddr>().unwrap();
            assert!(is_link_local(&ip("169.254.1.1")));
            assert!(is_link_local(&ip("fe80::1")));
            assert!(!is_link_local(&ip("10.0.0.1")));
            assert!(!is_link_local(&ip("fd00::1")));
            assert!(is_placeholder_dns(&ip("fec0:0:0:ffff::1")));
            assert!(!is_placeholder_dns(&ip("fec0::1")));
            assert!(!is_placeholder_dns(&ip("192.0.2.1")));
        }
    }
}
