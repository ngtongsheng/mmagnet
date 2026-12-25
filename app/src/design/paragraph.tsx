// Sentences that wrap.

import "./base.css";
import "./paragraph.css";

interface ParagraphProps {
  /** `soft` is for what goes on as it should. */
  tone: "plain" | "soft";
  /** May hold text from a stranger: it breaks anywhere. */
  children: string;
}

export function Paragraph({ tone, children }: ParagraphProps) {
  return <p className={`ui-paragraph ui-paragraph-${tone}`}>{children}</p>;
}
