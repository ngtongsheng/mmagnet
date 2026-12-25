// The Rust side of the window. The types mirror `src-tauri/src/queue_snapshot.rs`; `queue-sample.json` is a real answer.

import { invoke } from "@tauri-apps/api/core";

const JOB_STATES = [
  "queued",
  "fetching",
  "downloading",
  "checking",
  "done",
  "held",
  "rejected",
  "failed",
  "cancelled",
] as const;
export type JobState = (typeof JOB_STATES)[number];

const CAUSES = [
  "paused",
  "disk-full",
  "network-held",
  "no-slot",
  "file-list",
  "disk-check",
  "no-peers",
  "no-answer",
  "no-complete-copy",
  "peers-silent",
] as const;
export type Cause = (typeof CAUSES)[number];

const GATE_STEPS = ["allowed-type", "content", "scan", "move"] as const;
export type GateStep = (typeof GATE_STEPS)[number];

const HELD_REASONS = ["not-allowlisted", "type-mismatch", "unscanned", "threat", "missing", "not-moved"] as const;
export type HeldReason = (typeof HELD_REASONS)[number];

export interface Reached {
  doneBytes: number;
  totalBytes: number;
}

export interface Progress extends Reached {
  bytesPerSecond: number;
}

export type JobFile = { index: number; name: string; size: number } & (
  | { state: "pending" | "clean" | "released" }
  | { state: "held"; reason: HeldReason; detail: string }
);

/** The gate's work on one file: `file` is its `index`. A step that failed stays in `running`. */
export interface Check {
  file: number;
  running: GateStep | null;
  passed: GateStep[];
}

export interface Job {
  id: string;
  /** From a stranger, or null while it is not known. */
  name: string | null;
  infoHash: string;
  state: JobState;
  paused: boolean;
  /** Why the job was rejected or failed, or what went wrong on the side. */
  detail: string | null;
  /** Why the job does not move, as a sentence and as a code. An older worker gives no code. */
  waiting: string | null;
  cause: Cause | null;
  peers: number | null;
  progress: Progress | null;
  /** How far an unfinished download got before it went back in line. */
  reached: Reached | null;
  files: JobFile[];
  check: Check | null;
  /** The name of the .torrent file the job was added from, while that file exists. */
  torrent: string | null;
}

export type Vpn = { adapter: string | null } & ({ state: "open" | "locked" } | { state: "held"; reason: string });

export interface Queue {
  jobs: Job[];
  /** Null from a worker that is too old to say. */
  vpn: Vpn | null;
}

/** Why there is no queue: `worker` when no background worker can be reached. The message is for the user. */
export interface ReadError {
  kind: "worker" | "other";
  message: string;
}

/** With `start`, starts the background worker if none runs. What it rejects with is read by `parseReadError`. */
export const readQueue = async (start: boolean): Promise<Queue> => parseQueue(await invoke("read_queue", { start }));

/** The Rust side rejects with a `ReadError`; anything else, such as an unreadable answer, is `other`. */
export function parseReadError(reason: unknown): ReadError {
  if (typeof reason === "object" && reason !== null && "kind" in reason && "message" in reason) {
    const { kind, message } = reason;
    if ((kind === "worker" || kind === "other") && typeof message === "string") return { kind, message };
  }
  return { kind: "other", message: problemText(reason) };
}

export interface Suggestion {
  name: string;
  /** Seconds since the file was written. */
  age: number;
}

export interface OfferedFile {
  index: number;
  /** From a stranger, with its folders inside the torrent. */
  name: string;
  size: number;
  /** A file that is not is held in quarantine until released. */
  allowlisted: boolean;
}

/** A torrent's files, to choose from. */
export interface Offer {
  name: string;
  files: OfferedFile[];
  /** Room where downloads go, if the disk says. */
  freeBytes: number | null;
}

/** The file list of a torrent that is about to be added; `token` stands for it. */
export interface Preview extends Offer {
  token: number;
}

export interface JobChoice extends Offer {
  /** The `index` of each picked file. */
  picked: number[];
}

/** What to open: typed text, a listed file, or one from the system's file dialog. The page never has a path of its own. */
export type Choice = { typed: string } | { suggestion: string } | { browse: null };

export const listSuggestions = async (): Promise<Suggestion[]> => parseSuggestions(await invoke("list_suggestions"));

/** Null if the file dialog was closed without a choice. */
export const openPreview = async (choice: Choice): Promise<Preview | null> =>
  parsePreview(await invoke("open_preview", { choice }));

/** Adds the torrent of a preview and gives the new job's id. */
export const addJob = async (token: number, files: number[]): Promise<string> =>
  text(await invoke("add_job", { token, files }), "id");

export const jobFiles = async (id: string): Promise<JobChoice> => parseJobChoice(await invoke("job_files", { id }));

export const selectFiles = async (id: string, files: number[]): Promise<void> => {
  await invoke("select_files", { id, files });
};

/** What a delete also moves to the Recycle Bin. */
export interface AlsoRemove {
  downloads: boolean;
  torrent: boolean;
}

/** Deletes a job; the answer has a sentence for each file that was left alone. */
export const deleteJob = async (id: string, also: AlsoRemove): Promise<string[]> =>
  list(await invoke("delete_job", { id, ...also }), "problems", (problem) => text(problem, "problem"));

