// The checks a file passes before it leaves quarantine, each with its mark and a word.

import { Icon } from "@ngtongsheng/design-system";
import { Card } from "./card.tsx";
import "./base.css";
import "./checkpoint.css";

export interface CheckpointStep {
  name: string;
  state: "open" | "running" | "passed" | "failed";
  /** "Passed", "Scanning", "Not allowed". An open step has none. */
  word?: string;
}

interface CheckpointProps {
  steps: CheckpointStep[];
}

const MARKS = { open: null, running: null, passed: "tick", failed: "close" } as const;

export function Checkpoint({ steps }: CheckpointProps) {
  return (
    <Card tone="group" className="ui-checkpoint">
      <ul>
        {steps.map(({ name, state, word }) => {
          const mark = MARKS[state];
          return (
            <li key={name} className={`ui-checkpoint-${state}`}>
              <span className="ui-checkpoint-mark">{mark && <Icon name={mark} size={14} />}</span>
              <span>{name}</span>
              <span>{word}</span>
            </li>
          );
        })}
      </ul>
    </Card>
  );
}
