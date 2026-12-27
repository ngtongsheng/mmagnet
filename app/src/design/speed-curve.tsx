// The download speed over the last minute, drawn on a coloured card. It glides to the left while samples arrive.

import { useLayoutEffect, useRef } from "react";
import type { SpeedSample } from "../speed-history.ts";
import { CURVE_HEIGHT, CURVE_WIDTH, GAP_MS, highestSpeed, LOWEST_SCALE, speedCurvePaths } from "./speed-curve-path.ts";
import "./base.css";
import "./speed-curve.css";

const SPAN_MS = 60_000;
/** The chart runs this far behind, so that a new sample enters from the right edge. */
const BEHIND_MS = 1000;
/** How fast the scale follows the highest speed. */
const EASE_MS = 500;

interface SpeedCurveProps {
  /** The speeds of the last minute and a little before it, oldest first. */
  samples: readonly SpeedSample[];
  /** No glide, only a redraw for each new samples: for a window that is not on screen. */
  still?: boolean;
}

export function SpeedCurve({ samples, still = false }: SpeedCurveProps) {
  const area = useRef<SVGPathElement>(null);
  const line = useRef<SVGPathElement>(null);
  /** The scale as it was last drawn, to ease from. */
  const scale = useRef({ top: 0, at: 0 });

  useLayoutEffect(() => {
    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)");
    const newest = samples.at(-1)?.at ?? 0;
    const fresh = () => Date.now() - newest <= GAP_MS;
    let frame = 0;

    const draw = (now: number, top: number) => {
      scale.current = { top, at: Date.now() };
      const paths = speedCurvePaths(samples, now, SPAN_MS, top);
      area.current?.setAttribute("d", paths.area);
      line.current?.setAttribute("d", paths.line);
    };
    const glide = () => {
      const now = Date.now() - BEHIND_MS;
      const goal = highestSpeed(samples, now, SPAN_MS);
      const { top, at } = scale.current;
      const eased = top > 0 ? top + (goal - top) * (1 - Math.exp(-(Date.now() - at) / EASE_MS)) : goal;
      draw(now, Math.max(eased, goal * LOWEST_SCALE));
      if (fresh()) frame = requestAnimationFrame(glide);
    };
    const start = () => {
      cancelAnimationFrame(frame);
      if (!reduced.matches && !still && fresh()) glide();
      // Standing: the newest sample is at the right edge.
      else draw(newest, highestSpeed(samples, newest, SPAN_MS));
    };

    start();
    reduced.addEventListener("change", start);
    return () => {
      cancelAnimationFrame(frame);
      reduced.removeEventListener("change", start);
    };
  }, [samples, still]);

  return (
    <svg
      className="ui-speed-curve"
      viewBox={`0 0 ${CURVE_WIDTH} ${CURVE_HEIGHT}`}
      preserveAspectRatio="none"
      role="img"
      aria-label="Download speed, last minute"
    >
      <path ref={area} className="ui-speed-curve-area" />
      <path ref={line} className="ui-speed-curve-line" />
    </svg>
  );
}
