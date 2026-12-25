// A running download in little room: its name, the time left and the bar.

import { ProgressBar, Stack } from "@ngtongsheng/design-system";
import "./base.css";
import "./transfer-row.css";

interface TransferRowProps {
  /** May be a stranger's: a long one ends in an ellipsis. */
  name: string;
  /** The time left, or why there is none. */
  time: string;
  /** 0 to 1. Left out: it is not known how long this takes. */
  progress?: number;
}

export function TransferRow({ name, time, progress }: TransferRowProps) {
  return (
    <Stack gap={8} className="ui-transfer-row">
      <Stack direction="row" gap={8}>
        <span className="ui-transfer-row-name" title={name}>
          {name}
        </span>
        <span className="ui-transfer-row-time">{time}</span>
      </Stack>
      <ProgressBar label={name} value={progress} />
    </Stack>
  );
}
