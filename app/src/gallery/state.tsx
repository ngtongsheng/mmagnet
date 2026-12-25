// How the gallery lays states out: each under its name, side by side.

import { Stack } from "@ngtongsheng/design-system";
import type { ReactNode } from "react";

interface StateProps {
  name: string;
  /** In px, where the part takes its container's. */
  width?: number;
  children: ReactNode;
}

export function State({ name, width, children }: StateProps) {
  return (
    <Stack gap={8} align={width ? "stretch" : "start"} className="gallery-state" style={{ width }}>
      {children}
      <span>{name}</span>
    </Stack>
  );
}

interface StatesProps {
  /** Parts that sit on the white card in the app are shown on it. */
  ground?: "surface";
  children: ReactNode;
}

export function States({ ground, children }: StatesProps) {
  return (
    <Stack direction="row" gap={16} align="start" wrap className={ground && "gallery-ground-surface"}>
      {children}
    </Stack>
  );
}
