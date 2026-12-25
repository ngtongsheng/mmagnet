// The top of the window: name, VPN lock, actions and the window's own buttons. Its free part drags the window.

import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Vpn } from "../api.ts";
import { Button } from "../design/button.tsx";
import { Heading } from "../design/heading.tsx";
import { IconButton } from "../design/icon-button.tsx";
import { StatusLine } from "../design/status-line.tsx";
import "./app-header.css";

function VpnLine({ vpn }: { vpn: Vpn }) {
  if (vpn.state === "open") return <StatusLine tone="off" text="VPN lock off" />;
  const adapter = vpn.adapter ? `, ${vpn.adapter}` : "";
  if (vpn.state === "locked") return <StatusLine tone="connected" text={`VPN lock on${adapter}`} />;
  return <StatusLine tone="disconnected" text={`VPN lock on${adapter} not connected`} />;
}

/** Without `vpn` while the worker has not answered yet, and without `onAdd` while there is no queue to add to. */
export function AppHeader({ vpn, onAdd }: { vpn?: Vpn; onAdd?: () => void }) {
  return (
    <header className="app-header" data-tauri-drag-region="deep">
      <Heading level="page">Magnet</Heading>
      {vpn && <VpnLine vpn={vpn} />}
      {/* The buttons without an action come with later features. */}
      <div className="app-header-tools">
        <IconButton icon="shield" label="VPN lock" disabled />
        <IconButton icon="settings" label="Settings" disabled />
      </div>
      <Button tone="black" onClick={onAdd} disabled={!onAdd}>
        Add
      </Button>
      <div className="app-header-window">
        <IconButton icon="minimise" label="Minimise" size="small" onClick={() => getCurrentWindow().minimize()} />
        <IconButton icon="maximise" label="Maximise" size="small" onClick={() => getCurrentWindow().toggleMaximize()} />
        <IconButton icon="close" label="Close" size="small" onClick={() => getCurrentWindow().close()} />
      </div>
    </header>
  );
}
