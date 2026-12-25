// A line of text to type or paste into. Read-only, it shows what was typed.

import { useEffect, useId, useRef } from "react";
import "./base.css";
import "./text-field.css";

interface TextFieldProps {
  /** The accessible name. */
  label: string;
  /** Shows the label above the field too. */
  captioned?: boolean;
  value: string;
  placeholder?: string;
  /** Left out: the field is read-only. */
  onChange?: (value: string) => void;
  /** The Enter key. */
  onEnter?: () => void;
  /** Has the keyboard from the start, also in a dialog. */
  focused?: boolean;
}

export function TextField({ label, captioned, value, placeholder, onChange, onEnter, focused }: TextFieldProps) {
  const input = useRef<HTMLInputElement>(null);
  const id = useId();
  // After the dialog around it has opened and taken the keyboard.
  useEffect(() => {
    if (focused) input.current?.focus();
  }, [focused]);

  const field = (
    <input
      ref={input}
      id={id}
      type="text"
      className="ui-text-field"
      aria-label={label}
      value={value}
      placeholder={placeholder}
      readOnly={!onChange}
      spellCheck={false}
      autoComplete="off"
      onChange={(event) => onChange?.(event.target.value)}
      onKeyDown={(event) => {
        if (event.key === "Enter" && !event.nativeEvent.isComposing) onEnter?.();
      }}
    />
  );
  if (!captioned) return field;
  return (
    <div className="ui-text-field-captioned">
      <label htmlFor={id}>{label}</label>
      {field}
    </div>
  );
}
