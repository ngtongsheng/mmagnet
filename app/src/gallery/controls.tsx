// Things that are pressed or set, in dialogs and lists.

import { FilterCard } from "../design/filter-card.tsx";
import { JOB_TONES, TONE_ICON } from "../design/job-tone.ts";
import { State, States } from "./state.tsx";

const press = () => {};

const LABELS = { downloading: "Downloading", checking: "Checking", held: "Held", done: "In Downloads", idle: "All" };

export function FilterCardStates() {
  return (
    <>
      {[
        { name: "off", count: 3, on: false },
        { name: "on", count: 3, on: true },
        { name: "none", count: 0, on: false },
        { name: "on, none", count: 0, on: true },
      ].map(({ name, count, on }) => (
        <States key={name}>
          {JOB_TONES.map((tone) => (
            <State key={tone} name={`${tone}, ${name}`} width={232}>
              <FilterCard
                label={LABELS[tone]}
                count={count}
                tone={tone}
                icon={tone === "idle" ? "list" : TONE_ICON[tone]}
                on={on}
                onPick={press}
              />
            </State>
          ))}
        </States>
      ))}
    </>
  );
}
