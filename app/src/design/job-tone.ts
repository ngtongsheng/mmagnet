// The colour of a job's state, and the drawing that goes with it. The colours are in job-tone.css, and a card takes
// the library's hue.

import type { Hue, IconSlot } from "@ngtongsheng/design-system";
import { folderCheck, hand } from "./icon.tsx";

export const JOB_TONES = ["downloading", "checking", "held", "done", "idle"] as const;
/** `idle` is paused, waiting, or over without a result. */
export type JobTone = (typeof JOB_TONES)[number];

/** An idle job's card is plain white. */
export const TONE_HUE = {
  downloading: "blue",
  checking: "yellow",
  held: "coral",
  done: "green",
  idle: undefined,
} as const satisfies Record<JobTone, Hue | undefined>;

/** A waiting job and the "All" card pass `list` instead. */
export const TONE_ICON = {
  downloading: "download",
  checking: "search",
  held: hand,
  done: folderCheck,
  idle: "pause",
} as const satisfies Record<JobTone, IconSlot>;
