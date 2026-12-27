import { describe, expect, it } from "vitest";
import type { Job } from "./api.ts";
import { HISTORY_MS, recordSpeeds, type SpeedHistory } from "./speed-history.ts";

function job(id: string, bytesPerSecond: number, state: Job["state"] = "downloading"): Job {
  return {
    id,
    name: id,
    infoHash: "ab".repeat(20),
    state,
    paused: false,
    detail: null,
    waiting: null,
    cause: null,
    peers: null,
    progress: { doneBytes: 1, totalBytes: 2, bytesPerSecond },
    reached: null,
    files: [],
    check: null,
    torrent: null,
    web: false,
  };
}

const speeds = (history: SpeedHistory, id: string) => history.get(id)?.map((sample) => sample.bytesPerSecond);

describe("recordSpeeds", () => {
  it("keeps the samples of each job, oldest first", () => {
    const first = recordSpeeds(new Map(), [job("a", 1), job("b", 5)], 1000);
    const second = recordSpeeds(first, [job("a", 2), job("b", 6)], 2000);

    expect(speeds(second, "a")).toEqual([1, 2]);
    expect(speeds(second, "b")).toEqual([5, 6]);
    expect(speeds(first, "a")).toEqual([1]);
  });

  it("keeps a little over a minute and no more", () => {
    let history = recordSpeeds(new Map(), [job("a", 1)], 0);
    history = recordSpeeds(history, [job("a", 2)], 1);
    history = recordSpeeds(history, [job("a", 3)], HISTORY_MS + 1);

    expect(HISTORY_MS).toBe(70_000);
    expect(speeds(history, "a")).toEqual([2, 3]);
  });

  it("drops a job that left the queue", () => {
    const first = recordSpeeds(new Map(), [job("a", 1)], 0);

    expect(recordSpeeds(first, [], 1000).has("a")).toBe(false);
  });

  it("adds nothing for a job that does not download, and keeps what it has", () => {
    const first = recordSpeeds(new Map(), [job("a", 1)], 0);

    expect(speeds(recordSpeeds(first, [job("a", 9, "queued")], 1000), "a")).toEqual([1]);
  });
});
