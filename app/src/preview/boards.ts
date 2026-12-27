// What the mocked backend holds for each board: the jobs and values on the design pictures.

import type {
  EntryOffer,
  Job,
  JobFile,
  Preview,
  Queue,
  RepeatPreview,
  Settings,
  SeveralPreview,
  Suggestion,
  VpnChoices,
  WebPreview,
} from "../api.ts";

export interface Board {
  queue: Queue;
  dark?: boolean;
  /** After the queue, the next read finds no worker. */
  stopped?: boolean;
  /** The label of the filter card to press. */
  filter?: string;
  /** The name of the job whose row to press; else the first row is chosen. */
  job?: string;
  /** The names of the jobs to select: a click on the first, Ctrl+click on the others. */
  several?: string[];
  /** The button of the chosen job, or of the selected jobs, to press: it opens its question. */
  ask?: "Delete" | "Release anyway";
  /** The bytes per second that the first job had before the window opened. */
  speeds?: number[];
  /**
   * Which state of the Add dialog to open: itself, the wait for a magnet link's files, the choice of files, the question
   * about a repeat, or a web download.
   */
  add?: "start" | "loading" | "files" | "repeat" | "web" | "several" | "review";
  /** What the review is about; else `REVIEW`. */
  review?: Review;
  /** The header's dialog to open. */
  dialog?: "VPN lock" | "Settings";
  /** What the VPN lock dialog is told; else `VPN_CHOICES`. */
  vpn?: VpnChoices;
  /** The adapter to choose behind "My VPN is not listed". */
  pick?: string;
  /** The name of a file that is dragged over the window, or how many .torrent files. */
  drag?: string | number;
  /** The tray's panel instead of the window. */
  panel?: boolean;
}

function job(id: number, name: string, changes: Partial<Job>): Job {
  return {
    id: String(id),
    name,
    infoHash: id.toString(16).padStart(40, "0"),
    state: "downloading",
    paused: false,
    detail: null,
    waiting: null,
    cause: null,
    peers: null,
    progress: null,
    reached: null,
    files: [],
    check: null,
    torrent: null,
    web: false,
    ...changes,
  };
}

const file = (index: number, name: string, size: number, state: "pending" | "clean"): JobFile => ({
  index,
  name,
  size,
  state,
});

const progress = (totalBytes: number, done: number, bytesPerSecond: number) => ({
  doneBytes: Math.round(totalBytes * done),
  totalBytes,
  bytesPerSecond,
});

const JOBS: Job[] = [
  job(1, "ubuntu-26.10-desktop-amd64.iso", { peers: 48, progress: progress(6.1e9, 0.62, 11.4e6) }),
  job(2, "Sintel (2010) 4K", { peers: 21, progress: progress(6.3e9, 0.18, 2.1e6) }),
  job(3, "debian-13.2.0-amd64-DVD-1.iso", {
    state: "checking",
    files: [file(0, "debian-13.2.0-amd64-DVD-1.iso", 3.9e9, "pending")],
    check: { file: 0, running: "scan", passed: ["allowed-type", "content"] },
  }),
  job(4, "Big Buck Bunny 1080p", {
    state: "held",
    files: [
      file(0, "Big Buck Bunny 1080p.mp4", 691e6, "clean"),
      file(1, "Big Buck Bunny.srt", 42e3, "clean"),
      { index: 2, name: "bbb-codec-setup.exe", size: 2e6, state: "held", reason: "not-allowlisted", detail: "exe" },
    ],
  }),
  job(5, "Night of the Living Dead (1968)", {
    cause: "no-complete-copy",
    waiting: "connected to 3 peers, but none has a complete copy",
    peers: 3,
    progress: progress(2.1e9, 0.34, 0),
  }),
  job(6, "fedora-workstation-43.iso", {
    state: "queued",
    paused: true,
    cause: "paused",
    waiting: "paused until you resume it",
    reached: { doneBytes: 1.775e9, totalBytes: 2.5e9 },
  }),
  job(7, "archlinux-2026.12.01-x86_64.iso", {
    state: "queued",
    cause: "no-slot",
    waiting: "waits until another download ends (max_active is 2)",
  }),
  job(8, "Tears of Steel", {
    state: "done",
    files: [file(0, "Tears of Steel.mkv", 738e6, "clean"), file(1, "Tears of Steel.srt", 38e3, "clean")],
    torrent: "tears-of-steel.torrent",
  }),
  job(9, "librivox-moby-dick-64kb", { state: "done" }),
];

const LOCKED: Queue["vpn"] = { adapter: "WireGuard", state: "locked" };
const QUEUE: Queue = { jobs: JOBS, vpn: LOCKED };

/** The curve on the pictures, one speed a second, without its last point: that is the speed of the first answer. */
const SPEEDS = Array.from({ length: 65 }, (_, at) => (9 + 2.5 * Math.sin(at / 9) + 1.5 * Math.sin(at / 3.5)) * 1e6);

