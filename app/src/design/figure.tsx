// A card's large number with its unit.

import { Stack } from "@ngtongsheng/design-system";
import "./base.css";
import "./figure.css";

interface FigureProps {
  text: string;
  unit: string;
}

export function Figure({ text, unit }: FigureProps) {
  return (
    <Stack direction="row" gap={8} align="baseline">
      <span className="ui-figure-text">{text}</span>
      <span className="ui-figure-unit">{unit}</span>
    </Stack>
  );
}
