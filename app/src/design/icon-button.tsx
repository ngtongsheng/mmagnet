// A button that is only an icon: the header's round ones and the window's square ones.

import type { ComponentProps } from "react";
import { classNames } from "./class-names.ts";
import { Icon, type IconName } from "./icon.tsx";
import "./base.css";
import "./icon-button.css";

interface IconButtonProps extends ComponentProps<"button"> {
  icon: IconName;
  /** The accessible name, also shown on hover. */
  label: string;
  /** `small` is for the window's own buttons. */
  size?: "small";
}

export function IconButton({ icon, label, size, className, ...button }: IconButtonProps) {
  return (
    <button
      type="button"
      title={label}
      {...button}
      className={classNames("ui-icon-button", size && `ui-icon-button-${size}`, className)}
      aria-label={label}
    >
      <Icon name={icon} size={size === "small" ? 16 : 18} />
    </button>
  );
}
