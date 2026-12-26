// Things that are pressed or set, in dialogs and lists.

import { Stepper, Switch } from "@ngtongsheng/design-system";
import { FilterCard } from "../design/filter-card.tsx";
import { JOB_TONES, TONE_ICON } from "../design/job-tone.ts";
import { SettingRow } from "../design/setting-row.tsx";
import { uploadRules, uploadText } from "../settings-values.ts";
import { State, States } from "./state.tsx";

const press = () => {};

export function SettingRowStates() {
  const label = "Open magnet links and .torrent files";
  return (
    <States ground="surface">
      {[true, false].flatMap((on) =>
        [false, true].map((disabled) => (
          <State key={`${on} ${disabled}`} name={`${on ? "on" : "off"}${disabled ? ", disabled" : ""}`} width={348}>
            <SettingRow label={label}>
              <Switch label={label} on={on} disabled={disabled} onFlip={press} />
            </SettingRow>
          </State>
        )),
      )}
      {[
        { name: "stepper", value: 100 },
        { name: "stepper, longest that fits", value: 100_000 },
        { name: "stepper, disabled", value: 100, disabled: true },
      ].map(({ name, value, disabled }) => (
        <State key={name} name={name} width={348}>
          <SettingRow label="Downloads at once" fixed>
            <Stepper
              label={name}
              text={uploadText(value)}
              {...uploadRules(16, value)}
              onSend={press}
              disabled={disabled}
            />
          </SettingRow>
        </State>
      ))}
    </States>
  );
}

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
