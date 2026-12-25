// No background worker answers and none could be started: a dialog, and once that is closed, a bar. It is mounted while
// that lasts, so the next time starts with the dialog again.

import { Button, Dialog } from "@ngtongsheng/design-system";
import { useState } from "react";
import { Notice } from "../design/notice.tsx";
import { NoticeBar } from "../design/notice-bar.tsx";

interface WorkerStoppedProps {
  /** A start is being tried. */
  starting: boolean;
  onStart: () => void;
}

export function WorkerStopped({ starting, onStart }: WorkerStoppedProps) {
  const [closed, setClosed] = useState(false);
  const close = () => setClosed(true);

  if (closed) {
    return (
      <div role="alert">
        <NoticeBar
          icon="pause"
          title="The background worker stopped."
          text="Downloads are on hold."
          label="Start again"
          onClick={onStart}
          disabled={starting}
        />
      </div>
    );
  }
  return (
    <Dialog
      title="The background worker stopped"
      onClose={close}
      answers={
        <>
          <Button tone="quiet" label="Close" onClick={close} />
          <Button label="Start again" onClick={onStart} disabled={starting} />
        </>
      }
    >
      <Notice tone="plain">Downloads are on hold. Your queue and data are safe.</Notice>
    </Dialog>
  );
}
