// Says over the list that the VPN lock holds all downloads.

import type { Vpn } from "../api.ts";
import { shield } from "../design/icon.tsx";
import { NoticeBar } from "../design/notice-bar.tsx";
import { sentence } from "../details-view.ts";

/** Without a known adapter only the worker's reason says why. */
export function VpnBar({ vpn, onPick }: { vpn: Extract<Vpn, { state: "held" }>; onPick: () => void }) {
  return (
    <NoticeBar
      icon={shield}
      title={vpn.adapter ? `${vpn.adapter} is not connected.` : "The VPN lock holds all downloads."}
      text={vpn.adapter ? "Downloads wait and go on by themselves." : sentence(vpn.reason)}
      label="VPN lock"
      onClick={onPick}
    />
  );
}
