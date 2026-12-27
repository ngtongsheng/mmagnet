// What the panel says about the chosen job: the words and numbers around its checks.

import type { AlsoRemove, HeldReason, Job, JobFile } from "./api.ts";
import { formatSize, formatSpeed, jobRow } from "./job-view.ts";

export interface JobAction {
  label: string;
  /** Left out: the button cannot act now. */
  command?: "pause_job" | "resume_job" | "open_folder" | "files" | "delete";
}

const OVER = { rejected: "Rejected", failed: "Failed", cancelled: "Cancelled" } as const;

export const count = (number: number, noun: string) => `${number} ${noun}${number === 1 ? "" : "s"}`;

const size = (files: JobFile[]) => formatSize(files.reduce((sum, file) => sum + file.size, 0));

/** The files that are in Downloads. */
export const deliveredFiles = (job: Job): JobFile[] =>
  job.files.filter((file) => file.state === "clean" || file.state === "released");

/** The worker's reasons are written to go after a colon. */
export const sentence = (text: string) =>
  `${text.charAt(0).toUpperCase()}${text.slice(1)}${/[.!?]$/.test(text) ? "" : "."}`;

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
      if (job.peers !== null && !job.web) known.push(count(job.peers, "peer"));
    }
  }
  return known.join(", ");
}

/** The large number: the speed while downloading, how far it got while it waits. */
function figure(job: Job): { value: string; note: string } | undefined {
  if (job.state === "downloading") {
    const [value, note] = formatSpeed(job.progress?.bytesPerSecond ?? 0).split(" ");
    return { value, note };
  }
  const reached = job.progress ?? job.reached;
  if (job.state !== "queued" || !reached || reached.totalBytes === 0) return undefined;
  return { value: String(Math.floor((reached.doneBytes / reached.totalBytes) * 100)), note: "%" };
}

/** A sentence about what happens to the job now. A download that does not move gets a title for it. */
function status(job: Job): { title?: string; sentence: string } | undefined {
  if (job.state === "queued" && job.cause === "paused") {
    return { sentence: "Paused by you. Its data stays in quarantine." };
  }
  if (job.waiting === null) return undefined;
  const moving = job.state === "downloading" || job.state === "fetching";
  return { title: moving && job.cause ? jobRow(job).text : undefined, sentence: sentence(job.waiting) };
}

/** The buttons at the bottom of the panel. */
function actions(job: Job): JobAction[] {
  const remove: JobAction = { label: "Delete", command: "delete" };
  switch (job.state) {
    case "checking":
      return job.web ? [] : [{ label: "Choose files" }];
    case "done":
    case "held":
      return deliveredFiles(job).length > 0 ? [{ label: "Open folder", command: "open_folder" }, remove] : [remove];
    case "rejected":
    case "failed":
    case "cancelled":
      return [remove];
    default: {
      const pause: JobAction = job.paused
        ? { label: "Resume", command: "resume_job" }
        : { label: "Pause", command: "pause_job" };
      // A web download is one file, so there is nothing to choose.
      if (job.web) return [pause, remove];
      // The worker changes the choice of a job that waits or downloads.
      return [pause, { label: "Choose files", command: job.state === "fetching" ? undefined : "files" }, remove];
    }
  }
}

export const offersOpenFolder = (job: Job): boolean => actions(job).some(({ command }) => command === "open_folder");

/** What is known of how large a job is, or 0. */
function knownSize(job: Job): number {
  const total = (job.progress ?? job.reached)?.totalBytes;
  return total || job.files.reduce((sum, file) => sum + file.size, 0);
}

/** The panel of two or more selected jobs. */
export function severalDetails(jobs: Job[]): { title: string; size: string | undefined } {
  const bytes = jobs.reduce((sum, job) => sum + knownSize(job), 0);
  return { title: `${jobs.length} selected`, size: bytes > 0 ? formatSize(bytes) : undefined };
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

/** A tick box of the delete question. */
export interface RemoveBox {
  what: keyof AlsoRemove;
  label: string;
  /** How it starts. */
  ticked: boolean;
}

/** As in the terminal: delivered files stay unless ticked; the .torrent file goes unless unticked. */
export function removeBoxes(job: Job): RemoveBox[] {
  const boxes: RemoveBox[] = [];
  const delivered = deliveredFiles(job).length;
  if (delivered > 0) {
    const label = `Also move ${count(delivered, "delivered file")} to the Recycle Bin`;
    boxes.push({ what: "downloads", label, ticked: false });
  }
  if (job.torrent !== null) {
    boxes.push({ what: "torrent", label: `Also move ${job.torrent} to the Recycle Bin`, ticked: true });
  }
  return boxes;
}

/** What a delete takes with it from quarantine that the user may still have wanted. */
export function heldLoss(job: Pick<Job, "files">): string | undefined {
  const held = job.files.filter((file) => file.state === "held" && file.reason !== "missing").length;
  if (held === 0) return undefined;
  return `${count(held, "held file")} ${held === 1 ? "is" : "are"} deleted for good.`;
}

/** Programs and scripts that Windows runs when they are opened. */
const RUNNABLE = new Set(
  "appx bat cmd com cpl exe hta jar js jse lnk msc msi msix msp pif ps1 py pyw reg scr sh vb vbe vbs wsf wsh".split(
    " ",
  ),
);

const PROGRAM = "It is a program and was held for that reason. Once opened, it can do anything you can do on this PC.";

/** Why releasing a held file is a risk, or undefined where it cannot be released. */
export function releaseWarning({ name, reason }: { name: string; reason: HeldReason }): string | undefined {
  switch (reason) {
    case "not-allowlisted":
      return RUNNABLE.has(name.slice(name.lastIndexOf(".") + 1).toLowerCase())
        ? PROGRAM
        : "Its type is not on your list of allowed types and it was held for that reason.";
    case "type-mismatch":
      return "Its content does not match its name.";
    case "unscanned":
      return "No virus scan has vouched for it.";
    case "not-moved":
      return "It passed every check but could not be moved.";
    case "threat":
    case "missing":
      return undefined;
  }
}
