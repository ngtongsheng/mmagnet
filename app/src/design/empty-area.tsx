// Where the list is when there is nothing in it. All of it can be clicked.

import { Icon } from "./icon.tsx";
import "./base.css";
import "./empty-area.css";

interface EmptyAreaProps {
  /** The accessible name of what a click does. */
  label: string;
  title: string;
  hint: string;
  onPick: () => void;
}

export function EmptyArea({ label, title, hint, onPick }: EmptyAreaProps) {
  return (
    <button type="button" className="ui-empty-area" aria-label={label} onClick={onPick}>
      <span className="ui-empty-area-mark">
        <Icon name="download" size={36} />
      </span>
      <span className="ui-empty-area-title">{title}</span>
      <span className="ui-empty-area-hint">{hint}</span>
    </button>
  );
}
