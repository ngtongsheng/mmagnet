// One of the cards over the list: how many jobs, of which state, and the filter that shows them.

import { classNames } from "./class-names.ts";
import { Icon, type IconName } from "./icon.tsx";
import type { JobTone } from "./job-tone.ts";
import "./base.css";
import "./job-tone.css";
import "./filter-card.css";

interface FilterCardProps {
  label: string;
  count: number;
  /** `idle` is white: the card for all jobs. */
  tone: JobTone;
  icon: IconName;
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
      <span className="ui-filter-card-count">{count}</span>
      <span className="ui-filter-card-label">{label}</span>
      <Icon name={icon} size={20} />
    </button>
  );
}
