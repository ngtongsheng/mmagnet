// A job in the list: state, name, progress, speed or what it waits for, and time left.

import { type IconSlot, ProgressBar, Stack } from "@ngtongsheng/design-system";
import { classNames } from "./class-names.ts";
import type { JobTone } from "./job-tone.ts";
import { StateIcon } from "./state-icon.tsx";
import "./base.css";
import "./job-row.css";

interface JobRowProps {
  /** From a stranger. */
  name: string;
  tone: JobTone;
  /** As `StateIcon`'s. */
  icon?: IconSlot;
  /** The speed, or what the job is doing or waiting for. */
  text: string;
  /** `text` is a figure worth reading first, such as a speed. */
  strong?: boolean;
  /** Time left. */
  time?: string;
  /** 0 to 1. Left out: no bar. */
  progress?: number;
  selected: boolean;
  /** A click, with the keys held at it. */
  onPick: (keys: { ctrlKey: boolean; shiftKey: boolean }) => void;
  /** A double click without Ctrl or Shift. */
  onOpen?: () => void;
}

/** A bar that stands still for a job that does. */
const barTone = (tone: JobTone) => (tone === "done" ? "done" : tone === "idle" ? "idle" : "working");

export function JobRow({ name, tone, icon, text, strong, time, progress, selected, onPick, onOpen }: JobRowProps) {
  return (
    <button
      type="button"
      className="ui-job-row"
      aria-pressed={selected}
      // Shift+click selects rows and must not mark text.
      onMouseDown={(event) => event.shiftKey && event.preventDefault()}
      onClick={onPick}
      onDoubleClick={(event) => !event.ctrlKey && !event.shiftKey && onOpen?.()}
    >
      <Stack as="span" direction="row" gap={16} align="center">
        <StateIcon tone={tone} icon={icon} />
        <span className="ui-job-row-name" title={name}>
          {name}
        </span>
        <span className="ui-job-row-bar">
          {progress !== undefined && <ProgressBar label={name} tone={barTone(tone)} value={progress} />}
        </span>
        <span className={classNames("ui-job-row-text", strong && "ui-job-row-strong")} title={text}>
          {text}
        </span>
        <span className="ui-job-row-time">{time}</span>
      </Stack>
    </button>
  );
}
