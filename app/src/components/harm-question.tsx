// A question before something that cannot be taken back. The safe button has the keyboard, and a command that fails
// says why in the dialog.

import { type ReactNode, useLayoutEffect, useRef, useState } from "react";
import { problemText } from "../api.ts";
import { Button } from "../design/button.tsx";
import { Dialog } from "../design/dialog.tsx";
import { Notice } from "../design/notice.tsx";

interface HarmQuestionProps {
  title: string;
  /** The words of the safe button. */
  keep: string;
  /** The words of the button that does it. */
  label: string;
  disabled?: boolean;
  /** Closes the dialog itself when it succeeds. */
  onConfirm: () => Promise<void>;
  onClose: () => void;
  children: ReactNode;
}

export function HarmQuestion({ title, keep, label, disabled, onConfirm, onClose, children }: HarmQuestionProps) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const safe = useRef<HTMLButtonElement>(null);
  // After the dialog's own effect, which runs first and takes the keyboard.
  useLayoutEffect(() => safe.current?.focus(), []);

  const confirm = async () => {
    setBusy(true);
    setError(undefined);
    try {
      await onConfirm();
    } catch (reason) {
      setError(problemText(reason));
    }
    setBusy(false);
  };

  return (
    <Dialog
      title={title}
      size="narrow"
      onClose={onClose}
      locked={busy}
      actions={
        <>
          <Button ref={safe} tone="black" onClick={onClose} disabled={busy}>
            {keep}
          </Button>
          <Button tone="danger" onClick={confirm} disabled={busy || disabled}>
            {label}
          </Button>
        </>
      }
    >
      {children}
      {error && (
        <div role="alert">
          <Notice tone="plain">{error}</Notice>
        </div>
      )}
    </Dialog>
  );
}
