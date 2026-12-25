// Something to tick: a file with its name, a warning if it has one and size, or a choice in words.

import { classNames } from "./class-names.ts";
import { Icon } from "./icon.tsx";
import "./base.css";
import "./tick-row.css";

interface TickRowProps {
  /** A file's name, or the words of a choice. May hold text from a stranger. */
  name: string;
  /** What will happen to it, if that is not what one expects. */
  badge?: string;
  /** A file's size, ready to show. Without it the row is a choice in words, which wraps. */
  size?: string;
  on: boolean;
  onFlip: () => void;
}

export function TickRow({ name, badge, size, on, onFlip }: TickRowProps) {
  return (
    <label className={classNames("ui-tick-row", size === undefined && "ui-tick-row-words")}>
      <span className="ui-tick-row-box">
        <input type="checkbox" checked={on} onChange={onFlip} />
        {on && <Icon name="check" size={14} />}
      </span>
      <span className="ui-tick-row-name" title={name}>
        {name}
      </span>
      {size !== undefined && (
        <>
          <span>{badge && <span className="ui-tick-row-badge">{badge}</span>}</span>
          <span className="ui-tick-row-size">{size}</span>
        </>
      )}
    </label>
  );
}
