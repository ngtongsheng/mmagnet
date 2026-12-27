import { describe, expect, it } from "vitest";
import { highestSpeed, speedCurvePaths } from "./speed-curve-path.ts";

const MINUTE = 60_000;

/** One sample a second, the newest at `end`. */
const sampled = (speeds: number[], end = MINUTE) =>
  speeds.map((bytesPerSecond, at) => ({ at: end - (speeds.length - 1 - at) * 1000, bytesPerSecond }));

describe("speedCurvePaths", () => {
  it("places a sample by its time", () => {
    const samples = [
      { at: 30_000, bytesPerSecond: 10 },
      { at: 33_000, bytesPerSecond: 10 },
    ];

    expect(speedCurvePaths(samples, MINUTE, MINUTE, 10).line).toBe("M170 13L187 13");
    expect(speedCurvePaths(samples, MINUTE + 3000, MINUTE, 10).line).toBe("M153 13L170 13");
  });

  it("averages the last five samples", () => {
    const { line } = speedCurvePaths(sampled([10, 0, 0, 0, 0, 0]), MINUTE, MINUTE, 10);

    expect(line.startsWith("M311.7 13")).toBe(true);
    expect(line.endsWith("L340 108")).toBe(true);
    // The fifth still counts the first: a fifth of it.
    expect(line).toContain("334.3 89");
  });

  it("bends through the midpoints", () => {
    expect(speedCurvePaths(sampled([0, 10, 10]), MINUTE, MINUTE, 10).line).toBe(
      "M328.7 108Q334.3 60.5 337.2 52.6L340 44.7",
    );
  });

  it("starts less than a minute of samples where the first one is, and closes the area there", () => {
    const { line, area } = speedCurvePaths(sampled([5, 5]), MINUTE, MINUTE, 5);

    expect(line).toBe("M334.3 13L340 13");
    expect(area).toBe("M334.3 13L340 13V110H334.3z");
  });

  it("leaves one sample as a point, and nothing without samples", () => {
    expect(speedCurvePaths(sampled([7]), MINUTE, MINUTE, 7).line).toBe("M340 13L340 13");
    expect(speedCurvePaths([], MINUTE, MINUTE, 0)).toEqual({ line: "", area: "" });
  });

  it("breaks the line at a gap and does not average over it", () => {
    const samples = [...sampled([10, 10], 30_000), ...sampled([0, 0])];

    expect(speedCurvePaths(samples, MINUTE, MINUTE, 10).line).toBe("M164.3 13L170 13M334.3 108L340 108");
  });

  it("stays on the base line while nothing arrives", () => {
    expect(speedCurvePaths(sampled([0, 0]), MINUTE, MINUTE, 0).line).toBe("M334.3 108L340 108");
  });
});

describe("highestSpeed", () => {
  it("is the highest average in the span, and zero without samples", () => {
    expect(highestSpeed(sampled([10, 0]), MINUTE, MINUTE)).toBe(10);
    expect(highestSpeed([...sampled([90], 1000), ...sampled([4])], 2 * MINUTE - 30_000, MINUTE)).toBe(4);
    expect(highestSpeed(sampled([0, 0]), MINUTE, MINUTE)).toBe(0);
    expect(highestSpeed([], MINUTE, MINUTE)).toBe(0);
  });
});
