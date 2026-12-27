// One of several torrents to add: a tick, the name, a remark and the size. The name opens the choice of files.

import { Badge, Icon, Stack } from "@ngtongsheng/design-system";
import { classNames } from "./class-names.ts";
import "./base.css";
// The box to tick is the same.
import "./tick-row.css";
import "./review-row.css";

interface ReviewRowProps {
  /** From a stranger. */
  name: string;
  /** A tag for a repeat, the reason it failed, or a few words. */
  note?: { kind: "tag" | "problem" | "words"; text: string } | undefined;
  /** Ready to show; missing without a file list. */
  size?: string | undefined;
  on: boolean;
  /** It cannot be ticked. */
  locked?: boolean;
  onFlip: () => void;
  /** Missing while there is no file list to open. */
  onOpen?: (() => void) | undefined;
}

export function ReviewRow({ name, note, size, on, locked = false, onFlip, onOpen }: ReviewRowProps) {
  return (
    <Stack direction="row" gap={8} align="center" className={classNames("ui-review-row", on && "ui-review-row-on")}>
      <span className="ui-tick-row-box">
        <input type="checkbox" aria-label={name} checked={on} disabled={locked} onChange={onFlip} />
        {on && <Icon name="tick" size={14} />}
      </span>
      <span className="ui-review-row-name">
        {onOpen ? (
          <button type="button" title={name} onClick={onOpen}>
            {name}
          </button>
        ) : (
          <span title={name}>{name}</span>
        )}
      </span>
      {note?.kind === "tag" && <Badge tone="waiting">{note.text}</Badge>}
      {note && note.kind !== "tag" && (
        <span className={classNames("ui-review-row-note", note.kind === "problem" && "ui-review-row-problem")}>
          {note.text}
        </span>
      )}
      <span className="ui-review-row-size">{size}</span>
    </Stack>
  );
}
