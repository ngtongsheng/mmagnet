// No background worker answers and none could be started: a dialog, and once that is closed, a bar. It is mounted while
// that lasts, so the next time starts with the dialog again.

import { useState } from "react";
import { Button } from "../design/button.tsx";
import { Dialog } from "../design/dialog.tsx";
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
      size="narrow"
      onClose={close}
      actions={
        <>
          <Button tone="quiet" onClick={close}>
            Close
          </Button>
          <Button tone="black" onClick={onStart} disabled={starting}>
            Start again
          </Button>
        </>
      }
    >
      <Notice tone="plain">Downloads are on hold. Your queue and data are safe.</Notice>
    </Dialog>
  );
}
