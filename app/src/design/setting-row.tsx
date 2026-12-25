// A setting: its words at the left, its control at the right.

import { Stack } from "@ngtongsheng/design-system";
import type { ReactNode } from "react";
import "./base.css";
import "./setting-row.css";

interface SettingRowProps {
  label: string;
  children: ReactNode;
}

export function SettingRow({ label, children }: SettingRowProps) {
  return (
    <Stack direction="row" gap={8} align="center" className="ui-setting-row">
      <span className="ui-setting-row-label">{label}</span>
      {children}
    </Stack>
  );
}
