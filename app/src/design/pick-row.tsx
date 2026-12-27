// One of a list to choose from: a drawing, a name, and a few words at the right.

import { type IconSlot, PartIcon, Stack } from "@ngtongsheng/design-system";
import { classNames } from "./class-names.ts";
import "./base.css";
import "./pick-row.css";

interface PickRowProps {
  icon: IconSlot;
  /** May be from a stranger. */
  name: string;
  text: string;
  selected: boolean;
  /** The colour of the mark while selected: `done` for a connection that holds, `idle` for none, `warning` for one to
   * think twice about; else downloading. */
  tone?: "done" | "idle" | "warning";
  /** For the row that opens more rows under it. */
  expanded?: boolean;
  onPick: () => void;
}

export function PickRow({ icon, name, text, selected, tone, expanded, onPick }: PickRowProps) {
  return (
    <button
      type="button"
      className={classNames("ui-pick-row", tone && `ui-pick-row-${tone}`)}
      aria-current={selected}
      aria-expanded={expanded}
      onClick={onPick}
    >
      <Stack as="span" direction="row" gap={8} align="center">
        <span className="ui-pick-row-mark">
          <PartIcon icon={icon} />
        </span>
        <span className="ui-pick-row-name" title={name}>
          {name}
        </span>
        <span className="ui-pick-row-text">{text}</span>
      </Stack>
    </button>
  );
}
