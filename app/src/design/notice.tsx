// A sentence about a job: plain, in a box under a title when something holds it up, or on coral as a warning.

import { Card } from "./card.tsx";
import { classNames } from "./class-names.ts";
import "./base.css";
import "./notice.css";

interface NoticeProps {
  title?: string;
  /** `soft` is for what goes on as it should, `held` a warning on the held colour, without a title. */
  tone?: "soft" | "held";
  children: string;
}

export function Notice({ title, tone, children }: NoticeProps) {
  const sentence = <p className={classNames("ui-notice", tone && `ui-notice-${tone}`)}>{children}</p>;
  if (title === undefined) return sentence;
  return (
    <Card tone="wash">
      <strong className="ui-notice-title">{title}</strong>
      {sentence}
    </Card>
  );
}
