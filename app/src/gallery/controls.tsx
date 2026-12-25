// Things that are pressed, and the icons on them.

import { Button } from "../design/button.tsx";
import { Card } from "../design/card.tsx";
import { FilterCard } from "../design/filter-card.tsx";
import { ICON_NAMES, Icon } from "../design/icon.tsx";
import { IconButton } from "../design/icon-button.tsx";
import { JOB_TONES, TONE_ICON } from "../design/job-tone.ts";
import { Stepper } from "../design/stepper.tsx";
import { Switch } from "../design/switch.tsx";
import { State, States } from "./state.tsx";

const press = () => {};

export function IconStates() {
  return (
    <States ground="surface">
      {ICON_NAMES.map((name) => (
        <State key={name} name={name}>
          <Icon name={name} size={24} />
        </State>
      ))}
    </States>
  );
}

function Buttons() {
  return (
    <div className="gallery-row">
      <Button tone="black">Pause</Button>
      <Button tone="white">Files</Button>
      <Button tone="quiet">Close</Button>
      <Button tone="danger">Release</Button>
      <Button tone="black" disabled>
        Delete file
      </Button>
      <Button tone="white" disabled>
        Delete
      </Button>
      <Button tone="quiet" disabled>
        Close
      </Button>
      <Button tone="danger" disabled>
        Release
      </Button>
    </div>
  );
}

export function ButtonStates() {
  return (
    <>
      <States>
        <State name="on the page">
          <Buttons />
        </State>
      </States>
      <States ground="surface">
        <State name="on the white card">
          <Buttons />
        </State>
      </States>
      <States>
        {JOB_TONES.map((tone) => (
          <State key={tone} name={tone}>
            <Card tone={tone}>
              <Buttons />
            </Card>
          </State>
        ))}
      </States>
    </>
  );
}

export function SwitchStates() {
  return (
    <States ground="surface">
      {[true, false].flatMap((on) =>
        [false, true].map((disabled) => (
          <State key={`${on} ${disabled}`} name={`${on ? "on" : "off"}${disabled ? ", disabled" : ""}`} width={510}>
            <Switch label="Open magnet links and .torrent files" on={on} disabled={disabled} onFlip={press} />
          </State>
        )),
      )}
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
        <State key={name} name={name} width={510}>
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

export function IconButtonStates() {
  return (
    <States>
      <State name="header">
        <div className="gallery-row">
          <IconButton icon="shield" label="VPN lock" />
          <IconButton icon="settings" label="Settings" />
          <IconButton icon="settings" label="Settings, disabled" disabled />
        </div>
      </State>
      <State name="window, small">
        <div className="gallery-row">
          <IconButton icon="minimise" label="Minimise" size="small" />
          <IconButton icon="maximise" label="Maximise" size="small" />
          <IconButton icon="close" label="Close" size="small" />
          <IconButton icon="close" label="Close, disabled" size="small" disabled />
        </div>
      </State>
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
