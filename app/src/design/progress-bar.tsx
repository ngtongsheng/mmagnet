// How far a download has got.

import type { JobTone } from "./job-tone.ts";
import "./base.css";
import "./progress-bar.css";

interface ProgressBarProps {
  /** The accessible name. */
  label: string;
  /** `idle` has a softer fill. */
  tone: JobTone;
  /** 0 to 1. Left out: it is not known how long this takes, and a piece of the bar wanders. */
  value?: number;
}

export function ProgressBar({ label, tone, value }: ProgressBarProps) {
  return <progress className={`ui-progress ui-progress-${tone}`} aria-label={label} max={1} value={value} />;
}
