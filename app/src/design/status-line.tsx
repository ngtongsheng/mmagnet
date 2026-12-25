// A dot and a few words: the state of the VPN lock.

import "./base.css";
import "./status-line.css";

interface StatusLineProps {
  tone: "connected" | "disconnected" | "off";
  text: string;
}

export function StatusLine({ tone, text }: StatusLineProps) {
  return (
    <div className={`ui-status-line ui-status-line-${tone}`} role="status">
      <span className="ui-status-line-dot" />
      <span className="ui-status-line-text" title={text}>
        {text}
      </span>
    </div>
  );
}
