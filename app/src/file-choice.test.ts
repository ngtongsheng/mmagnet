import { describe, expect, it } from "vitest";
import type { OfferedFile } from "./api.ts";
import {
  allTicked,
  choiceSummary,
  downloadLabel,
  flip,
  flipAll,
  junkLabel,
  pickedFiles,
  startTicks,
} from "./file-choice.ts";

const file = (index: number, size: number, allowlisted: boolean): OfferedFile => ({
  index,
  name: `file ${index}`,
  size,
  allowlisted,
});

const FILES = [file(0, 691.4e6, true), file(2, 42e3, true), file(3, 4.4e6, false)];

describe("a choice of files", () => {
  it("starts with the allowlisted files, or with the job's choice", () => {
    expect(pickedFiles(FILES, startTicks(FILES))).toEqual([0, 2]);
    expect(pickedFiles(FILES, startTicks(FILES, [3]))).toEqual([3]);
  });

  it("leaves likely junk unticked until all are ticked", () => {
    const files = [...FILES, { ...file(4, 1e3, true), junk: "sample" as const }];

    expect(pickedFiles(files, startTicks(files))).toEqual([0, 2]);
    expect(pickedFiles(files, startTicks(files, [4]))).toEqual([4]);
    expect(pickedFiles(files, flipAll(files, startTicks(files)))).toEqual([0, 2, 3, 4]);
    expect(junkLabel("link")).toBe("Likely junk, web link");
  });

  it("flips one file and leaves the choice it had alone", () => {
    const start = startTicks(FILES);

    expect(pickedFiles(FILES, flip(start, 3))).toEqual([0, 2, 3]);
    expect(pickedFiles(FILES, flip(start, 0))).toEqual([2]);
    expect(pickedFiles(FILES, start)).toEqual([0, 2]);
  });

  it("ticks all, and then none", () => {
    const all = flipAll(FILES, startTicks(FILES));

    expect(allTicked(FILES, all)).toBe(true);
    expect(pickedFiles(FILES, flipAll(FILES, all))).toEqual([]);
  });

  it("sums the ticked files up beside all files and the room there is", () => {
    expect(choiceSummary(FILES, startTicks(FILES), 412e9)).toBe("691 MB of 696 MB, 412 GB free");
    expect(choiceSummary(FILES, new Set(), null)).toBe("0 B of 696 MB");
  });

  it.each([
    [0, "Download 0 files"],
    [1, "Download 1 file"],
    [2, "Download 2 files"],
  ])("counts %i files on the button", (count, label) => {
    expect(downloadLabel(count)).toBe(label);
  });
});
