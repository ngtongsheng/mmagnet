import { describe, expect, it } from "vitest";
import type { HeldReason, Job, JobFile } from "./api.ts";
import { checkBlocks } from "./checkpoint.ts";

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

const file = (index: number, state: "pending" | "clean" | "released"): JobFile => ({
  index,
  name: `file ${index}`,
  size: 1,
  state,
});

const held = (reason: HeldReason): JobFile => ({
  index: 0,
  name: "setup.exe",
  size: 1,
  state: "held",
  reason,
  detail: "what the gate said",
});

/** The four rows as one line each: "-" for open, else the word. */
const marks = (changes: Partial<Job>) =>
  checkBlocks(job(changes)).map((block) => block.steps.map((step) => step.word ?? "-"));

const OPEN = ["-", "-", "-", "-"];

describe("checkBlocks", () => {
  it("names the four checks in the drawn order", () => {
    expect(checkBlocks(job({}))[0].steps.map((step) => step.name)).toEqual([
      "Allowed type",
      "Content matches name",
      "Defender scan",
      "Marked as from the web",
    ]);
  });

  it("leaves all open while downloading", () => {
    expect(marks({})).toEqual([OPEN]);
  });

  it("marks what runs and what passed while checking, and nothing else", () => {
    const check = { file: 0, running: "scan", passed: ["allowed-type", "content"] } as const;

    expect(marks({ state: "checking", check: { ...check, passed: [...check.passed] } })).toEqual([
      ["Passed", "Passed", "Scanning", "-"],
    ]);
    expect(marks({ state: "checking", check: { file: 0, running: "scan", passed: [] } })).toEqual([
      ["-", "-", "Scanning", "-"],
    ]);
    expect(marks({ state: "checking" })).toEqual([OPEN]);
  });

  it("names the file being checked only when there are several", () => {
    const check = { file: 1, running: "content", passed: [] } as const;
    const checking = (files: JobFile[]) =>
      checkBlocks(job({ state: "checking", files, check: { ...check, passed: [] } }))[0].file;

    expect(checking([file(1, "pending")])).toBeUndefined();
    expect(checking([file(0, "pending"), file(1, "pending")])).toBe("file 1");
  });

  it("says all passed for a done job whose files are all clean", () => {
    expect(marks({ state: "done", files: [file(0, "clean")] })).toEqual([["Passed", "Passed", "Passed", "Passed"]]);
  });

  it("claims nothing for a done job with a released file or with no file", () => {
    expect(marks({ state: "done", files: [file(0, "clean"), file(1, "released")] })).toEqual([]);
    expect(marks({ state: "done" })).toEqual([]);
  });

  it.each([
    ["not-allowlisted", ["Not allowed", "-", "-", "-"]],
    ["type-mismatch", ["Passed", "Does not match", "-", "-"]],
    ["threat", ["-", "-", "Threat found", "-"]],
    ["unscanned", ["-", "-", "Not scanned", "-"]],
    ["not-moved", ["-", "-", "-", "Not moved"]],
    ["missing", OPEN],
  ] as const)("marks a file held as %s", (reason, row) => {
    expect(marks({ state: "held", files: [held(reason)] })).toEqual([row]);
  });

  it("has one block for each held file, with the gate's words except for a type that is not allowed", () => {
    const files = [file(0, "clean"), held("not-allowlisted"), { ...held("threat"), index: 2, name: "virus.zip" }];
    const blocks = checkBlocks(job({ state: "held", files }));

    expect(blocks.map((block) => [block.file, block.detail])).toEqual([
      ["setup.exe", undefined],
      ["virus.zip", "what the gate said"],
    ]);
  });

  it("says that a missing file is gone", () => {
    const [block] = checkBlocks(job({ state: "held", files: [held("missing")] }));

    expect(block.sentence).toBe("The file is gone from quarantine");
    expect(block.detail).toBe("what the gate said");
  });

  it.each(["queued", "rejected", "failed", "cancelled"] as const)("has no block for a %s job", (state) => {
    expect(marks({ state })).toEqual([]);
  });

  it("has no block for a job that does not move", () => {
    expect(marks({ waiting: "no peers found yet" })).toEqual([]);
  });
});
