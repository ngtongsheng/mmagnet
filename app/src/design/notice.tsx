// A sentence about a job: plain, in a box under a title when something holds it up, or on coral as a warning.

import { Card } from "./card.tsx";
import "./base.css";
import "./notice.css";

type NoticeProps = { children: string } & (
  | {
      title?: undefined;
      /** `soft` is for what goes on as it should; `warning` and `error` are on the held colour. */
      tone: "plain" | "soft" | "warning" | "error";
    }
  | {
      title: string;
      /**
       * `group` is a box on a coloured card. `done`, `warning` and `plain` make a result box in that colour, for a
       * ground that is not a job's card.
       */
      tone: "group" | "plain" | "warning" | "done";
    }
);

export function Notice({ title, tone, children }: NoticeProps) {
  if (title === undefined) {
    return <p className={`ui-notice ui-notice-${tone}`}>{children}</p>;
  }
  const content = (
    <>
      <strong className="ui-notice-title">{title}</strong>
      <p className="ui-notice">{children}</p>
    </>
  );
  if (tone === "group") return <Card tone="group">{content}</Card>;
  return <div className={`ui-notice-box ui-notice-box-${tone}`}>{content}</div>;
}
