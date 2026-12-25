// Something to tick: a file with its name, a warning and a remark if it has them and size, or a choice in words.

import { Badge, Icon, Stack } from "@ngtongsheng/design-system";
import { classNames } from "./class-names.ts";
import "./base.css";
import "./tick-row.css";

interface TickRowProps {
  /** A file's name, or the words of a choice. May hold text from a stranger. */
  name: string;
  /** What will happen to it, if that is not what one expects. */
  badge?: string | undefined;
  /** A remark on a file that does no harm, such as why it starts unticked. */
  note?: string | undefined;
  /** A file's size, ready to show. Without it the row is a choice in words, which wraps. */
  text?: string;
  on: boolean;
  onFlip: () => void;
}

export function TickRow({ name, badge, note, text, on, onFlip }: TickRowProps) {
  return (
    <label className={classNames("ui-tick-row", text === undefined && "ui-tick-row-words")}>
      <Stack as="span" direction="row" gap={8} align="center">
        <span className="ui-tick-row-box">
          <input type="checkbox" checked={on} onChange={onFlip} />
          {on && <Icon name="tick" size={14} />}
        </span>
        <span className="ui-tick-row-name" title={name}>
          {name}
        </span>
        {text !== undefined && (
          <>
            {(note || badge) && (
              <Stack as="span" direction="row" gap={8}>
                {note && <Badge tone="ready">{note}</Badge>}
                {badge && <Badge tone="failed">{badge}</Badge>}
              </Stack>
            )}
            <span className="ui-tick-row-text">{text}</span>
          </>
        )}
      </Stack>
    </label>
  );
}
