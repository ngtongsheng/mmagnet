use std::{io, net::IpAddr, num::NonZeroU32, os::windows::io::AsRawSocket};

use windows_sys::Win32::Networking::WinSock::{
    IP_UNICAST_IF, IPPROTO_IP, IPPROTO_IPV6, IPV6_UNICAST_IF, IPV6_V6ONLY, getsockopt, setsockopt,
};

use crate::Adapter;

/// The index of the loopback adapter, the same on every Windows. A socket on it reaches no other
/// computer.
const LOOPBACK_INDEX: NonZeroU32 = NonZeroU32::MIN;

#[derive(Debug, Clone)]
pub(super) struct AdapterPin {
    index_v4: Option<NonZeroU32>,
    index_v6: Option<NonZeroU32>,
    addresses: Vec<IpAddr>,
}

impl AdapterPin {
    pub(super) fn new(adapter: &Adapter) -> Self {
        Self {
            index_v4: adapter.index_v4,
            index_v6: adapter.index_v6,
            addresses: adapter.addresses.clone(),
        }
    }

    /// An IPv6 socket can carry IPv4 too, so then both of its families are pinned.
    pub(super) fn apply(&self, socket: &socket2::Socket, is_v6: bool) -> io::Result<()> {
        // Index 0 would undo the pin: Windows would choose the adapter again. So a family that the
        // adapter does not carry goes to the loopback adapter, where it cannot leave this computer.
        let index_v4 = self.index_v4.unwrap_or(LOOPBACK_INDEX).get();
        let index_v6 = self.index_v6.unwrap_or(LOOPBACK_INDEX).get();
        // IPv4 wants the index in network byte order, IPv6 in host byte order.
        if is_v6 {
            set_option(socket, IPPROTO_IPV6, IPV6_UNICAST_IF, index_v6)?;
            // Windows refuses the IPv4 option on a socket that carries IPv6 only.
            if carries_only_v6(socket)? {
                return Ok(());
            }
        }
        set_option(socket, IPPROTO_IP, IP_UNICAST_IF, index_v4.to_be())
    }

    /// The adapter's address of one family. Private IPv6 addresses (fc00::/7) come last: they do
    /// not reach the internet if the adapter also has a public one.
    pub(super) fn source_address(&self, is_v6: bool) -> Option<IpAddr> {
        self.addresses
            .iter()
            .copied()
            .filter(|address| address.is_ipv6() == is_v6)
            .min_by_key(|address| matches!(address, IpAddr::V6(v6) if v6.is_unique_local()))
    }
}

/// `Socket::only_v6` panics on Windows.
fn carries_only_v6(socket: &socket2::Socket) -> io::Result<bool> {
    let mut value = 0u32;
    let mut length = size_of::<u32>() as i32;
    // SAFETY: the socket is open, and the pointer and length describe `value`.
    let result = unsafe {
        getsockopt(
            socket.as_raw_socket() as _,
            IPPROTO_IPV6,
            IPV6_V6ONLY,
            (&raw mut value).cast(),
            &mut length,
        )
    };
    check(result)?;
    Ok(value != 0)
}

fn set_option(socket: &socket2::Socket, level: i32, option: i32, value: u32) -> io::Result<()> {
    // SAFETY: the socket is open, and the pointer and length describe `value`.
    let result = unsafe {
        setsockopt(
            socket.as_raw_socket() as _,
            level,
            option,
            (&raw const value).cast(),
            size_of::<u32>() as i32,
        )
    };
    check(result)
}

fn check(result: i32) -> io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        // The same value as WSAGetLastError.
        Err(io::Error::last_os_error())
    }
}
