// A job in the list, and what the panel shows about it.

import { Card } from "../design/card.tsx";
import { Checkpoint, type CheckpointStep } from "../design/checkpoint.tsx";
import { JobRow } from "../design/job-row.tsx";
import { JOB_TONES, type JobTone } from "../design/job-tone.ts";
import { ProgressBar } from "../design/progress-bar.tsx";
import { SpeedCurve } from "../design/speed-curve.tsx";
import { StateIcon } from "../design/state-icon.tsx";
import { TransferRow } from "../design/transfer-row.tsx";
import { State, States } from "./state.tsx";

const press = () => {};

export function StateIconStates() {
  return (
    <States ground="surface">
      {JOB_TONES.map((tone) => (
        <State key={tone} name={tone === "idle" ? "idle, paused" : tone}>
          <StateIcon tone={tone} />
        </State>
      ))}
      <State name="idle, waiting">
        <StateIcon tone="idle" icon="list" />
      </State>
      <State name="idle, over">
        <StateIcon tone="idle" icon="close" />
      </State>
    </States>
  );
}

export function ProgressBarStates() {
  return (
    <States ground="surface">
      {(["downloading", "idle"] as const).flatMap((tone) =>
        [0, 0.62, 1].map((value) => (
          <State key={`${tone} ${value}`} name={`${tone}, ${value}`} width={130}>
            <ProgressBar label="Progress" tone={tone} value={value} />
          </State>
        )),
      )}
      <State name="no value: waiting" width={340}>
        <ProgressBar label="Waiting" tone="downloading" />
      </State>
    </States>
  );
}

export function TransferRowStates() {
  return (
    <States ground="surface">
      <State name="with a time" width={328}>
        <TransferRow name="Sintel (2010) 4K" time="41 min" progress={0.18} />
      </State>
      <State name="a long name, no speed" width={328}>
        <TransferRow name="Night.of.the.Living.Dead.1968.Remastered.1080p.mkv" time="No peers yet" progress={0.34} />
      </State>
      <State name="nothing known yet" width={328}>
        <TransferRow name="0123abcd" time="Getting files" />
      </State>
    </States>
  );
}

interface Row {
  name: string;
  tone: JobTone;
  text: string;
  icon?: "list" | "close";
  strong?: boolean;
  time?: string;
  progress?: number;
}

const ROWS: Row[] = [
  {
    name: "ubuntu-26.10-desktop-amd64.iso",
    tone: "downloading",
    text: "11.4 MB/s",
    strong: true,
    time: "3 min",
    progress: 0.62,
  },
  { name: "debian-13.2.0-amd64-DVD-1.iso", tone: "checking", text: "Checking" },
  { name: "Big Buck Bunny 1080p", tone: "held", text: "1 file held" },
  { name: "Night of the Living Dead (1968)", tone: "downloading", text: "No peer has the rest", progress: 0.34 },
  { name: "fedora-workstation-43.iso", tone: "idle", text: "Paused", progress: 0.71 },
  { name: "archlinux-2026.12.01-x86_64.iso", tone: "idle", icon: "list", text: "Waiting for a slot" },
  { name: "Tears of Steel", tone: "done", text: "In Downloads" },
  {
    name: "The.Complete.Public.Domain.Film.Collection.1920-1929.Remastered.2160p.HEVC-archive.example.mkv",
    tone: "idle",
    icon: "close",
    text: "Failed: the torrent file is damaged and cannot be read",
  },
];

export function JobRowStates() {
  return (
    <>
      {[false, true].map((selected) => (
        <Card key={String(selected)} tone="surface">
          {ROWS.map((row) => (
            <JobRow key={row.name} {...row} selected={selected} onPick={press} />
          ))}
        </Card>
      ))}
    </>
  );
}

const CURVES = {
  rising: [1, 12, 26, 33, 36, 32, 41, 44, 39, 48, 46, 51, 48, 52],
  "nothing arrives": [0, 0, 0],
  "one sample": [5],
  "no sample yet": [],
};

export function SpeedCurveStates() {
  return (
    <States>
      {JOB_TONES.map((tone) => (
        <State key={tone} name={tone} width={340}>
          <Card tone={tone}>
            <SpeedCurve samples={CURVES.rising} />
          </Card>
        </State>
      ))}
      {Object.entries(CURVES).map(([name, samples]) => (
        <State key={name} name={name} width={340}>
          <Card tone="downloading">
            <SpeedCurve samples={samples} />
          </Card>
        </State>
      ))}
    </States>
  );
}

const NAMES = ["Allowed type", "Content matches name", "Defender scan", "Marked as from the web"];

const steps = (...marks: [CheckpointStep["state"], string?][]): CheckpointStep[] =>
  marks.map(([state, word], at) => ({ name: NAMES[at], state, word }));

const CHECKS: { name: string; tone: JobTone; steps: CheckpointStep[] }[] = [
  { name: "not started", tone: "downloading", steps: steps(["open"], ["open"], ["open"], ["open"]) },
  {
    name: "running",
    tone: "checking",
    steps: steps(["passed", "Passed"], ["passed", "Passed"], ["running", "Scanning"], ["open"]),
  },
  { name: "failed", tone: "held", steps: steps(["failed", "Not allowed"], ["open"], ["open"], ["open"]) },
  {
    name: "passed",
    tone: "done",
    steps: steps(["passed", "Passed"], ["passed", "Passed"], ["passed", "Passed"], ["passed", "Passed"]),
  },
  {
    name: "every state, idle",
    tone: "idle",
    steps: steps(["passed", "Passed"], ["running", "Checking"], ["failed", "Failed"], ["open"]),
  },
];

export function CheckpointStates() {
  return (
    <States>
      {CHECKS.map((check) => (
        <State key={check.name} name={check.name} width={340}>
          <Card tone={check.tone}>
            <Checkpoint steps={check.steps} />
          </Card>
        </State>
      ))}
    </States>
  );
}
