import { expect, test } from "vitest";
import type { Adapter } from "../api.ts";
import { adapterState, adapterWarning, foundVpn } from "./vpn-adapters.ts";

const adapter = (name: string, changes: Partial<Adapter> = {}): Adapter => ({
  name,
  kind: "vpn",
  connected: true,
  problem: null,
  ...changes,
});

test("the lock takes a connected VPN by itself, else any VPN, and nothing that is none", () => {
  const away = adapter("TAP", { connected: false });
  const wifi = adapter("Wi-Fi", { kind: "wifi" });
  expect(foundVpn([wifi, away, adapter("WireGuard")])?.name).toBe("WireGuard");
  expect(foundVpn([wifi, away])?.name).toBe("TAP");
  expect(foundVpn([wifi, adapter("gone", { kind: null })])).toBeUndefined();
});

test("an adapter that is no VPN has a warning, a VPN and an unknown one have none", () => {
  expect(adapterWarning(adapter("Wi-Fi", { kind: "wifi" }))).toBe("Wi-Fi is not a VPN. This lock would hide nothing.");
  expect(adapterWarning(adapter("Tailscale", { kind: "tailscale" }))).toContain("exit node");
  expect(adapterWarning(adapter("Ethernet", { kind: "other" }))).toContain("does not look like a VPN");
  expect(adapterWarning(adapter("WireGuard"))).toBeUndefined();
  expect(adapterWarning(adapter("gone", { kind: null }))).toBeUndefined();
});

test("the state under the switch says why a connected adapter would not do", () => {
  expect(adapterState(adapter("WireGuard"))).toBe("WireGuard, connected");
  expect(adapterState(adapter("WireGuard", { connected: false }))).toBe("WireGuard, not connected");
  expect(adapterState(adapter("WireGuard", { problem: "It has no address." }))).toBe("WireGuard. It has no address.");
});
