// Things that are pressed or set, and the errors they end in.

import { Switch } from "@ngtongsheng/design-system";
import { DialogError } from "../design/dialog-error.tsx";
import { FilterCard } from "../design/filter-card.tsx";
import { JOB_TONES, TONE_ICON } from "../design/job-tone.ts";
import { SettingRow } from "../design/setting-row.tsx";
import { Stepper } from "../design/stepper.tsx";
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
    </States>
  );
}

export function DialogErrorStates() {
  return (
    <States ground="surface">
      <State name="a sentence" width={348}>
        <DialogError>The worker did not answer.</DialogError>
      </State>
      <State name="a long path" width={348}>
        <DialogError>{`Cannot read C:/Downloads/${"Unbroken_name_from_a_stranger.".repeat(3)}torrent`}</DialogError>
      </State>
    </States>
  );
}

export function StepperStates() {
  return (
    <States ground="surface">
      {[
        { name: "number", value: "3" },
        { name: "with a unit", value: "100 KB/s" },
        { name: "longest", value: "4294967295 KB/s" },
        { name: "invalid", value: "15 KB/s", invalid: true },
        { name: "disabled", value: "", disabled: true },
      ].map(({ name, value, invalid, disabled }) => (
        <State key={name} name={name} width={348}>
          <Stepper
            label="Upload limit"
            value={value}
            invalid={invalid}
            disabled={disabled}
            onChange={press}
            onStep={press}
          />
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
