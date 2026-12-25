// The headings: the app's name, a job's name over its details, and a section inside a card.

import "./base.css";
import "./heading.css";

const TAGS = { page: "h1", title: "h2", section: "h3" } as const;

interface HeadingProps {
  level: keyof typeof TAGS;
  /** May be a stranger's name: it wraps, also inside a word. */
  children: string;
}

export function Heading({ level, children }: HeadingProps) {
  const Tag = TAGS[level];
  return <Tag className={`ui-heading ui-heading-${level}`}>{children}</Tag>;
}
