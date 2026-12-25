// A number of a setting between a minus and a plus button, typed in place.

import { Button } from "@ngtongsheng/design-system";
import { SettingRow } from "./setting-row.tsx";
import "./base.css";
import "./stepper.css";

interface StepperProps {
  label: string;
  /** The text of the field, with its unit. */
  value: string;
  /** Marks a text that is no allowed number. */
  invalid?: boolean;
  disabled?: boolean;
  onChange: (value: string) => void;
  /** One step, by a button or an arrow key. */
  onStep: (direction: 1 | -1) => void;
  /** The field lost the keyboard. */
  onLeave?: () => void;
}

export function Stepper({ label, value, invalid, disabled, onChange, onStep, onLeave }: StepperProps) {
  const button = (direction: 1 | -1) => (
    <Button
      iconOnly
      size="small"
      tone="quiet"
      icon={direction === 1 ? "plus" : "minus"}
      label={`${label} ${direction === 1 ? "up" : "down"}`}
      disabled={disabled}
      onClick={() => onStep(direction)}
    />
  );

  return (
    <SettingRow label={label}>
      {button(-1)}
      <input
        type="text"
        inputMode="numeric"
        className="ui-stepper-value"
        aria-label={label}
        aria-invalid={invalid}
        value={value}
        disabled={disabled}
        autoComplete="off"
        onChange={(event) => onChange(event.target.value)}
        onFocus={(event) => event.target.select()}
        onBlur={onLeave}
        onKeyDown={(event) => {
          if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
          event.preventDefault();
          onStep(event.key === "ArrowUp" ? 1 : -1);
        }}
      />
      {button(1)}
    </SettingRow>
  );
}