/** Moves the held file with this `index` out of quarantine. */
export const releaseFile = async (id: string, file: number): Promise<void> => {
  await invoke("release_file", { id, file });
};

/** The sentence in what a command rejected with. */
export const problemText = (reason: unknown): string => (reason instanceof Error ? reason.message : String(reason));

export function parseSuggestions(answer: unknown): Suggestion[] {
  return list(answer, "suggestions", (value) => {
    const suggestion = record(value, "suggestion");
    return { name: text(suggestion.name, "name"), age: number(suggestion.age, "age") };
  });
}

export function parsePreview(answer: unknown): Preview | null {
  if (answer === null) return null;
  return { ...parseOffer(answer), token: number(record(answer, "preview").token, "token") };
}

export function parseJobChoice(answer: unknown): JobChoice {
  const { picked } = record(answer, "choice");
  return { ...parseOffer(answer), picked: list(picked, "picked", (index) => number(index, "picked")) };
}

function parseOffer(answer: unknown): Offer {
  const offer = record(answer, "offer");
  return {
    name: text(offer.name, "name"),
    files: list(offer.files, "files", (value) => {
      const file = record(value, "file");
      return {
        index: number(file.index, "index"),
        name: text(file.name, "file name"),
        size: number(file.size, "size"),
        allowlisted: flag(file.allowlisted, "allowlisted"),
      };
    }),
    freeBytes: optional(offer.freeBytes, "freeBytes", number),
  };
}

/** Acts on one job, named by its id. Rejects with a sentence for the user. */
export const runJobCommand = async (command: "pause_job" | "resume_job" | "open_folder", id: string): Promise<void> => {
  await invoke(command, { id });
};

/** Throws if the answer does not have the shape of a queue. */
export function parseQueue(answer: unknown): Queue {
  const queue = record(answer, "queue");
  return { jobs: list(queue.jobs, "jobs", parseJob), vpn: optional(queue.vpn, "vpn", parseVpn) };
}

function parseJob(value: unknown): Job {
  const job = record(value, "job");
  return {
    id: text(job.id, "id"),
    name: optional(job.name, "name", text),
    infoHash: text(job.infoHash, "infoHash"),
    state: oneOf(JOB_STATES)(job.state, "job state"),
    paused: flag(job.paused, "paused"),
    detail: optional(job.detail, "detail", text),
    waiting: optional(job.waiting, "waiting", text),
    cause: optional(job.cause, "cause", oneOf(CAUSES)),
    peers: optional(job.peers, "peers", number),
    progress: optional(job.progress, "progress", (value, field) => ({
      ...parseReached(value, field),
      bytesPerSecond: number(record(value, field).bytesPerSecond, "bytesPerSecond"),
    })),
    reached: optional(job.reached, "reached", parseReached),
    files: list(job.files, "files", parseFile),
    check: optional(job.check, "check", parseCheck),
    torrent: optional(job.torrent, "torrent", text),
  };
}

function parseReached(value: unknown, field: string): Reached {
  const reached = record(value, field);
  return { doneBytes: number(reached.doneBytes, "doneBytes"), totalBytes: number(reached.totalBytes, "totalBytes") };
}

function parseFile(value: unknown): JobFile {
  const file = record(value, "file");
  const known = {
    index: number(file.index, "index"),
    name: text(file.name, "file name"),
    size: number(file.size, "size"),
  };
  const state = oneOf(["pending", "clean", "released", "held"])(file.state, "file state");
  if (state !== "held") return { ...known, state };
  return { ...known, state, reason: oneOf(HELD_REASONS)(file.reason, "reason"), detail: text(file.detail, "detail") };
}

function parseCheck(value: unknown): Check {
  const check = record(value, "check");
  return {
    file: number(check.file, "file"),
    running: optional(check.running, "running", oneOf(GATE_STEPS)),
    passed: list(check.passed, "passed", (step) => oneOf(GATE_STEPS)(step, "step")),
  };
}

function parseVpn(value: unknown): Vpn {
  const vpn = record(value, "vpn");
  const adapter = optional(vpn.adapter, "adapter", text);
  const state = oneOf(["open", "locked", "held"])(vpn.state, "VPN state");
  return state === "held" ? { adapter, state, reason: text(vpn.reason, "reason") } : { adapter, state };
}

function unreadable(field: string): Error {
  return new Error(`The answer of the app cannot be read: "${field}" is wrong.`);
}

function record(value: unknown, field: string): Partial<Record<string, unknown>> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) throw unreadable(field);
  return value;
}

function list<T>(value: unknown, field: string, parse: (item: unknown) => T): T[] {
  if (!Array.isArray(value)) throw unreadable(field);
  return value.map((item: unknown) => parse(item));
}

function optional<T>(value: unknown, field: string, parse: (value: unknown, field: string) => T): T | null {
  return value === null ? null : parse(value, field);
}

function text(value: unknown, field: string): string {
  if (typeof value !== "string") throw unreadable(field);
  return value;
}

function number(value: unknown, field: string): number {
  if (typeof value !== "number") throw unreadable(field);
  return value;
}

function flag(value: unknown, field: string): boolean {
  if (typeof value !== "boolean") throw unreadable(field);
  return value;
}

function oneOf<const T extends string>(allowed: readonly T[]) {
  return (value: unknown, field: string): T => {
    const found = allowed.find((item) => item === value);
    if (found === undefined) throw unreadable(field);
    return found;
  };
}
