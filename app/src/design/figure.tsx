// A card's large number with its unit.

import "./base.css";
import "./figure.css";

interface FigureProps {
  text: string;
  unit: string;
}

export function Figure({ text, unit }: FigureProps) {
  return (
    <div className="ui-figure">
      <span className="ui-figure-text">{text}</span>
      <span className="ui-figure-unit">{unit}</span>
    </div>
  );
}
