// What the tray's panel says about the queue, and what its Pause all picks.

import type { Job } from "../api.ts";
import { formatSpeed, jobRow } from "../job-view.ts";

const MOST_ROWS = 3;

/** The downloads that run: their total speed, three rows at most, and a sentence for what the rows leave out. */
export function trayView(jobs: Job[]) {
  const running = jobs.filter((job) => !job.paused && (job.state === "fetching" || job.state === "downloading"));
  const speed = running.reduce((sum, job) => sum + (job.progress?.bytesPerSecond ?? 0), 0);
  const more = running.length - MOST_ROWS;
  return {
    speed: running.length > 0 ? formatSpeed(speed) : undefined,
    rows: running.slice(0, MOST_ROWS).map((job) => {
      const { name, time, text, progress } = jobRow(job);
      return { id: job.id, name, time: time ?? text, progress };
    }),
    note: running.length === 0 ? "Nothing is downloading" : more > 0 ? `and ${more} more` : undefined,
  };
}

/** The ids that Pause all pauses. The queued ones are first, so that none starts in a slot that a pause frees. */
export function pausable(jobs: Job[]): string[] {
  const unpaused = jobs.filter((job) => !job.paused);
  const queued = unpaused.filter((job) => job.state === "queued");
  const running = unpaused.filter((job) => job.state === "fetching" || job.state === "downloading");
  return [...queued, ...running].map((job) => job.id);
}
