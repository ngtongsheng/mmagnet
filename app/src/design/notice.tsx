// A sentence about a job: plain, or in a box under a title when something holds it up.

import { Card } from "./card.tsx";
import { classNames } from "./class-names.ts";
import "./base.css";
import "./notice.css";

interface NoticeProps {
  title?: string;
  /** `soft` is for what goes on as it should. */
  tone?: "soft";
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
