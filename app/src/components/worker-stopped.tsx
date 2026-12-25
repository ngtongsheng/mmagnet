// No background worker answers and none could be started: a dialog, and once that is closed, a bar. It is mounted while
// that lasts, so the next time starts with the dialog again.

import { Button, Dialog, Notice } from "@ngtongsheng/design-system";
import { useState } from "react";
import { Paragraph } from "../design/paragraph.tsx";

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
      <Notice tone="failed" text="The background worker stopped. Downloads are on hold.">
        <Button size="small" tone="white" label="Start again" onClick={onStart} disabled={starting} />
      </Notice>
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
      <Paragraph tone="plain">Downloads are on hold. Your queue and data are safe.</Paragraph>
    </Dialog>
  );
}
