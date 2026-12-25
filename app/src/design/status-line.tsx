// A dot and a few words: the state of the VPN lock.

import { Stack } from "@ngtongsheng/design-system";
import "./base.css";
import "./status-line.css";

interface StatusLineProps {
  tone: "connected" | "disconnected" | "off";
  text: string;
}

export function StatusLine({ tone, text }: StatusLineProps) {
  return (
    <Stack direction="row" gap={8} align="center" className={`ui-status-line-${tone}`} role="status">
      <span className="ui-status-line-dot" />
      <span className="ui-status-line-text" title={text}>
        {text}
      </span>
    </Stack>
  );
}
