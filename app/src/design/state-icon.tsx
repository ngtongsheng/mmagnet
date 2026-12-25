// The coloured square that says what state a job is in.

import type { IconSlot } from "@ngtongsheng/design-system";
import { drawn } from "./icon.tsx";
import { type JobTone, TONE_ICON } from "./job-tone.ts";
import "./base.css";
import "./job-tone.css";
import "./state-icon.css";

interface StateIconProps {
  tone: JobTone;
  /** In place of the tone's own drawing: `list` for a job that waits, `close` for one that is over. */
  icon?: IconSlot;
}

export function StateIcon({ tone, icon = TONE_ICON[tone] }: StateIconProps) {
  return <span className={`ui-state-icon ui-tone-${tone}`}>{drawn(icon)}</span>;
}
