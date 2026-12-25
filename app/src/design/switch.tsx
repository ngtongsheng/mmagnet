// A setting that is on or off: the row's words at the left, the switch at the right.

import "./base.css";
import "./switch.css";

interface SwitchProps {
  label: string;
  on: boolean;
  onFlip: () => void;
  disabled?: boolean;
}

export function Switch({ label, on, onFlip, disabled }: SwitchProps) {
  return (
    <div className="ui-switch">
      <span className="ui-switch-label">{label}</span>
      <button
        type="button"
        role="switch"
        className="ui-switch-track"
        aria-label={label}
        aria-checked={on}
        disabled={disabled}
        onClick={onFlip}
      >
        <span className="ui-switch-knob" />
      </button>
    </div>
  );
}
