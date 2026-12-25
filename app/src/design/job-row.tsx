// A job in the list: state, name, progress, speed or what it waits for, and time left.

import { classNames } from "./class-names.ts";
import type { IconName } from "./icon.tsx";
import type { JobTone } from "./job-tone.ts";
import { ProgressBar } from "./progress-bar.tsx";
import { StateIcon } from "./state-icon.tsx";
import "./base.css";
import "./job-row.css";

interface JobRowProps {
  /** From a stranger. */
  name: string;
  tone: JobTone;
  /** As `StateIcon`'s. */
  icon?: IconName;
  /** The speed, or what the job is doing or waiting for. */
  text: string;
  /** `text` is a figure worth reading first, such as a speed. */
  strong?: boolean;
  /** Time left. */
  time?: string;
  /** 0 to 1. Left out: no bar. */
  progress?: number;
  selected: boolean;
  onPick: () => void;
}

export function JobRow({ name, tone, icon, text, strong, time, progress, selected, onPick }: JobRowProps) {
  return (
    <button type="button" className="ui-job-row" aria-current={selected} onClick={onPick}>
      <StateIcon tone={tone} icon={icon} />
      <span className="ui-job-row-name" title={name}>
        {name}
      </span>
      <span>{progress !== undefined && <ProgressBar label={name} tone={tone} value={progress} />}</span>
      <span className={classNames("ui-job-row-text", strong && "ui-job-row-strong")} title={text}>
        {text}
      </span>
      <span className="ui-job-row-time">{time}</span>
    </button>
  );
}
