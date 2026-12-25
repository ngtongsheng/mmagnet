// Magnet's own part of the bar: the state of the VPN lock, and the actions.

import type { Vpn } from "../api.ts";
import { Button } from "../design/button.tsx";
import { IconButton } from "../design/icon-button.tsx";
import { StatusLine } from "../design/status-line.tsx";

function VpnLine({ vpn }: { vpn: Vpn }) {
  if (vpn.state === "open") return <StatusLine tone="off" text="VPN lock off" />;
  const adapter = vpn.adapter ? `, ${vpn.adapter}` : "";
  if (vpn.state === "locked") return <StatusLine tone="connected" text={`VPN lock on${adapter}`} />;
  return <StatusLine tone="disconnected" text={`VPN lock on${adapter} not connected`} />;
}

interface AppHeaderProps {
  /** Missing while the worker has not answered yet. */
  vpn?: Vpn;
  /** The actions are missing while there is no queue. */
  onVpn?: () => void;
  onSettings?: () => void;
  onAdd?: () => void;
}

export function AppHeader({ vpn, onVpn, onSettings, onAdd }: AppHeaderProps) {
  return (
    <>
      {vpn && <VpnLine vpn={vpn} />}
      <IconButton icon="shield" label="VPN lock" onClick={onVpn} disabled={!onVpn} />
      <IconButton icon="settings" label="Settings" onClick={onSettings} disabled={!onSettings} />
      <Button tone="black" onClick={onAdd} disabled={!onAdd}>
        Add
      </Button>
    </>
  );
}
