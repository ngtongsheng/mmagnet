// Says over the list that the VPN lock holds all downloads.

import { Button, Notice } from "@ngtongsheng/design-system";
import type { Vpn } from "../api.ts";
import { sentence } from "../details-view.ts";

/** Without a known adapter only the worker's reason says why. */
export function VpnBar({ vpn, onPick }: { vpn: Extract<Vpn, { state: "held" }>; onPick: () => void }) {
  const text = vpn.adapter
    ? `${vpn.adapter} is not connected. Downloads wait and go on by themselves.`
    : `The VPN lock holds all downloads. ${sentence(vpn.reason)}`;
  return (
    <Notice tone="failed" text={text}>
      <Button size="small" tone="white" label="VPN lock" onClick={onPick} />
    </Notice>
  );
}
