// Where the list is when there is nothing in it.

import { Card } from "./card.tsx";
import { Icon } from "./icon.tsx";
import "./base.css";
import "./empty-area.css";

interface EmptyAreaProps {
  title: string;
  hint: string;
}

export function EmptyArea({ title, hint }: EmptyAreaProps) {
  return (
    <Card tone="surface" className="ui-empty-area">
      <span className="ui-empty-area-mark">
        <Icon name="download" size={36} />
      </span>
      <h2>{title}</h2>
      <p>{hint}</p>
    </Card>
  );
}
