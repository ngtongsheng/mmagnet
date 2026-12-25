// A file to tick: box, name, a warning if it has one, and size.

import { Icon } from "./icon.tsx";
import "./base.css";
import "./tick-row.css";

interface TickRowProps {
  /** May be from a stranger. */
  name: string;
  /** What will happen to it, if that is not what one expects. */
  badge?: string;
  /** Ready to show. */
  size: string;
  on: boolean;
  onFlip: () => void;
}

export function TickRow({ name, badge, size, on, onFlip }: TickRowProps) {
  return (
    <label className="ui-tick-row">
      <span className="ui-tick-row-box">
        <input type="checkbox" checked={on} onChange={onFlip} />
        {on && <Icon name="check" size={14} />}
      </span>
      <span className="ui-tick-row-name" title={name}>
        {name}
      </span>
      <span>{badge && <span className="ui-tick-row-badge">{badge}</span>}</span>
      <span className="ui-tick-row-size">{size}</span>
    </label>
  );
}
