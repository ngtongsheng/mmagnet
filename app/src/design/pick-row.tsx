// One of a list to choose from: a drawing, a name, and a few words at the right.

import { Icon, type IconName } from "./icon.tsx";
import "./base.css";
import "./pick-row.css";

interface PickRowProps {
  icon: IconName;
  /** May be from a stranger. */
  name: string;
  text: string;
  selected: boolean;
  onPick: () => void;
}

export function PickRow({ icon, name, text, selected, onPick }: PickRowProps) {
  return (
    <button type="button" className="ui-pick-row" aria-current={selected} onClick={onPick}>
      <span className="ui-pick-row-mark">
        <Icon name={icon} size={16} />
      </span>
      <span className="ui-pick-row-name" title={name}>
        {name}
      </span>
      <span className="ui-pick-row-text">{text}</span>
    </button>
  );
}
