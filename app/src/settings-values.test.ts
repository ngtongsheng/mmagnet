import { describe, expect, it } from "vitest";
import {
  activeRules,
  downloadRules,
  downloadText,
  readDownload,
  readNumber,
  stepActive,
  stepDownload,
  stepUpload,
  uploadRules,
} from "./settings-values.ts";

describe("the upload limit", () => {
  it("steps by 10 up to 100 and by 50 above", () => {
    expect([16, 20, 95, 100, 105, 150].map((value) => stepUpload(value, 1, 16))).toEqual([20, 30, 100, 150, 150, 200]);
    expect([200, 150, 105, 100, 30, 25].map((value) => stepUpload(value, -1, 16))).toEqual([150, 100, 100, 90, 20, 20]);
  });

  it("does not step below the smallest limit", () => {
    expect(stepUpload(20, -1, 16)).toBe(16);
    expect(stepUpload(16, -1, 16)).toBe(16);
  });

  it("is read with and without its unit, and not below the smallest", () => {
    expect(readNumber("250", 16)).toBe(250);
    expect(readNumber(" 250 KB/s ", 16)).toBe(250);
    expect(["15", "", "fast", "1.5", "-20", "4294967296"].map((typed) => readNumber(typed, 16))).toEqual(
      Array(6).fill(undefined),
    );
  });
});

describe("the download limit", () => {
  it("steps from none through 100, 250 and 500, then doubles", () => {
    expect([null, 16, 100, 250, 500, 1000, 700].map((value) => stepDownload(value, 1))).toEqual([
      100, 100, 250, 500, 1000, 2000, 1000,
    ]);
    expect([null, 16, 100, 250, 500, 2000, 700].map((value) => stepDownload(value, -1))).toEqual([
      null,
      null,
      null,
      100,
      250,
      1000,
      500,
    ]);
    expect(stepDownload(4_000_000_000, 1)).toBeLessThanOrEqual(4_294_967_295);
  });

  it("takes any number from the smallest, and none for empty", () => {
    expect(["", " none ", "16", "300 KB/s"].map((typed) => readDownload(typed, 16))).toEqual([null, null, 16, 300]);
    expect(readDownload("15", 16)).toBeUndefined();
    expect(downloadText(null)).toBe("None");
    expect(downloadText(100)).toBe("100 KB/s");
  });
});

describe("downloads at once", () => {
  it("steps by one and keeps at least one", () => {
    expect(stepActive(3, 1)).toBe(4);
    expect(stepActive(1, -1)).toBe(1);
    expect(readNumber("0", 1)).toBeUndefined();
  });
});

describe("what a stepper reads and steps to", () => {
  const download = downloadRules(16, 500);
  const upload = uploadRules(16, 200);
  const active = activeRules(3);
  const most = "4294967295";

  it("reaches no download limit by minus", () => {
    expect(download.step("100 KB/s", -1)).toEqual({ kbps: null });
  });

  it("has nothing that way at an end", () => {
    expect(download.step("None", -1)).toBeNull();
    expect(upload.step("16 KB/s", -1)).toBeNull();
    expect(active.step("1", -1)).toBeNull();
    expect([download.step(most, 1), upload.step(most, 1), active.step(most, 1)]).toEqual([null, null, null]);
  });

  it("reads empty and none as no download limit", () => {
    for (const typed of ["", "none"]) expect(download.read(typed)).toEqual({ ok: true, value: { kbps: null } });
  });

  it("names the smallest number for one below it", () => {
    expect(download.read("15")).toEqual({ ok: false, error: "The download limit is None or a number from 16 KB/s." });
    expect(upload.read("5")).toEqual({ ok: false, error: "The upload limit is a number from 16 KB/s." });
    expect(active.read("0")).toEqual({ ok: false, error: "Downloads at once is a number from 1." });
  });

  it("steps from the set value when the text cannot be read", () => {
    expect(download.step("fast", 1)).toEqual({ kbps: 1000 });
    expect(upload.step("5", -1)).toBe(150);
    expect(active.step("", 1)).toBe(4);
  });
});
