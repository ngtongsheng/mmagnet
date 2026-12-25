import { describe, expect, it } from "vitest";
import { speedCurvePath } from "./speed-curve-path.ts";

describe("speedCurvePath", () => {
  it("spreads the samples over the width and scales them to the highest", () => {
    expect(speedCurvePath([0, 5, 10])).toBe("M0 108L170 60.5L340 13");
  });

  it("draws one sample as a level line", () => {
    expect(speedCurvePath([7])).toBe("M0 13L340 13");
  });

  it("stays on the base line while nothing arrives", () => {
    expect(speedCurvePath([0, 0])).toBe("M0 108L340 108");
    expect(speedCurvePath([])).toBe("");
  });
});
