// Which adapter the VPN lock dialog means, and what it says about it.

import type { Adapter } from "../api.ts";

/** The one the lock would take by itself: a connected VPN, else a VPN. */
export function foundVpn(adapters: Adapter[]): Adapter | undefined {
  const vpns = adapters.filter(({ kind }) => kind === "vpn");
  return vpns.find(({ connected }) => connected) ?? vpns[0];
}

/** Under the switch. */
export function adapterState({ name, connected, problem }: Adapter): string {
  if (!connected) return `${name}, not connected`;
  return problem ? `${name}. ${problem}` : `${name}, connected`;
}

/** Why a lock to this adapter may hide nothing. Never in the way of it. */
export function adapterWarning({ name, kind }: Adapter): string | undefined {
  if (kind === "wifi") return `${name} is not a VPN. This lock would hide nothing.`;
  if (kind === "tailscale") return "Tailscale hides your address only with an exit node.";
  if (kind === "other") return "This does not look like a VPN. If it is not one, the lock hides nothing.";
  return undefined;
}
