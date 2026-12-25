// One of the cards over the list: how many jobs, of which state, and the filter that shows them.

import { type IconSlot, Stack } from "@ngtongsheng/design-system";
import { classNames } from "./class-names.ts";
import { drawn } from "./icon.tsx";
import type { JobTone } from "./job-tone.ts";
import "./base.css";
import "./job-tone.css";
import "./filter-card.css";

interface FilterCardProps {
  label: string;
  count: number;
  /** `idle` is white: the card for all jobs. */
  tone: JobTone;
  icon: IconSlot;
  /** The list shows these jobs. */
  on: boolean;
  onPick: () => void;
}

export function FilterCard({ label, count, tone, icon, on, onPick }: FilterCardProps) {
  return (
    <button
      type="button"
      className={classNames("ui-filter-card", `ui-tone-${tone}`, count === 0 && "ui-filter-card-none")}
      aria-pressed={on}
      onClick={onPick}
    >
      <Stack as="span" direction="row" gap={8} align="center">
        <span className="ui-filter-card-count">{count}</span>
        <span className="ui-filter-card-label">{label}</span>
        {drawn(icon)}
      </Stack>
    </button>
  );
}
