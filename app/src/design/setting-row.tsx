// A setting: its words at the left, its control at the right.

import { Stack } from "@ngtongsheng/design-system";
import type { ReactNode } from "react";
import "./base.css";
import "./setting-row.css";

interface SettingRowProps {
  label: string;
  children: ReactNode;
  /** Gives the control one width, shared by the rows, for a control that fills what it gets. */
  fixed?: boolean;
}

export function SettingRow({ label, children, fixed }: SettingRowProps) {
  return (
    <Stack direction="row" gap={8} align="center" className="ui-setting-row">
      <span className="ui-setting-row-label">{label}</span>
      {fixed ? <div className="ui-setting-row-fixed">{children}</div> : children}
    </Stack>
  );
}
