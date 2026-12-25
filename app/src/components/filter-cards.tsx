// The cards over the list: one per filter, one of them on. The counts are over all jobs.

import type { IconSlot } from "@ngtongsheng/design-system";
import type { Job } from "../api.ts";
import { FilterCard } from "../design/filter-card.tsx";
import { type JobTone, TONE_ICON } from "../design/job-tone.ts";
import { countJobs, type Filter } from "../job-view.ts";
import "./filter-cards.css";

const CARDS: { filter: Filter; label: string; tone: JobTone; icon: IconSlot }[] = [
  { filter: "all", label: "All", tone: "idle", icon: "list" },
  { filter: "downloading", label: "Downloading", tone: "downloading", icon: TONE_ICON.downloading },
  { filter: "checking", label: "Checking", tone: "checking", icon: TONE_ICON.checking },
  { filter: "held", label: "Held", tone: "held", icon: TONE_ICON.held },
  { filter: "done", label: "In Downloads", tone: "done", icon: TONE_ICON.done },
];

interface FilterCardsProps {
  jobs: Job[];
  filter: Filter;
  onPick: (filter: Filter) => void;
}

export function FilterCards({ jobs, filter, onPick }: FilterCardsProps) {
  return (
    <nav className="filter-cards">
      {CARDS.map((card) => (
        <FilterCard
          key={card.filter}
          label={card.label}
          count={countJobs(jobs, card.filter)}
          tone={card.tone}
          icon={card.icon}
          on={card.filter === filter}
          onPick={() => onPick(card.filter)}
        />
      ))}
    </nav>
  );
}
