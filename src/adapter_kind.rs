//! What an adapter seems to be, so that the window finds the VPN by itself. A guess from what Windows says about it:
//! the lock takes any adapter.

use serde::Serialize;

/// IANA interface types, as Windows reports them.
const PPP: u32 = 23;
/// WireGuard and Wintun.
const PROPRIETARY_VIRTUAL: u32 = 53;
const WIFI: u32 = 71;
const TUNNEL: u32 = 131;

/// OpenVPN's TAP adapter and its renamed copies say Ethernet, so the description decides.
const VPN_DESCRIPTIONS: [&str; 3] = ["tap-windows", "tap-win32", "vpn"];
/// Tunnels that Windows itself makes to carry IPv6: they hide nothing.
const TRANSITION_DESCRIPTIONS: [&str; 3] = ["teredo", "6to4", "ip-https"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AdapterKind {
    Vpn,
    /// Its tunnel hides the address only with an exit node.
    Tailscale,
    WiFi,
    Other,
}

pub fn adapter_kind(if_type: u32, description: &str, name: &str) -> AdapterKind {
    let description = description.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| description.contains(word));
    // Before the types: Tailscale uses Wintun.
    if says(&["tailscale"]) || name.to_lowercase().contains("tailscale") {
        AdapterKind::Tailscale
    } else if if_type == WIFI {
        AdapterKind::WiFi
    } else if says(&VPN_DESCRIPTIONS)
        || (matches!(if_type, PPP | PROPRIETARY_VIRTUAL | TUNNEL)
            && !says(&TRANSITION_DESCRIPTIONS))
    {
        AdapterKind::Vpn
    } else {
        AdapterKind::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vpn_is_told_from_the_other_adapters() {
        use AdapterKind::{Other, Tailscale, Vpn, WiFi};
        let cases = [
            (53, "WireGuard Tunnel", "wg0", Vpn),
            (53, "Wintun Userspace Tunnel", "Mullvad", Vpn),
            (6, "TAP-Windows Adapter V9", "Ethernet 3", Vpn),
            (23, "WAN Miniport (IKEv2)", "Office", Vpn),
            (131, "Some Tunnel Adapter", "Tunnel", Vpn),
            (53, "Tailscale Tunnel", "Tailscale", Tailscale),
            (71, "Intel(R) Wi-Fi 6E AX211 160MHz", "Wi-Fi", WiFi),
            (
                6,
                "Hyper-V Virtual Ethernet Adapter",
                "vEthernet (WSL (Hyper-V firewall))",
                Other,
            ),
            (
                6,
                "Bluetooth Device (Personal Area Network)",
                "Bluetooth Network Connection",
                Other,
            ),
            (131, "Microsoft Teredo Tunneling Adapter", "Teredo", Other),
            (999, "Something new", "Unknown", Other),
        ];
        for (if_type, description, name, expected) in cases {
            assert_eq!(adapter_kind(if_type, description, name), expected, "{name}");
        }
    }
}
