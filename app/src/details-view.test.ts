import { describe, expect, it } from "vitest";
import type { Job, JobFile } from "./api.ts";
import { jobDetails } from "./details-view.ts";

function job(changes: Partial<Job>): Job {
  return {
    id: "1",
    name: "job",
    infoHash: "ab".repeat(20),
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

const file = (size: number, state: "pending" | "clean" | "released"): JobFile => ({
  index: 0,
  name: "file",
  size,
  state,
});
const HELD: JobFile = { index: 1, name: "setup.exe", size: 2e6, state: "held", reason: "threat", detail: "Test" };

const progress = (doneBytes: number, totalBytes: number, bytesPerSecond = 0) => ({
  doneBytes,
  totalBytes,
  bytesPerSecond,
});

describe("jobDetails", () => {
  it.each([
    ["3.8 of 6.1 GB, 48 peers", { progress: progress(3.782e9, 6.1e9), peers: 48 }],
    ["0.7 of 2.1 GB, 1 peer", { progress: progress(714e6, 2.1e9), peers: 1 }],
    ["120 of 738 MB", { progress: progress(120e6, 738e6) }],
    ["", {}],
    ["3.9 GB, complete", { state: "checking", files: [file(3.9e9, "pending")] }],
    ["738 MB, 2 files in Downloads", { state: "done", files: [file(738e6, "clean"), file(38e3, "clean")] }],
    ["2 files in Downloads, 1 held", { state: "held", files: [file(1, "clean"), file(1, "released"), HELD] }],
    ["1 file held", { state: "held", files: [HELD] }],
    ["Failed", { state: "failed" }],
  ] as const)("sums a job up as %j", (summary, changes) => {
    expect(jobDetails(job(changes as Partial<Job>)).summary).toBe(summary);
  });

  it("shows the speed and the curve of a download that moves", () => {
    const view = jobDetails(job({ progress: progress(1, 2, 11.4e6) }));

    expect(view.figure).toEqual({ value: "11.4", unit: "MB/s" });
    expect(view.curve).toBe(true);
    expect(view.status).toBeUndefined();
  });

  it("names why a download does not move, with the worker's sentence", () => {
    const view = jobDetails(
      job({
        progress: progress(1, 2),
        cause: "no-complete-copy",
        waiting: "connected to 3 peers, but none has a complete copy",
      }),
    );

    expect(view.figure).toEqual({ value: "0", unit: "MB/s" });
    expect(view.curve).toBe(false);
    expect(view.status).toEqual({
      title: "No peer has the rest",
      sentence: "Connected to 3 peers, but none has a complete copy.",
    });
  });

  it("shows how far a paused job got", () => {
    const view = jobDetails(
      job({
        state: "queued",
        paused: true,
        cause: "paused",
        waiting: "paused until you resume it",
        reached: { doneBytes: 1.775e9, totalBytes: 2.5e9 },
      }),
    );

    expect(view.tone).toBe("idle");
    expect(view.figure).toEqual({ value: "71", unit: "%" });
    expect(view.status).toEqual({ sentence: "Paused by you. Its data stays in quarantine." });
  });

  it("gives the reason of a job that failed", () => {
    const view = jobDetails(job({ state: "failed", detail: "no peer has the file list" }));

    expect(view.tone).toBe("idle");
    expect(view.problem).toBe("No peer has the file list.");
  });

  it.each([
    ["Pause (pause_job), Files (files), Delete", {}],
    ["Resume (resume_job), Files (files), Delete", { state: "queued", paused: true }],
    ["Pause (pause_job), Files, Delete", { state: "fetching" }],
    ["Files", { state: "checking" }],
    ["Open folder (open_folder), Delete", { state: "done", files: [file(1, "clean")] }],
    ["Delete", { state: "held", files: [HELD] }],
    ["Delete", { state: "cancelled" }],
  ] as const)("offers %s", (buttons, changes) => {
    const offered = jobDetails(job(changes as Partial<Job>)).actions;

    expect(offered.map(({ label, command }) => (command ? `${label} (${command})` : label)).join(", ")).toBe(buttons);
  });
});
