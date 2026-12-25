// What the mocked backend holds for each board: the jobs and values on the design pictures.

import type { Job, JobFile, Queue } from "../api.ts";

export interface Board {
  queue: Queue;
  dark?: boolean;
  /** After the queue, the next read finds no worker. */
  stopped?: boolean;
  /** The label of the filter card to press. */
  filter?: string;
  /** The name of the job whose row to press; else the first row is chosen. */
  job?: string;
  /** The bytes per second that the first job had before the window opened. */
  speeds?: number[];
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
  }),
  job(9, "librivox-moby-dick-64kb", { state: "done" }),
];

const LOCKED: Queue["vpn"] = { adapter: "WireGuard", state: "locked" };
const QUEUE: Queue = { jobs: JOBS, vpn: LOCKED };

/** The curve on the pictures, without its last point: that is the speed of the first answer. */
const SPEEDS = [0, 2.4, 5.76, 7.44, 8.04, 7.2, 9.12, 9.72, 8.76, 10.56, 10.2, 11.16, 10.44].map((mb) => mb * 1e6);

/** Many jobs with names of 150 characters: nothing may overflow. */
const CROWD: Job[] = Array.from({ length: 200 }, (_, at) => {
  const from = JOBS[at % JOBS.length];
  return { ...from, id: String(at), name: `${at} ${"Unbroken_name_from_a_stranger.".repeat(5)}`.slice(0, 150) };
});

export const BOARDS: Record<string, Board> = {
  Main: { queue: QUEUE, speeds: SPEEDS },
  MainDark: { queue: QUEUE, dark: true, speeds: SPEEDS },
  Checking: { queue: QUEUE, job: "debian-13.2.0-amd64-DVD-1.iso" },
  Held: { queue: QUEUE, filter: "Held" },
  HeldDark: { queue: QUEUE, filter: "Held", dark: true },
  Done: { queue: QUEUE, filter: "In Downloads" },
  Paused: { queue: QUEUE, job: "fedora-workstation-43.iso" },
  Stalled: { queue: QUEUE, job: "Night of the Living Dead (1968)" },
  Empty: { queue: { jobs: [], vpn: LOCKED } },
  Worker: { queue: QUEUE, speeds: SPEEDS, stopped: true },
  Crowded: { queue: { jobs: CROWD, vpn: LOCKED } },
};
