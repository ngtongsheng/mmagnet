// Boxes, and what only stands in them.

import { Button } from "../design/button.tsx";
import { Card } from "../design/card.tsx";
import { DropArea } from "../design/drop-area.tsx";
import { EmptyArea } from "../design/empty-area.tsx";
import { Figure } from "../design/figure.tsx";
import { FileList } from "../design/file-list.tsx";
import { Heading } from "../design/heading.tsx";
import { JOB_TONES } from "../design/job-tone.ts";
import { Notice } from "../design/notice.tsx";
import { NoticeBar } from "../design/notice-bar.tsx";
import { Panel } from "../design/panel.tsx";
import { StatusLine } from "../design/status-line.tsx";
import { State, States } from "./state.tsx";

const LONG = "The.Complete.Public.Domain.Film.Collection.1920-1929.Remastered.2160p.HEVC-archive.example.mkv";

export function PanelStates() {
  const actions = <Button tone="black">Open</Button>;
  return (
    <States>
      <State name="with a figure">
        <Panel title="Magnet" aside="13.5 MB/s" actions={actions}>
          <Notice tone="soft">and 2 more</Notice>
        </Panel>
      </State>
      <State name="without">
        <Panel title="Magnet" actions={actions}>
          <Notice tone="soft">Nothing is downloading</Notice>
        </Panel>
      </State>
    </States>
  );
}

export function CardStates() {
  return (
    <States>
      <State name="surface" width={340}>
        <Card tone="surface">A row of the list</Card>
      </State>
      {JOB_TONES.map((tone) => (
        <State key={tone} name={`${tone}, with a group box and a divided part`} width={340}>
          <Card tone={tone}>
            <Heading level="title">Tears of Steel</Heading>
            <Card tone="group">A box on the coloured card</Card>
            <Card tone="divided">A part under a line</Card>
            <div className="gallery-row">
              <Button tone="black">Open folder</Button>
              <Button tone="white">Delete</Button>
            </div>
          </Card>
        </State>
      ))}
    </States>
  );
}

export function HeadingStates() {
  return (
    <States ground="surface">
      <State name="page">
        <Heading level="page">Magnet</Heading>
      </State>
      <State name="title" width={340}>
        <Heading level="title">ubuntu-26.10-desktop-amd64.iso</Heading>
      </State>
      <State name="title, long name" width={340}>
        <Heading level="title">{LONG}</Heading>
      </State>
      <State name="section">
        <Heading level="section">Checkpoint</Heading>
      </State>
    </States>
  );
}

export function NoticeStates() {
  return (
    <States>
      <State name="soft, on white" width={340}>
        <Card tone="surface">
          <Notice tone="soft">Asking peers for the list, 12 seconds so far. Nothing is downloaded yet.</Notice>
        </Card>
      </State>
      <State name="warning, on white" width={470}>
        <Card tone="surface">
          <Notice tone="warning">No virus scan has vouched for it.</Notice>
        </Card>
      </State>
      {(["done", "warning", "plain"] as const).map((tone) => (
        <State key={`box ${tone}`} name={`result box, ${tone}`} width={470}>
          <Card tone="surface">
            <Notice title="Your address is hidden" tone={tone}>
              check.example sees 203.0.113.24, not 198.51.100.7.
            </Notice>
          </Card>
        </State>
      ))}
      {JOB_TONES.map((tone) => (
        <State key={tone} name={tone} width={340}>
          <Card tone={tone}>
            <Notice tone="plain">Paused by you. Its data stays in quarantine.</Notice>
            <Notice title="No peer has the rest" tone="group">
              3 peers are connected, but none has the missing 1.4 GB. It goes on by itself when one appears.
            </Notice>
          </Card>
        </State>
      ))}
    </States>
  );
}

export function NoticeBarStates() {
  return (
    <States>
      {[false, true].map((disabled) => (
        <State key={String(disabled)} name={disabled ? "action off" : "with its action"} width={700}>
          <NoticeBar
            icon="shield"
            title="WireGuard is not connected."
            text="Downloads wait and go on by themselves."
            label="VPN lock"
            onClick={() => {}}
            disabled={disabled}
          />
        </State>
      ))}
    </States>
  );
}

export function FigureStates() {
  return (
    <>
      <States ground="surface">
        <State name="speed">
          <Figure text="11.4" unit="MB/s" />
        </State>
        <State name="part done">
          <Figure text="71" unit="%" />
        </State>
      </States>
      <States>
        {JOB_TONES.map((tone) => (
          <State key={tone} name={tone} width={180}>
            <Card tone={tone}>
              <Figure text="0" unit="MB/s" />
            </Card>
          </State>
        ))}
      </States>
    </>
  );
}

const FILES = [
  { name: "Tears of Steel.mkv", size: "738 MB" },
  { name: "Tears of Steel.srt", size: "38 KB" },
  { name: LONG, size: "4.2 GB" },
];

export function FileListStates() {
  return (
    <States>
      {JOB_TONES.map((tone) => (
        <State key={tone} name={`${tone}, one long name`} width={340}>
          <Card tone={tone}>
            <FileList files={FILES} />
          </Card>
        </State>
      ))}
    </States>
  );
}

export function StatusLineStates() {
  return (
    <States>
      <State name="connected">
        <StatusLine tone="connected" text="VPN lock on, WireGuard" />
      </State>
      <State name="disconnected">
        <StatusLine tone="disconnected" text="VPN lock on, WireGuard not connected" />
      </State>
      <State name="off">
        <StatusLine tone="off" text="VPN lock off" />
      </State>
      <State name="long" width={220}>
        <StatusLine tone="connected" text="VPN lock on, an adapter with a very long name" />
      </State>
    </States>
  );
}

export function DropAreaStates() {
  return (
    <>
      <div className="gallery-tall">
        <DropArea title="Drop to choose files" name="cosmos-laundromat.torrent" inPlace />
      </div>
      <div className="gallery-tall">
        <DropArea title="Drop to choose files" name={LONG} inPlace />
      </div>
      <div className="gallery-tall">
        <DropArea title="Drop one .torrent file" inPlace />
      </div>
    </>
  );
}

export function EmptyAreaStates() {
  return (
    <div className="gallery-tall">
      <EmptyArea
        label="Add a download"
        title="Paste a link or drop a file"
        hint="Files are checked before they reach your Downloads folder."
        onClick={() => {}}
      />
    </div>
  );
}
