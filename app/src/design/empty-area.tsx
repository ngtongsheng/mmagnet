// Where the list is when there is nothing in it. All of it can be clicked.

import { Icon, Stack } from "@ngtongsheng/design-system";
import "./base.css";
import "./empty-area.css";

interface EmptyAreaProps {
  /** The accessible name of what a click does. */
  label: string;
  title: string;
  hint: string;
  onClick: () => void;
}

export function EmptyArea({ label, title, hint, onClick }: EmptyAreaProps) {
  return (
    <button type="button" className="ui-empty-area" aria-label={label} onClick={onClick}>
      <Stack as="span" gap={16} align="center">
        <span className="ui-empty-area-mark">
          <Icon name="download" size={36} />
        </span>
        <span className="ui-empty-area-title">{title}</span>
        <span className="ui-empty-area-hint">{hint}</span>
      </Stack>
    </button>
  );
}
