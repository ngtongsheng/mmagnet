// The checks a file passes before it leaves quarantine, each with its mark and a word.

import { Block, Icon, Stack } from "@ngtongsheng/design-system";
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
    <Block>
      <Stack as="ul" gap={8} className="ui-checkpoint">
        {steps.map(({ name, state, word }) => {
          const mark = MARKS[state];
          return (
            <li key={name} className={`ui-checkpoint-${state}`}>
              <Stack as="span" direction="row" gap={8} align="center">
                <span className="ui-checkpoint-mark">{mark && <Icon name={mark} size={14} />}</span>
                <span className="ui-checkpoint-name">{name}</span>
                <span>{word}</span>
              </Stack>
            </li>
          );
        })}
      </Stack>
    </Block>
  );
}
