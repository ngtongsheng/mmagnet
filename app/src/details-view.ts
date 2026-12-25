// What the panel says about the chosen job: the words and numbers around its checks.

import type { Job, JobFile } from "./api.ts";
import { formatSize, formatSpeed, jobRow } from "./job-view.ts";

export interface JobAction {
  label: string;
  /** Left out: the feature comes later, and the button cannot act. */
  command?: "pause_job" | "resume_job" | "open_folder" | "files";
}

const OVER = { rejected: "Rejected", failed: "Failed", cancelled: "Cancelled" } as const;

const count = (number: number, noun: string) => `${number} ${noun}${number === 1 ? "" : "s"}`;

const size = (files: JobFile[]) => formatSize(files.reduce((sum, file) => sum + file.size, 0));

/** The files that are in Downloads. */
export const deliveredFiles = (job: Job): JobFile[] =>
  job.files.filter((file) => file.state === "clean" || file.state === "released");

/** The worker's reasons are written to go after a colon. */
const sentence = (text: string) => `${text.charAt(0).toUpperCase()}${text.slice(1)}${/[.!?]$/.test(text) ? "" : "."}`;

/** "3.8 of 6.1 GB", both in the unit of the whole. */
function amountOf(doneBytes: number, totalBytes: number): string {
  const whole = formatSize(totalBytes);
  const unit = whole.slice(whole.indexOf(" ") + 1);
  const scale = { GB: 1e9, MB: 1e6, KB: 1e3 }[unit] ?? 1;
  return `${(doneBytes / scale).toFixed(unit === "GB" ? 1 : 0)} of ${whole}`;
}

/** The line under the name. It leaves out what is not known. */
function summary(job: Job): string {
  const delivered = deliveredFiles(job);
  const known: string[] = [];
  switch (job.state) {
    case "checking":
      if (job.files.length > 0) known.push(size(job.files));
      known.push("complete");
      break;
    case "done":
      if (delivered.length > 0) known.push(size(delivered), `${count(delivered.length, "file")} in Downloads`);
      break;
    case "held": {
      const held = job.files.filter((file) => file.state === "held").length;
      if (delivered.length === 0) known.push(`${count(held, "file")} held`);
      else known.push(`${count(delivered.length, "file")} in Downloads`, `${held} held`);
      break;
    }
    case "rejected":
    case "failed":
    case "cancelled":
      known.push(OVER[job.state]);
      break;
    default: {
      const reached = job.progress ?? job.reached;
      if (reached && reached.totalBytes > 0) known.push(amountOf(reached.doneBytes, reached.totalBytes));
      else if (job.files.length > 0) known.push(size(job.files));
      if (job.peers !== null) known.push(count(job.peers, "peer"));
    }
  }
  return known.join(", ");
}

/** The large number: the speed while downloading, how far it got while it waits. */
function figure(job: Job): { value: string; unit: string } | undefined {
  if (job.state === "downloading") {
    const [value, unit] = formatSpeed(job.progress?.bytesPerSecond ?? 0).split(" ");
    return { value, unit };
  }
  const reached = job.progress ?? job.reached;
  if (job.state !== "queued" || !reached || reached.totalBytes === 0) return undefined;
  return { value: String(Math.floor((reached.doneBytes / reached.totalBytes) * 100)), unit: "%" };
}

/** A sentence about what happens to the job now. A download that does not move gets a title for it. */
function status(job: Job): { title?: string; sentence: string } | undefined {
  if (job.state === "checking") return { sentence: "Nothing leaves quarantine until all four pass." };
  if (job.state === "queued" && job.cause === "paused") {
    return { sentence: "Paused by you. Its data stays in quarantine." };
  }
  if (job.waiting === null) return undefined;
  const moving = job.state === "downloading" || job.state === "fetching";
  return { title: moving && job.cause ? jobRow(job).text : undefined, sentence: sentence(job.waiting) };
}

/** The buttons at the bottom of the panel. */
function actions(job: Job): JobAction[] {
  const remove: JobAction = { label: "Delete" };
  switch (job.state) {
    case "checking":
      return [{ label: "Files" }];
    case "done":
    case "held":
      return deliveredFiles(job).length > 0 ? [{ label: "Open folder", command: "open_folder" }, remove] : [remove];
    case "rejected":
    case "failed":
    case "cancelled":
      return [remove];
    default:
      return [
        job.paused ? { label: "Resume", command: "resume_job" } : { label: "Pause", command: "pause_job" },
        // The worker changes the choice of a job that waits or downloads.
        { label: "Files", command: job.state === "fetching" ? undefined : "files" },
        remove,
      ];
  }
}

export function jobDetails(job: Job) {
  const { name, tone } = jobRow(job);
  return {
    name,
    tone,
    summary: summary(job),
    figure: figure(job),
    curve: job.state === "downloading" && job.waiting === null,
    checksTitle: job.state === "checking" || job.state === "done" ? "Checkpoint" : "Before it reaches Downloads",
    status: status(job),
    problem: job.detail === null ? undefined : sentence(job.detail),
    actions: actions(job),
  };
}
