// A box that stacks its content.

import type { ReactNode } from "react";
import { classNames } from "./class-names.ts";
import type { JobTone } from "./job-tone.ts";
import "./base.css";
import "./job-tone.css";
import "./card.css";

interface CardProps {
  /**
   * `surface` is the white card on the page, `group` a see-through box on a coloured card, `divided` a part of a
   * coloured card under a line, and a job tone is the coloured card of one job.
   */
  tone: "surface" | "group" | "divided" | JobTone;
  /** For the screen's layout only. */
  className?: string;
  children?: ReactNode;
}

export function Card({ tone, className, children }: CardProps) {
  const own = tone === "surface" || tone === "group" || tone === "divided";
  const Box = tone === "group" || tone === "divided" ? "div" : "section";
  const look = own ? `ui-card-${tone}` : `ui-card-job ui-tone-${tone}`;
  return <Box className={classNames("ui-card", look, className)}>{children}</Box>;
}