/** Many jobs with names of 150 characters: nothing may overflow. */
const CROWD: Job[] = Array.from({ length: 200 }, (_, at) => {
  const from = JOBS[at % JOBS.length];
  return { ...from, id: String(at), name: `${at} ${"Unbroken_name_from_a_stranger.".repeat(5)}`.slice(0, 150) };
});

/** Seconds from a day of December 2026 until now, so that its date reads the same on any day. */
const sinceDecember = (day: number) => Math.round((Date.now() - new Date(2026, 11, day, 12).getTime()) / 1000);

export const SUGGESTIONS: Suggestion[] = [
  { name: "cosmos-laundromat.torrent", age: 2 * 60 },
  { name: "opensuse-leap-16.torrent", age: 24 * 3600 },
  { name: "spring-open-movie.torrent", age: sinceDecember(12) },
  { name: "fedora-43.torrent", age: sinceDecember(10) },
];

export const PREVIEW: Preview = {
  token: 1,
  name: "Big Buck Bunny 1080p",
  files: [
    { index: 0, name: "Big Buck Bunny 1080p.mp4", size: 691.4e6, allowlisted: true },
    { index: 1, name: "Big Buck Bunny.srt", size: 42e3, allowlisted: true },
    { index: 2, name: "poster.jpg", size: 310e3, allowlisted: false },
    { index: 3, name: "bbb-codec-setup.exe", size: 4.1e6, allowlisted: false },
  ],
  freeBytes: 412e9,
};

export const REPEAT_PREVIEW: RepeatPreview = {
  kind: "repeat",
  token: 3,
  id: "8",
  name: "Tears of Steel",
  unfinished: false,
  held: false,
};

export const WEB_PREVIEW: WebPreview = {
  kind: "web",
  token: 2,
  name: "spring-open-movie.mp4",
  size: 182e6,
  allowlisted: true,
};

/** What the review is told: its entries, and each file list, a reason or nothing yet. */
export interface Review {
  preview: SeveralPreview;
  lists: (EntryOffer | string | undefined)[];
}

const offered = (name: string, sizes: number[], changes: Partial<EntryOffer> = {}): EntryOffer => ({
  name,
  files: sizes.map((size, index) => ({ index, name: `${name} ${index + 1}.mkv`, size, allowlisted: true })),
  freeBytes: 412e9,
  ...changes,
});

const several = (lists: Review["lists"], leftOut = 0): Review => ({
  preview: {
    kind: "several",
    token: 4,
    entries: lists.map((_, entry) => ({ entry, name: `Magnet link ${(entry + 1).toString(16).padStart(8, "0")}` })),
    leftOut,
  },
  lists,
});

const SINTEL = offered("Sintel (2010) 4K", [8e9, 0.2e9]);

export const REVIEW = several([
  {
    ...SINTEL,
    files: [
      ...SINTEL.files,
      { index: 2, name: "poster.jpg", size: 310e3, allowlisted: false },
      { index: 3, name: "setup.exe", size: 4.1e6, allowlisted: false },
    ],
  },
  offered("Cosmos Laundromat", [5.9e9]),
  offered("Tears of Steel", [6.3e9], { repeat: { id: "8", name: "Tears of Steel", unfinished: false, held: false } }),
]);

/** Fifty rows in every state. */
const MANY = several(
  Array.from({ length: 50 }, (_, at) => {
    const name = at % 7 === 3 ? "Unbroken_name_from_a_stranger.".repeat(5) : `Open movie ${at + 1}`;
    if (at === 1) return undefined;
    if (at === 2) return "No peer sent the file list within 60 seconds.";
    if (at === 4) return offered(name, [1e9], { repeat: { id: "1", name, unfinished: true, held: false } });
    return offered(name, [1e9]);
  }),
  2,
);

export const VPN_CHOICES: VpnChoices = {
  adapters: [
    { name: "WireGuard", kind: "vpn", connected: true, problem: null },
    { name: "Ethernet", kind: "other", connected: true, problem: null },
  ],
  current: "WireGuard",
  held: false,
  problem: null,
};

const NO_VPN: VpnChoices = {
  adapters: [
    { name: "Wi-Fi", kind: "wifi", connected: true, problem: null },
    { name: "Tailscale", kind: "tailscale", connected: true, problem: null },
  ],
  current: null,
  held: false,
  problem: null,
};

/** The queue on a PC without a lock. */
const UNLOCKED: Queue = { jobs: JOBS, vpn: { adapter: null, state: "open" } };

export const SETTINGS: Settings = {
  uploadLimitKbps: 100,
  minUploadLimitKbps: 16,
  maxActive: 3,
  downloadLimitKbps: null,
  minDownloadLimitKbps: 16,
  keepAwake: true,
  links: true,
  notes: [],
};

