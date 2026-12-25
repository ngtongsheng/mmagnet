// What the main screen says about a job: its tone, its filter, the words and numbers of its row.

import type { IconName } from "@ngtongsheng/design-system";
import type { Cause, Job, JobState } from "./api.ts";
import type { JobTone } from "./design/job-tone.ts";

/** "all", or the jobs of one tone. A grey job shows only under "all". */
export type Filter = "all" | Exclude<JobTone, "idle">;

const TONES: Record<JobState, JobTone> = {
  queued: "idle",
  fetching: "downloading",
  downloading: "downloading",
  checking: "checking",
  done: "done",
  held: "held",
  rejected: "idle",
  failed: "idle",
  cancelled: "idle",
};

/** States that say all there is to say in a row. */
const STATE_TEXT: Partial<Record<JobState, string>> = {
  checking: "Checking",
  done: "In Downloads",
  rejected: "Rejected",
  failed: "Failed",
  cancelled: "Cancelled",
};

const CAUSE_TEXT: Record<Cause, string> = {
  paused: "Paused",
  "disk-full": "Disk full",
  "network-held": "Waiting for VPN",
  "no-slot": "Waiting for a slot",
  "file-list": "Getting files",
  "disk-check": "Checking disk",
  "no-peers": "No peers yet",
  "no-answer": "No peer answers",
  "no-complete-copy": "No peer has the rest",
  "peers-silent": "Peers send nothing",
};

export const jobName = (job: Job): string => job.name ?? job.infoHash.slice(0, 8);

export const inFilter = (job: Job, filter: Filter): boolean => filter === "all" || TONES[job.state] === filter;

export const countJobs = (jobs: Job[], filter: Filter): number => jobs.filter((job) => inFilter(job, filter)).length;

/** The job with that id, or the first if the list does not have it. */
export const chosenJob = (jobs: Job[], id: string | undefined): Job | undefined =>
  jobs.find((job) => job.id === id) ?? jobs[0];

/** What a click on a notification changes: its job, under "all". Nothing if the queue does not have it. */
export const shownJob = (jobs: Job[], id: string): { filter: Filter; chosenId: string } | undefined =>
  jobs.some((job) => job.id === id) ? { filter: "all", chosenId: id } : undefined;

/** What a row of the list shows of a job. */
export function jobRow(job: Job) {
  const tone = TONES[job.state];
  const progress = job.progress;
  const speed = tone === "downloading" ? (progress?.bytesPerSecond ?? 0) : 0;
  const reached = tone === "downloading" || tone === "idle" ? (progress ?? job.reached) : null;
  return {
    name: jobName(job),
    tone,
    icon: jobIcon(job),
    text: speed > 0 ? formatSpeed(speed) : stateText(job),
    strong: speed > 0,
    time: progress && speed > 0 ? formatTimeLeft((progress.totalBytes - progress.doneBytes) / speed) : undefined,
    progress: reached && reached.totalBytes > 0 ? Math.min(reached.doneBytes / reached.totalBytes, 1) : undefined,
  };
}

/** Undefined for the tone's own drawing. */
function jobIcon(job: Job): IconName | undefined {
  // Waiting for the VPN is drawn like a pause.
  if (job.state === "queued") return job.paused || job.cause === "network-held" ? undefined : "list";
  return TONES[job.state] === "idle" ? "close" : undefined;
}

/** For a job that moves no bytes. An older worker gives no cause, only its sentence. */
function stateText(job: Job): string {
  if (job.state === "held") {
    const held = job.files.filter((file) => file.state === "held").length;
    return `${held} ${held === 1 ? "file" : "files"} held`;
  }
  if (job.web && job.cause === "no-answer") return STATE_TEXT[job.state] ?? "No answer";
  return STATE_TEXT[job.state] ?? (job.cause ? CAUSE_TEXT[job.cause] : (job.waiting ?? ""));
}

/** Decimal units: GB with one decimal, smaller ones whole. */
export function formatSize(bytes: number): string {
  // The limits are where rounding would give 1000 of the smaller unit.
  if (bytes >= 999.5e6) return `${(bytes / 1e9).toFixed(1)} GB`;
  if (bytes >= 999.5e3) return `${Math.round(bytes / 1e6)} MB`;
  if (bytes >= 999.5) return `${Math.round(bytes / 1e3)} KB`;
  return `${bytes} B`;
}

export function formatSpeed(bytesPerSecond: number): string {
  if (bytesPerSecond > 0 && bytesPerSecond < 1e5) return `${formatSize(bytesPerSecond)}/s`;
  return `${(bytesPerSecond / 1e6).toFixed(1).replace(/^0\.0$/, "0")} MB/s`;
}

export function formatTimeLeft(seconds: number): string {
  if (seconds < 60) return "<1 min";
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.round(seconds / 3600);
  if (hours < 24) return `${hours} h`;
  return `${Math.round(seconds / 86_400)} d`;
}
