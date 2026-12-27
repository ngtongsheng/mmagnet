import { describe, expect, it, vi } from "vitest";
import type { Job, JobFile } from "./api.ts";
import { deleteSeveral, severalQuestion } from "./delete-several.ts";

function job(id: string, changes: Partial<Job> = {}): Job {
  return {
    id,
    name: `job ${id}`,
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

const CLEAN: JobFile = { index: 0, name: "film.mkv", size: 1, state: "clean" };
const HELD: JobFile = { index: 1, name: "setup.exe", size: 1, state: "held", reason: "threat", detail: "Test" };

describe("severalQuestion", () => {
  it("counts one", () => {
    const view = severalQuestion([job("1", { state: "held", files: [CLEAN, HELD], torrent: "a.torrent" })]);
    expect(view.title).toBe("Delete 1 download?");
    expect(view.leaves).toBe("It leaves the list and its quarantine data is removed for good.");
    expect(view.held).toBe("1 held file is deleted for good.");
    expect(view.boxes.map(({ label, ticked }) => [label, ticked])).toEqual([
      ["Also move 1 finished download to the Recycle Bin", false],
      ["Also move 1 .torrent file to the Recycle Bin", true],
    ]);
  });

  it("counts several mixed jobs and sums the held files", () => {
    const view = severalQuestion([
      job("1", { state: "done", files: [CLEAN, CLEAN], torrent: "a.torrent" }),
      job("2", { state: "held", files: [CLEAN, HELD, HELD], torrent: "b.torrent" }),
      job("3", { state: "held", files: [HELD] }),
      job("4", { torrent: "d.torrent" }),
    ]);
    expect(view.title).toBe("Delete 4 downloads?");
    expect(view.leaves).toBe("They leave the list and their quarantine data is removed for good.");
    expect(view.held).toBe("3 held files are deleted for good.");
    expect(view.stays).toBeUndefined();
    expect(view.boxes.map(({ label }) => label)).toEqual([
      "Also move 2 finished downloads to the Recycle Bin",
      "Also move 3 .torrent files to the Recycle Bin",
    ]);
  });

  it("shows no box that applies to no job", () => {
    const view = severalQuestion([job("1"), job("2")]);
    expect(view.boxes).toEqual([]);
    expect(view.held).toBeUndefined();
  });

  it("leaves out jobs being checked", () => {
    const checking = job("2", { state: "checking", torrent: "b.torrent", files: [HELD] });
    const view = severalQuestion([job("1"), checking]);
    expect(view.targets.map(({ id }) => id)).toEqual(["1"]);
    expect(view.title).toBe("Delete 1 download?");
    expect(view.stays).toBe("1 download is being checked and stays.");
    expect(view.boxes).toEqual([]);
    expect(view.held).toBeUndefined();

    const only = severalQuestion([checking, job("3", { state: "checking" })]);
    expect(only.targets).toEqual([]);
    expect(only.title).toBe("Delete 2 downloads?");
    expect(only.leaves).toBeUndefined();
    expect(only.stays).toBe("2 downloads are being checked and stay.");
  });
});

describe("deleteSeveral", () => {
  const jobs = [
    job("1", { state: "done", files: [CLEAN], torrent: "a.torrent" }),
    job("2", { torrent: "b.torrent" }),
    job("3", { state: "done", files: [CLEAN] }),
  ];
  const current = (id: string) => jobs.find((job) => job.id === id);

  it("sends each job only the flags that apply to it", async () => {
    const remove = vi.fn(async () => []);
    await deleteSeveral(["1", "2", "3"], { downloads: true, torrent: true }, current, remove);
    expect(remove.mock.calls).toEqual([
      ["1", { downloads: true, torrent: true }],
      ["2", { downloads: false, torrent: true }],
      ["3", { downloads: true, torrent: false }],
    ]);
  });

  it("goes on after a failure and names each job", async () => {
    const remove = vi.fn(async (id: string) => {
      if (id === "2") throw "it is busy";
      return id === "3" ? ["film.mkv was left alone"] : [];
    });
    const left = await deleteSeveral(["1", "2", "3"], { downloads: false, torrent: false }, current, remove);
    expect(remove).toHaveBeenCalledTimes(3);
    expect(left).toEqual(["job 2: it is busy", "job 3: film.mkv was left alone"]);
  });

  it("skips a job that left the queue", async () => {
    const remove = vi.fn(async () => []);
    await deleteSeveral(["9", "2"], { downloads: false, torrent: false }, current, remove);
    expect(remove.mock.calls).toEqual([["2", { downloads: false, torrent: false }]]);
  });
});
