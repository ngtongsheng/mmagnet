// Says over the list that the VPN lock holds all downloads.

import { Button, Message, Notice } from "@ngtongsheng/design-system";
import type { Vpn } from "../api.ts";
import { sentence } from "../details-view.ts";

/** Without a known adapter only the worker's reason says why. */
export function VpnBar({ vpn, onPick }: { vpn: Extract<Vpn, { state: "held" }>; onPick: () => void }) {
  const pick = <Button size="small" tone="white" label="Change VPN lock" onClick={onPick} />;
  if (vpn.adapter) {
    return (
      <Notice tone="failed" text={`${vpn.adapter} is not connected. Downloads wait and go on by themselves.`}>
        {pick}
      </Notice>
    );
  }
  // The worker's reason can be long, and a Notice is one line that cuts the rest.
  return (
    <Message tone="failed" title="The VPN lock holds all downloads." lines={[sentence(vpn.reason)]}>
      {pick}
    </Message>
  );
}
