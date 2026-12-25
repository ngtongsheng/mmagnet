// A card's large number with its unit.

import "./base.css";
import "./figure.css";

interface FigureProps {
  value: string;
  unit: string;
}

export function Figure({ value, unit }: FigureProps) {
  return (
    <div className="ui-figure">
      <span className="ui-figure-value">{value}</span>
      <span className="ui-figure-unit">{unit}</span>
    </div>
  );
}
