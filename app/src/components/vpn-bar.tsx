// Says over the list that the VPN lock holds all downloads.

import { Button, Card, Notice, Stack } from "@ngtongsheng/design-system";
import type { Vpn } from "../api.ts";
import { Paragraph } from "../design/paragraph.tsx";
import { sentence } from "../details-view.ts";

/** Without a known adapter only the worker's reason says why. */
export function VpnBar({ vpn, onPick }: { vpn: Extract<Vpn, { state: "held" }>; onPick: () => void }) {
  const pick = <Button size="small" tone="white" label="VPN lock" onClick={onPick} />;
  if (vpn.adapter) {
    return (
      <Notice tone="failed" text={`${vpn.adapter} is not connected. Downloads wait and go on by themselves.`}>
        {pick}
      </Notice>
    );
  }
  // The worker's reason can be long, and a Notice is one line that cuts the rest.
  return (
    <Card hue="coral" title="The VPN lock holds all downloads.">
      <Paragraph tone="plain">{sentence(vpn.reason)}</Paragraph>
      <Stack direction="row" gap={8}>
        {pick}
      </Stack>
    </Card>
  );
}
