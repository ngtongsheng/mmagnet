# VPN lock

While the lock is on, all mmagnet traffic (peers, metadata, DHT, trackers, web seeds and DNS) leaves through one network
adapter or not at all. It is off by default and works on Windows only. Connect your VPN first.

In Magnet (the shield button) the lock is one switch, "Lock to VPN", which acts at once. It finds the VPN adapter by
itself: a connected one first. With several VPN adapters you choose one under the switch. "My VPN is not listed" shows
every other adapter, with a warning for one that is probably no VPN: the warning does not stop you. The guess comes from
the adapter's interface type and its driver's description (WireGuard, Wintun, PPP and tunnel adapters, and TAP or "VPN"
drivers count; Tailscale does not).

In the terminal interface (`v`) or on the command line you pick the adapter yourself:

```
mmagnet vpn list
mmagnet vpn lock "<name>"
mmagnet vpn check
```

A change takes effect at once, also for running downloads. Turning the lock off asks first in Magnet and in the
terminal interface.

How downloads wait:

- While the adapter is missing, has no address or cannot be used, jobs stay queued and say why, and the file list of a
  magnet link cannot be fetched. Jobs continue by themselves when the adapter is back, after a check of the data on
  disk. There is no fallback to another connection.
- Names are looked up at the DNS servers that Windows lists for the adapter. If it lists none, no name resolves and
  mmagnet says so.
- IPv6 is used only if the adapter has an IPv6 address. HTTP trackers are asked over IPv4 if the adapter has it, else
  over IPv6.
- An adapter with "weak host send" turned on is refused.

What the lock does not do:

- It cannot tell for certain whether the adapter is a VPN. Locked to your normal adapter, it hides nothing.
- A VPN that is connected but passes no traffic only makes downloads stall. Run the check to see that.
- A VPN that gives its adapter another name, for example per server, needs a new choice.
- It limits what mmagnet sends. Incoming UDP is not limited (`docs/debt.md`).
- It covers mmagnet's own traffic only, not Windows, Defender or your browser. A .torrent file that you open from a
  network share is read by Windows over your normal connection.
- A change of `config.toml` by hand applies when the background worker next starts.
- A background worker from before an update does not know the lock: `vpn lock` says so and exits 5.

The check runs only when you ask. It sends one request to `api.ipify.org` (`api6.ipify.org` for an adapter with IPv6
only) through the lock, and one over your normal connection to compare, which shows that service your normal address.
The normal connection is the other connected adapter with a gateway and the lowest metric. Verdicts: `hidden` (two
different addresses), `exposed` (the same one), `unknown` (no other adapter to compare with, or no answer there),
`no-connection` (nothing came through the lock) and `off`.
