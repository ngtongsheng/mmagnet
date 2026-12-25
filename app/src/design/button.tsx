// A button with text.

import type { ComponentProps } from "react";
import { classNames } from "./class-names.ts";
import "./base.css";
import "./button.css";

interface ButtonProps extends ComponentProps<"button"> {
  /**
   * `black` is the main action of its card, `white` any other one on a card (see-through on a coloured one), `quiet`
   * is grey, for the other choice beside a black one on white, and `danger` carries out what may do harm.
   */
  tone: "black" | "white" | "quiet" | "danger";
}

export function Button({ tone, className, ...button }: ButtonProps) {
  return <button type="button" {...button} className={classNames("ui-button", `ui-button-${tone}`, className)} />;
}
