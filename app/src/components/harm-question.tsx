// A question before something that cannot be taken back. The safe button has the keyboard, and a command that fails
// says why in the dialog.

import { Button, Dialog } from "@ngtongsheng/design-system";
import { type ReactNode, useLayoutEffect, useRef, useState } from "react";
import { problemText } from "../api.ts";
import { DialogError } from "../design/dialog-error.tsx";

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
      answers={
        <>
          <Button ref={safe} tone="quiet" label={keep} onClick={onClose} disabled={busy} />
          <Button tone="danger" label={label} onClick={confirm} disabled={busy || disabled} />
        </>
      }
    >
      {children}
      {error && <DialogError>{error}</DialogError>}
    </Dialog>
  );
}
