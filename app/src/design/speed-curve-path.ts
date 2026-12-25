export const CURVE_WIDTH = 340;
export const CURVE_HEIGHT = 110;

const BASE = 108;
/** The highest sample stops short of the top edge. */
const RISE = 95;

/**
 * The line through the samples, oldest at the left edge and newest at the right, scaled to the highest one. One sample
 * is a level line. Empty without samples.
 */
export function speedCurvePath(samples: number[]): string {
  if (samples.length === 0) return "";
  const points = samples.length === 1 ? [samples[0], samples[0]] : samples;
  const highest = Math.max(...points, 0);
  const round = (value: number) => Math.round(value * 10) / 10;
  return points
    .map((sample, at) => {
      const x = round((at * CURVE_WIDTH) / (points.length - 1));
      const y = round(highest > 0 ? BASE - (Math.max(sample, 0) / highest) * RISE : BASE);
      return `${at === 0 ? "M" : "L"}${x} ${y}`;
    })
    .join("");
}