/** The downloads wait for an adapter that is gone. */
const HELD_JOBS: Job[] = JOBS.map((job) => {
  const waiting = "Waiting for WireGuard. Nothing is sent over the normal connection.";
  const held: Partial<Job> = { state: "queued", cause: "network-held", waiting, peers: null, progress: null };
  if (job.progress) return { ...job, ...held, reached: job.progress };
  return job.cause === "no-slot" ? { ...job, ...held } : job;
});

/** The jobs of the Several boards. */
const SEVERAL = ["Sintel (2010) 4K", "Tears of Steel", "librivox-moby-dick-64kb"];

/** The selected jobs as the delete picture has them: two are finished, each has its .torrent file. */
const SEVERAL_JOBS: Job[] = JOBS.map((job) => {
  if (!SEVERAL.includes(job.name ?? "")) return job;
  const files = job.state === "done" && job.files.length === 0 ? [file(0, "moby-dick.mp3", 230e6, "clean")] : job.files;
  return { ...job, files, torrent: job.torrent ?? `${job.name}.torrent` };
});

export const BOARDS: Record<string, Board> = {
  Vpn: { queue: QUEUE, speeds: SPEEDS, dialog: "VPN lock" },
  VpnDark: { queue: QUEUE, dark: true, speeds: SPEEDS, dialog: "VPN lock" },
  VpnNone: { queue: UNLOCKED, speeds: SPEEDS, dialog: "VPN lock", vpn: NO_VPN },
  VpnOther: { queue: UNLOCKED, speeds: SPEEDS, dialog: "VPN lock", vpn: NO_VPN, pick: "Wi-Fi" },
  VpnOtherDark: { queue: UNLOCKED, dark: true, speeds: SPEEDS, dialog: "VPN lock", vpn: NO_VPN, pick: "Wi-Fi" },
  VpnDown: {
    queue: { jobs: HELD_JOBS, vpn: { adapter: "WireGuard", state: "held", reason: "not connected" } },
  },
  Settings: { queue: QUEUE, speeds: SPEEDS, dialog: "Settings" },
  SettingsDark: { queue: QUEUE, dark: true, speeds: SPEEDS, dialog: "Settings" },
  Main: { queue: QUEUE, speeds: SPEEDS },
  MainDark: { queue: QUEUE, dark: true, speeds: SPEEDS },
  Several: { queue: QUEUE, speeds: SPEEDS, several: SEVERAL },
  SeveralDark: { queue: QUEUE, dark: true, speeds: SPEEDS, several: SEVERAL },
  DeleteSeveral: { queue: { jobs: SEVERAL_JOBS, vpn: LOCKED }, speeds: SPEEDS, several: SEVERAL, ask: "Delete" },
  Checking: { queue: QUEUE, job: "debian-13.2.0-amd64-DVD-1.iso" },
  Held: { queue: QUEUE, filter: "Held" },
  HeldDark: { queue: QUEUE, filter: "Held", dark: true },
  Done: { queue: QUEUE, filter: "In Downloads" },
  Paused: { queue: QUEUE, job: "fedora-workstation-43.iso" },
  Stalled: { queue: QUEUE, job: "Night of the Living Dead (1968)" },
  Empty: { queue: { jobs: [], vpn: LOCKED } },
  Drop: { queue: QUEUE, speeds: SPEEDS, drag: "cosmos-laundromat.torrent" },
  Delete: { queue: QUEUE, speeds: SPEEDS, job: "Tears of Steel", ask: "Delete" },
  Release: { queue: QUEUE, speeds: SPEEDS, job: "Big Buck Bunny 1080p", ask: "Release anyway" },
  Add: { queue: QUEUE, speeds: SPEEDS, add: "start" },
  AddSeveral: { queue: QUEUE, speeds: SPEEDS, add: "several" },
  AddSeveralDark: { queue: QUEUE, dark: true, speeds: SPEEDS, add: "several" },
  Review: { queue: QUEUE, speeds: SPEEDS, add: "review" },
  ReviewDark: { queue: QUEUE, dark: true, speeds: SPEEDS, add: "review" },
  ReviewMany: { queue: QUEUE, speeds: SPEEDS, add: "review", review: MANY },
  DropSeveral: { queue: QUEUE, speeds: SPEEDS, drag: 3 },
  Loading: { queue: QUEUE, speeds: SPEEDS, add: "loading" },
  Files: { queue: QUEUE, speeds: SPEEDS, add: "files" },
  Repeat: { queue: QUEUE, speeds: SPEEDS, add: "repeat" },
  RepeatDark: { queue: QUEUE, dark: true, speeds: SPEEDS, add: "repeat" },
  Web: { queue: QUEUE, speeds: SPEEDS, add: "web" },
  WebDark: { queue: QUEUE, dark: true, speeds: SPEEDS, add: "web" },
  Worker: { queue: QUEUE, speeds: SPEEDS, stopped: true },
  // The panel where the picture has it; the taskbar and the notification around it are Windows' own.
  Tray: { queue: { jobs: JOBS.slice(0, 4), vpn: LOCKED }, panel: true },
  Crowded: { queue: { jobs: CROWD, vpn: LOCKED } },
};
