// The download speed over time, drawn on a coloured card.

import { CURVE_HEIGHT, CURVE_WIDTH, speedCurvePath } from "./speed-curve-path.ts";
import "./base.css";
import "./speed-curve.css";

interface SpeedCurveProps {
  /** Bytes per second over the last five minutes, oldest first. */
  samples: number[];
}

export function SpeedCurve({ samples }: SpeedCurveProps) {
  const line = speedCurvePath(samples);
  return (
    <svg
      className="ui-speed-curve"
      viewBox={`0 0 ${CURVE_WIDTH} ${CURVE_HEIGHT}`}
      preserveAspectRatio="none"
      role="img"
      aria-label="Download speed, last five minutes"
    >
      {line && (
        <>
          <path className="ui-speed-curve-area" d={`${line}V${CURVE_HEIGHT}H0z`} />
          <path className="ui-speed-curve-line" d={line} />
        </>
      )}
    </svg>
  );
}
