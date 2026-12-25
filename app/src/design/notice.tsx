// A sentence about a job: plain, in a box under a title when something holds it up, or on coral as a warning.

import { Card } from "./card.tsx";
import { classNames } from "./class-names.ts";
import "./base.css";
import "./notice.css";

interface NoticeProps {
  title?: string;
  /**
   * Without a title, `soft` is for what goes on as it should and `held` a warning on the held colour. With a title,
   * `done`, `held` and `plain` make a result box in that colour, for a ground that is not a job's card.
   */
  tone?: "soft" | "held" | "done" | "plain";
  children: string;
}

export function Notice({ title, tone, children }: NoticeProps) {
  if (title === undefined) {
    return <p className={classNames("ui-notice", tone && `ui-notice-${tone}`)}>{children}</p>;
  }
  const content = (
    <>
      <strong className="ui-notice-title">{title}</strong>
      <p className="ui-notice">{children}</p>
    </>
  );
  if (tone === undefined || tone === "soft") return <Card tone="wash">{content}</Card>;
  return <div className={`ui-notice-box ui-notice-box-${tone}`}>{content}</div>;
}
