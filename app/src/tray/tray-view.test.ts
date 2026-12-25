import { describe, expect, it } from "vitest";
import type { Job } from "../api.ts";
import { shownJob } from "../job-view.ts";
import { pausable, trayView } from "./tray-view.ts";

function job(id: string, changes: Partial<Job> = {}): Job {
  return {
    id,
    name: `film ${id}`,
    infoHash: id.repeat(8),
    state: "downloading",
    paused: false,
    detail: null,
    waiting: null,
    cause: null,
    peers: null,
    progress: { doneBytes: 4e8, totalBytes: 1e9, bytesPerSecond: 1e6 },
    reached: null,
    files: [],
    check: null,
    torrent: null,
    web: false,
    ...changes,
  };
}

describe("the tray panel", () => {
  it("says that nothing is downloading without a running download", () => {
    const over = [job("a", { state: "done" }), job("b", { paused: true }), job("c", { state: "queued" })];
    for (const jobs of [[], over]) {
      expect(trayView(jobs)).toEqual({ speed: undefined, rows: [], note: "Nothing is downloading" });
    }
  });

  it("shows one download with its speed, bar and time left", () => {
    expect(trayView([job("a")])).toEqual({
      speed: "1.0 MB/s",
      rows: [{ id: "a", name: "film a", time: "10 min", progress: 0.4 }],
      note: undefined,
    });
  });

  it("shows three of five downloads and counts all in the speed", () => {
    const view = trayView(["a", "b", "c", "d", "e"].map((id) => job(id)));
    expect(view.speed).toBe("5.0 MB/s");
    expect(view.rows.map((row) => row.id)).toEqual(["a", "b", "c"]);
    expect(view.note).toBe("and 2 more");
  });

  it("says why a download without speed waits", () => {
    const fetching = job("a", { state: "fetching", cause: "file-list", progress: null });
    expect(trayView([fetching]).rows).toEqual([
      { id: "a", name: "film a", time: "Getting files", progress: undefined },
    ]);
  });
});

it("picks for Pause all every job that can be paused, the queued ones first", () => {
  const jobs = [
    job("a"),
    job("b", { state: "queued" }),
    job("c", { state: "fetching" }),
    job("d", { paused: true }),
    job("e", { state: "queued", paused: true }),
    job("f", { state: "checking" }),
    job("g", { state: "done" }),
    job("h", { state: "held" }),
    job("i", { state: "failed" }),
  ];
  expect(pausable(jobs)).toEqual(["b", "a", "c"]);
  expect(pausable([])).toEqual([]);
});

it("chooses a notification's job under All, if the queue has it", () => {
  const jobs = [job("a"), job("b")];
  expect(shownJob(jobs, "b")).toEqual({ filter: "all", chosenId: "b" });
  expect(shownJob(jobs, "ffffffff")).toBeUndefined();
  expect(shownJob([], "a")).toBeUndefined();
});
