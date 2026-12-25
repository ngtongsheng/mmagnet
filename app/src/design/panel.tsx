// The small card that stands by itself on the screen, beside the tray icon: a title, what goes on, and its buttons.

import type { ReactNode } from "react";
import "./base.css";
import "./panel.css";

interface PanelProps {
  title: string;
  /** A figure at the right of the title. */
  aside?: string;
  children?: ReactNode;
  /** The buttons of the bottom row, the main one first. */
  actions: ReactNode;
}

export function Panel({ title, aside, children, actions }: PanelProps) {
  return (
    <main className="ui-panel">
      <div className="ui-panel-head">
        <h1 className="ui-panel-title">{title}</h1>
        {aside && <span className="ui-panel-aside">{aside}</span>}
      </div>
      {children}
      <div className="ui-panel-actions">{actions}</div>
    </main>
  );
}
