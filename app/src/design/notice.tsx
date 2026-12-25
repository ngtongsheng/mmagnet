// A sentence about a job: plain, or in a box under a title when something holds it up.

import { Card } from "./card.tsx";
import "./base.css";
import "./notice.css";

type NoticeProps = { children: string } & (
  | {
      title?: undefined;
      /** `soft` is for what goes on as it should. */
      tone: "plain" | "soft";
    }
  | {
      title: string;
      /** A box on a coloured card. */
      tone: "group";
    }
);

export function Notice({ title, tone, children }: NoticeProps) {
  if (title === undefined) {
    return <p className={`ui-notice ui-notice-${tone}`}>{children}</p>;
  }
  return (
    <Card tone={tone}>
      <strong className="ui-notice-title">{title}</strong>
      <p className="ui-notice">{children}</p>
    </Card>
  );
}
