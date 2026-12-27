import type { SpeedSample } from "../speed-history.ts";

export const CURVE_WIDTH = 340;
export const CURVE_HEIGHT = 110;

const BASE = 108;
/** A speed as high as the scale stops short of the top edge. */
const RISE = 95;
const AVERAGED = 5;

/** Samples further apart than this have nothing between them: the job did not download. */
export const GAP_MS = 3000;
/** The smallest scale that still keeps a speed inside the chart, as a share of that speed. */
export const LOWEST_SCALE = RISE / BASE;

/** The samples in stretches without a gap, each speed averaged with up to four before it. */
function smoothStretches(samples: readonly SpeedSample[]): SpeedSample[][] {
  const stretches: SpeedSample[][] = [];
  let recent: number[] = [];
  let previous = Number.NEGATIVE_INFINITY;
  for (const { at, bytesPerSecond } of samples) {
    if (at - previous > GAP_MS) {
      recent = [];
      stretches.push([]);
    }
    previous = at;
    recent = [...recent, Math.max(bytesPerSecond, 0)].slice(-AVERAGED);
    const average = recent.reduce((sum, speed) => sum + speed, 0) / recent.length;
    stretches.at(-1)?.push({ at, bytesPerSecond: average });
  }
  return stretches;
}

/** The highest speed that the chart shows: of the span that ends at `now`, and of what is about to enter it. */
export function highestSpeed(samples: readonly SpeedSample[], now: number, span: number): number {
  const shown = smoothStretches(samples)
    .flat()
    .filter((sample) => sample.at >= now - span - GAP_MS);
  return Math.max(0, ...shown.map((sample) => sample.bytesPerSecond));
}

const round = (value: number) => Math.round(value * 10) / 10;

/**
 * The line and the area under it. A sample's time gives its place: `now` is the right edge and `now - span` the left
 * one, `top` is the speed that reaches full height. What lies outside is for the chart to cut off. The line bends
 * through the midpoints between samples and breaks at a gap. Both paths are empty without samples.
 */
export function speedCurvePaths(samples: readonly SpeedSample[], now: number, span: number, top: number) {
  let line = "";
  let area = "";
  for (const stretch of smoothStretches(samples)) {
    const points = stretch.map(({ at, bytesPerSecond }) => ({
      x: round(CURVE_WIDTH - ((now - at) / span) * CURVE_WIDTH),
      y: round(top > 0 ? BASE - (bytesPerSecond / top) * RISE : BASE),
    }));
    const first = points[0];
    const last = points[points.length - 1];
    let path = `M${first.x} ${first.y}`;
    for (let at = 1; at < points.length - 1; at++) {
      const { x, y } = points[at];
      const next = points[at + 1];
      path += `Q${x} ${y} ${round((x + next.x) / 2)} ${round((y + next.y) / 2)}`;
    }
    path += `L${last.x} ${last.y}`;
    line += path;
    area += `${path}V${CURVE_HEIGHT}H${first.x}z`;
  }
  return { line, area };
}
