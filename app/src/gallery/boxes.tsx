// What fills a card or a screen.

import { Button, Card } from "@ngtongsheng/design-system";
import { DropArea } from "../design/drop-area.tsx";
import { EmptyArea } from "../design/empty-area.tsx";
import { Figure } from "../design/figure.tsx";
import { FileList } from "../design/file-list.tsx";
import { Heading } from "../design/heading.tsx";
import { JOB_TONES, TONE_HUE } from "../design/job-tone.ts";
import { Panel } from "../design/panel.tsx";
import { Paragraph } from "../design/paragraph.tsx";
import { StatusLine } from "../design/status-line.tsx";
import { State, States } from "./state.tsx";

const LONG = "The.Complete.Public.Domain.Film.Collection.1920-1929.Remastered.2160p.HEVC-archive.example.mkv";

export function PanelStates() {
  const actions = <Button size="small" label="Open" />;
  return (
    <States>
      <State name="with a figure">
        <Panel title="Magnet" aside="13.5 MB/s" actions={actions}>
          <Paragraph tone="soft">and 2 more</Paragraph>
        </Panel>
      </State>
      <State name="without">
        <Panel title="Magnet" actions={actions}>
          <Paragraph tone="soft">Nothing is downloading</Paragraph>
        </Panel>
      </State>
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

export function ParagraphStates() {
  return (
    <States ground="surface">
      <State name="soft" width={340}>
        <Paragraph tone="soft">Asking peers for the list, 12 seconds so far. Nothing is downloaded yet.</Paragraph>
      </State>
      <State name="plain, a long name" width={340}>
        <Paragraph tone="plain">{`${LONG} is not a video.`}</Paragraph>
      </State>
      {JOB_TONES.map((tone) => (
        <State key={tone} name={tone} width={340}>
          <Card hue={TONE_HUE[tone]}>
            <Paragraph tone="plain">Paused by you. Its data stays in quarantine.</Paragraph>
          </Card>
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
            <Card hue={TONE_HUE[tone]}>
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
          <Card hue={TONE_HUE[tone]}>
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
