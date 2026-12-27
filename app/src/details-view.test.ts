import { describe, expect, it } from "vitest";
import type { Job, JobFile } from "./api.ts";
import { heldLoss, jobDetails, offersOpenFolder, releaseWarning, removeBoxes, severalDetails } from "./details-view.ts";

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
    torrent: null,
    web: false,
    ...changes,
  };
}

describe("a web download", () => {
  const web = (changes: Partial<Job>) => jobDetails(job({ web: true, ...changes }));
  const labels = (changes: Partial<Job>) => web(changes).actions.map(({ label }) => label);

  it("has no files to choose and no peers", () => {
    expect(labels({})).toEqual(["Pause", "Delete"]);
    expect(labels({ paused: true, state: "queued" })).toEqual(["Resume", "Delete"]);
    expect(labels({ state: "checking" })).toEqual([]);
    expect(web({ peers: 0, reached: { doneBytes: 1e6, totalBytes: 2e6 } }).summary).toBe("1 of 2 MB");
  });

  it("says that the server does not answer, not peers", () => {
    const silent = web({ cause: "no-answer", waiting: "the server sends nothing" });
    expect(silent.status).toEqual({ title: "No answer", sentence: "The server sends nothing." });
  });
});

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

    expect(view.figure).toEqual({ value: "11.4", note: "MB/s" });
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

    expect(view.figure).toEqual({ value: "0", note: "MB/s" });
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
    expect(view.figure).toEqual({ value: "71", note: "%" });
    expect(view.status).toEqual({ sentence: "Paused by you. Its data stays in quarantine." });
  });

  it("gives the reason of a job that failed", () => {
    const view = jobDetails(job({ state: "failed", detail: "no peer has the file list" }));

    expect(view.tone).toBe("idle");
    expect(view.problem).toBe("No peer has the file list.");
  });

  it.each([
    ["Pause (pause_job), Choose files (files), Delete (delete)", {}],
    ["Resume (resume_job), Choose files (files), Delete (delete)", { state: "queued", paused: true }],
    ["Pause (pause_job), Choose files, Delete (delete)", { state: "fetching" }],
    ["Choose files", { state: "checking" }],
    ["Open folder (open_folder), Delete (delete)", { state: "done", files: [file(1, "clean")] }],
    ["Delete (delete)", { state: "held", files: [HELD] }],
    ["Delete (delete)", { state: "cancelled" }],
  ] as const)("offers %s", (buttons, changes) => {
    const offered = jobDetails(job(changes as Partial<Job>)).actions;

    expect(offered.map(({ label, command }) => (command ? `${label} (${command})` : label)).join(", ")).toBe(buttons);
  });
});

describe("the delete question", () => {
  const boxes = (changes: Partial<Job>) => removeBoxes(job(changes)).map((box) => [box.label, box.ticked]);

  it("has no box without delivered files or a .torrent file", () => {
    expect(boxes({ state: "held", files: [HELD] })).toEqual([]);
  });

  it("keeps delivered files unless ticked, and removes the .torrent file unless unticked", () => {
    const files = [file(1, "clean"), file(1, "released"), HELD];

    expect(boxes({ state: "held", files, torrent: "film.torrent" })).toEqual([
      ["Also move 2 delivered files to the Recycle Bin", false],
      ["Also move film.torrent to the Recycle Bin", true],
    ]);
    expect(boxes({ state: "done", files: [file(1, "clean")] })).toEqual([
      ["Also move 1 delivered file to the Recycle Bin", false],
    ]);
  });

  it("says how many held files are deleted for good, not counting missing ones", () => {
    const gone: JobFile = { ...HELD, reason: "missing" };

    expect(heldLoss(job({ files: [HELD, gone] }))).toBe("1 held file is deleted for good.");
    expect(heldLoss(job({ files: [HELD, HELD] }))).toBe("2 held files are deleted for good.");
    expect(heldLoss(job({ files: [gone, file(1, "clean")] }))).toBeUndefined();
  });
});

describe("releaseWarning", () => {
  const program =
    "It is a program and was held for that reason. Once opened, it can do anything you can do on this PC.";

  it.each([
    ["setup.exe", "not-allowlisted", program],
    ["movie.mp4.PS1", "not-allowlisted", program],
    [
      "exe/poster.jpg",
      "not-allowlisted",
      "Its type is not on your list of allowed types and it was held for that reason.",
    ],
    ["film.mkv", "type-mismatch", "Its content does not match its name."],
    ["film.mkv", "unscanned", "No virus scan has vouched for it."],
    ["film.mkv", "not-moved", "It passed every check but could not be moved."],
    ["virus.exe", "threat", undefined],
    ["gone.mkv", "missing", undefined],
  ] as const)("for %s held as %s", (name, reason, warning) => {
    expect(releaseWarning({ name, reason })).toBe(warning);
  });
});

describe("several jobs", () => {
  it("opens a folder only where the job offers it", () => {
    expect(offersOpenFolder(job({ state: "done", files: [file(1, "clean")] }))).toBe(true);
    expect(offersOpenFolder(job({ state: "held", files: [HELD] }))).toBe(false);
    expect(offersOpenFolder(job({ state: "done" }))).toBe(false);
    expect(offersOpenFolder(job({ state: "downloading" }))).toBe(false);
  });

  it("sums the sizes that are known", () => {
    const jobs = [
      job({ progress: progress(1, 6.1e9) }),
      job({ state: "queued", reached: { doneBytes: 1, totalBytes: 1e9 } }),
      job({ state: "done", files: [file(7e8, "clean"), file(2e8, "clean")] }),
      job({ state: "done" }),
    ];
    expect(severalDetails(jobs)).toEqual({ title: "4 selected", size: "8.0 GB" });
    expect(severalDetails([job({}), job({})])).toEqual({ title: "2 selected", size: undefined });
  });
});
