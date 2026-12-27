// The Rust side of the window. The types mirror `src-tauri/src/queue_snapshot.rs`; `queue-sample.json` is a real answer.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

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
  /** A web download. Its link stays on the Rust side. */
  web: boolean;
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

const JUNK_REASONS = ["sample", "promo", "link", "info", "read-me", "tiny-video"] as const;
export type JunkReason = (typeof JUNK_REASONS)[number];

export interface OfferedFile {
  index: number;
  /** From a stranger, with its folders inside the torrent. */
  name: string;
  size: number;
  /** A file that is not is held in quarantine until released. */
  allowlisted: boolean;
  /** Why it is likely junk, if it is. */
  junk?: JunkReason;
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

/** The file behind a web link that is about to be added; `token` stands for it. */
export interface WebPreview {
  kind: "web";
  token: number;
  /** From a stranger. */
  name: string;
  size: number;
  allowlisted: boolean;
}

/** The job that has a torrent already. */
export interface Repeat {
  /** The job that is in the list. */
  id: string;
  /** From a stranger. */
  name: string;
  /** No second job can be added while it is not over. */
  unfinished: boolean;
  held: boolean;
}

/** A torrent whose job is in the list already; `token` stands for it. */
export interface RepeatPreview extends Repeat {
  kind: "repeat";
  token: number;
}

/** Several torrents that are about to be added; `token` stands for all of them. Each file list is asked for on its own. */
export interface SeveralPreview {
  kind: "several";
  token: number;
  /** `entry` is the number to ask with. The name is from a stranger. */
  entries: { entry: number; name: string }[];
  /** How much of what was handed over is no torrent. */
  leftOut: number;
}

export type AnyPreview = Preview | WebPreview | RepeatPreview | SeveralPreview;

/** The files of one of several torrents. */
export interface EntryOffer extends Offer {
  repeat?: Repeat;
  /** The other entry that is the same torrent. */
  twin?: number;
}

/** The files to add of one of several torrents, each by its `index`. */
export interface Pick {
  entry: number;
  files: number[];
}

/** What became of one of several torrents: its new job, or why there is none. */
export type Added = { entry: number } & ({ id: string } | { problem: string });

export interface JobChoice extends Offer {
  /** The `index` of each picked file. */
  picked: number[];
}

/**
 * What to open: typed text, one or more listed files, a click by its number, files from the system's file dialog, or the
 * torrent of a repeat once more, by its token. The page never has a path of its own.
 */
export type Choice =
  | { typed: string }
  | { suggestion: string }
  | { suggestions: string[] }
  | { clicked: number }
  | { browse: null }
  | { again: number };

/**
 * A click on a magnet link or .torrent file outside the app, or a paste or drop on the window. What was handed over
 * stays on the Rust side.
 */
export interface Click {
  number: number;
  magnet: boolean;
  /** Why it is not opened. */
  refused: string | null;
  /** Pasted or dropped on the window, so no stray key or click can be meant for another one. */
  deliberate: boolean;
}

/** What is dragged over the window. */
export interface Drag {
  /** The name of the only .torrent file. Null if there are several, or if a drop will not be taken. */
  file: string | null;
  /** How many .torrent files there are, if more than one. */
  several?: number;
}

/** Hands over what is dragged over the window, or null once nothing is. The answer ends it. */
export function followDrag(onDrag: (drag: Drag | null) => void): () => void {
  const listening = listen("dragged", ({ payload }) => onDrag(parseDrag(payload)));
  return () => {
    listening.then((stop) => stop());
  };
}

/** Text from the clipboard; the answer is what became of it. */
export const pasteText = async (text: string): Promise<Click | null> =>
  parseClick(await invoke("paste_text", { text }));

/** A copied file goes as its bytes. */
export async function pasteFile(file: Blob): Promise<Click | null> {
  // One byte over what a .torrent file may have, so that Rust refuses a larger one without getting all of it.
  const bytes = await file.slice(0, 16 * 1024 * 1024 + 1).arrayBuffer();
  return parseClick(await invoke("paste_file", new Uint8Array(bytes)));
}

/** Several copied files go in one body, made by `copiedFiles`. */
export const pasteFiles = async (body: Uint8Array<ArrayBuffer>): Promise<Click | null> =>
  parseClick(await invoke("paste_files", body));

/**
 * Hands over each new click on a link, file or notification, and the one that started the app. A notification gives the
 * id of its job. The answer ends it.
 */
export function followClicks(onClick: (click: Click) => void, onShow: (id: string) => void): () => void {
  const ask = async () => {
    const click = parseClick(await invoke("newest_click"));
    if (click) onClick(click);
    const job = await invoke("job_to_show");
    if (typeof job === "string") onShow(job);
  };
  const listening = listen("clicked", ask);
  // Asked only once clicks are heard, so none falls between the two.
  listening.then(ask);
  return () => {
    listening.then((stop) => stop());
  };
}

/** Whether the tray's panel is on screen, now and at each change. The answer ends it. */
export function followPanel(onShown: (shown: boolean) => void): () => void {
  const listening = listen("panel", ({ payload }) => onShown(payload === true));
  listening.then(async () => onShown(await getCurrentWindow().isVisible()));
  return () => {
    listening.then((stop) => stop());
  };
}

export const openMain = async (): Promise<void> => {
  await invoke("open_main");
};

export const quitApp = async (): Promise<void> => {
  await invoke("quit_app");
};

/** Makes the panel's window as tall as what is in it. */
export const fitPanel = async (height: number): Promise<void> => {
  await invoke("fit_panel", { height });
};

export const listSuggestions = async (): Promise<Suggestion[]> => parseSuggestions(await invoke("list_suggestions"));

/** Null if the file dialog was closed without a choice. */
export const openPreview = async (choice: Choice): Promise<AnyPreview | null> =>
  parsePreview(await invoke("open_preview", { choice }));

/** Adds the torrent of a preview and gives the new job's id. */
export const addJob = async (token: number, files: number[]): Promise<string> =>
  text(await invoke("add_job", { token, files }), "id");

/** The files of one of several torrents. A magnet link can take up to a minute. */
export const listEntry = async (token: number, entry: number): Promise<EntryOffer> =>
  parseEntryOffer(await invoke("list_entry", { token, entry }));

/** Adds one torrent after another. One that fails can be sent again with the same token. */
export const addSeveral = async (token: number, picks: Pick[]): Promise<Added[]> =>
  parseAdded(await invoke("add_several", { token, picks }));

/** Adds the web download of a preview and gives the new job's id. An empty `sha256` compares nothing. */
export const addWeb = async (token: number, sha256: string): Promise<string> =>
  text(await invoke("add_web", { token, sha256 }), "id");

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

/** The SHA-256 of the held file with this `index`. */
export const hashHeldFile = async (id: string, file: number): Promise<string> => {
  const hash: unknown = await invoke("hash_held_file", { id, file });
  if (typeof hash !== "string" || !/^[0-9a-f]{64}$/.test(hash)) throw new Error("The answer is not a SHA-256.");
  return hash;
};

/** Deletes the held file with this `index` for good. */
export const deleteHeldFile = async (id: string, file: number): Promise<void> => {
  await invoke("delete_held_file", { id, file });
};

export type AdapterKind = "vpn" | "tailscale" | "wifi" | "other";

export interface Adapter {
  name: string;
  /** Null for a locked adapter that Windows does not list: it cannot be told. */
  kind: AdapterKind | null;
  connected: boolean;
  /** Why a lock to a connected adapter would hold all downloads. */
  problem: string | null;
}

export interface VpnChoices {
  adapters: Adapter[];
  /** The adapter of the lock. */
  current: string | null;
  /** All traffic is held, so there may be a lock even without a name. */
  held: boolean;
  /** Why the adapters could not be listed. */
  problem: string | null;
}

/** What became of a change of the lock. `stays`: the dialog keeps the sentence on screen. */
export interface Outcome {
  stays: boolean;
  sentence: string;
}

/** What a leak check found; only `done`, a hidden address, is green. */
export interface LeakAnswer {
  tone: "done" | "held" | "plain";
  title: string;
  text: string;
}

export interface Settings {
  uploadLimitKbps: number;
  minUploadLimitKbps: number;
  maxActive: number;
  /** Null is no limit. */
  downloadLimitKbps: number | null;
  minDownloadLimitKbps: number;
  keepAwake: boolean;
  /** Whether magnet links and .torrent files are registered; null if that cannot be read. */
  links: boolean | null;
  /** What the user may have to do about the links. */
  notes: string[];
}

/** Null leaves a setting as it is. */
export interface SettingsChange {
  uploadLimitKbps: number | null;
  maxActive: number | null;
  /** `kbps: null` ends the limit. */
  downloadLimit: { kbps: number | null } | null;
  keepAwake: boolean | null;
  links: boolean | null;
}

export const vpnChoices = async (): Promise<VpnChoices> => parseVpnChoices(await invoke("vpn_choices"));

/** Locks to the adapter of this name, or turns the lock off with null. */
export const saveVpnLock = async (adapter: string | null): Promise<Outcome> => {
  const outcome = record(await invoke("save_vpn_lock", { adapter }), "outcome");
  return { stays: flag(outcome.stays, "stays"), sentence: text(outcome.sentence, "sentence") };
};

export const checkLeak = async (): Promise<LeakAnswer> => {
  const answer = record(await invoke("check_leak"), "check");
  return {
    tone: oneOf(["done", "held", "plain"])(answer.tone, "tone"),
    title: text(answer.title, "title"),
    text: text(answer.text, "text"),
  };
};

export const readSettings = async (): Promise<Settings> => parseSettings(await invoke("read_settings"));

/** The answer has a sentence for each thing that did not go as asked or that the user may have to do. */
export const saveSettings = async (change: SettingsChange): Promise<string[]> =>
  list(await invoke("save_settings", { ...change }), "sentences", (sentence) => text(sentence, "sentence"));

/** The sentence in what a command rejected with. */
export const problemText = (reason: unknown): string => (reason instanceof Error ? reason.message : String(reason));

export function parseSuggestions(answer: unknown): Suggestion[] {
  return list(answer, "suggestions", (value) => {
    const suggestion = record(value, "suggestion");
    return { name: text(suggestion.name, "name"), age: number(suggestion.age, "age") };
  });
}

export function parseClick(answer: unknown): Click | null {
  if (answer === null) return null;
  const click = record(answer, "click");
  return {
    number: number(click.number, "number"),
    magnet: flag(click.magnet, "magnet"),
    refused: optional(click.refused, "refused", text),
    deliberate: flag(click.deliberate, "deliberate"),
  };
}

export function parseDrag(answer: unknown): Drag | null {
  if (answer === null) return null;
  const { file, several } = record(answer, "drag");
  return {
    file: optional(file, "file", text),
    ...(several === undefined ? {} : { several: number(several, "several") }),
  };
}

function parseRepeat(value: unknown): Repeat {
  const repeat = record(value, "repeat");
  return {
    id: text(repeat.id, "id"),
    name: text(repeat.name, "name"),
    unfinished: flag(repeat.unfinished, "unfinished"),
    held: flag(repeat.held, "held"),
  };
}

export function parseEntryOffer(answer: unknown): EntryOffer {
  const { repeat, twin } = record(answer, "offer");
  return {
    ...parseOffer(answer),
    ...(repeat === undefined ? {} : { repeat: parseRepeat(repeat) }),
    ...(twin === undefined ? {} : { twin: number(twin, "twin") }),
  };
}

export function parseAdded(answer: unknown): Added[] {
  return list(answer, "added", (value) => {
    const added = record(value, "added");
    const entry = number(added.entry, "entry");
    return added.problem === undefined
      ? { entry, id: text(added.id, "id") }
      : { entry, problem: text(added.problem, "problem") };
  });
}

export function parsePreview(answer: unknown): AnyPreview | null {
  if (answer === null) return null;
  const preview = record(answer, "preview");
  const token = number(preview.token, "token");
  if (preview.kind === "repeat") return { kind: "repeat", token, ...parseRepeat(answer) };
  if (preview.kind === "several") {
    return {
      kind: "several",
      token,
      entries: list(preview.entries, "entries", (value) => {
        const named = record(value, "entry");
        return { entry: number(named.entry, "entry"), name: text(named.name, "name") };
      }),
      leftOut: number(preview.leftOut, "leftOut"),
    };
  }
  if (preview.kind !== "web") return { ...parseOffer(answer), token };
  return {
    kind: "web",
    token,
    name: text(preview.name, "name"),
    size: number(preview.size, "size"),
    allowlisted: flag(preview.allowlisted, "allowlisted"),
  };
}

export function parseJobChoice(answer: unknown): JobChoice {
  const { picked } = record(answer, "choice");
  return { ...parseOffer(answer), picked: list(picked, "picked", (index) => number(index, "picked")) };
}

export function parseVpnChoices(answer: unknown): VpnChoices {
  const choices = record(answer, "choices");
  return {
    adapters: list(choices.adapters, "adapters", (value) => {
      const adapter = record(value, "adapter");
      return {
        name: text(adapter.name, "name"),
        kind: optional(adapter.kind, "kind", oneOf(["vpn", "tailscale", "wifi", "other"])),
        connected: flag(adapter.connected, "connected"),
        problem: optional(adapter.problem, "problem", text),
      };
    }),
    current: optional(choices.current, "current", text),
    held: flag(choices.held, "held"),
    problem: optional(choices.problem, "problem", text),
  };
}

export function parseSettings(answer: unknown): Settings {
  const settings = record(answer, "settings");
  return {
    uploadLimitKbps: number(settings.uploadLimitKbps, "uploadLimitKbps"),
    minUploadLimitKbps: number(settings.minUploadLimitKbps, "minUploadLimitKbps"),
    maxActive: number(settings.maxActive, "maxActive"),
    downloadLimitKbps: optional(settings.downloadLimitKbps, "downloadLimitKbps", number),
    minDownloadLimitKbps: number(settings.minDownloadLimitKbps, "minDownloadLimitKbps"),
    keepAwake: flag(settings.keepAwake, "keepAwake"),
    links: optional(settings.links, "links", flag),
    notes: list(settings.notes, "notes", (note) => text(note, "note")),
  };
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
        ...(file.junk === undefined ? {} : { junk: oneOf(JUNK_REASONS)(file.junk, "junk") }),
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
    web: flag(job.web, "web"),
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
