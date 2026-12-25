// A sentence about a job: plain, or in a box under a title when something holds it up.

import { Card } from "./card.tsx";
import "./base.css";
import "./notice.css";

interface NoticeProps {
  title?: string;
  children: string;
}

export function Notice({ title, children }: NoticeProps) {
  const sentence = <p className="ui-notice">{children}</p>;
  if (title === undefined) return sentence;
  return (
    <Card tone="wash">
      <strong className="ui-notice-title">{title}</strong>
      {sentence}
    </Card>
  );
}
