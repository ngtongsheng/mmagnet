// The download speed of each job over the last five minutes. Kept in the page only.

import type { Job } from "./api.ts";

export const HISTORY_MS = 5 * 60_000;

export interface SpeedSample {
  /** When the queue answered, in milliseconds. */
  at: number;
  bytesPerSecond: number;
}

/** By job id, oldest sample first. */
export type SpeedHistory = ReadonlyMap<string, readonly SpeedSample[]>;

/** The history after one more answer. A job that left the queue is dropped with its samples. */
export function recordSpeeds(history: SpeedHistory, jobs: Job[], now: number): SpeedHistory {
  return new Map(
    jobs.map((job) => {
      const kept = (history.get(job.id) ?? []).filter((sample) => now - sample.at <= HISTORY_MS);
      if (job.state !== "downloading" || !job.progress) return [job.id, kept];
      return [job.id, [...kept, { at: now, bytesPerSecond: job.progress.bytesPerSecond }]];
    }),
  );
}
