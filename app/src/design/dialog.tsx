// A modal window over a scrim, on the native dialog: the rest of the app is inert while it is open, and whatever had
// the keyboard gets it back. Mount it to open it.

import { type ReactNode, useLayoutEffect, useRef } from "react";
import { classNames } from "./class-names.ts";
import { Heading } from "./heading.tsx";
import "./base.css";
import "./dialog.css";

interface DialogProps {
  title: string;
  /** Left out: the normal width. */
  size?: "narrow" | "large" | "wide" | undefined;
  /** Escape. */
  onClose: () => void;
  /** While something goes on that closing would not stop: Escape does nothing. */
  locked?: boolean;
  children: ReactNode;
  /** A few words at the left of the buttons, such as a sum. */
  note?: string;
  /** The buttons of the bottom row, the main one last. */
  actions: ReactNode;
}

export function Dialog({ title, size, onClose, locked, children, note, actions }: DialogProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  useLayoutEffect(() => {
    const element = dialog.current;
    element?.showModal();
    // Not on a button: a ring there would be the first thing seen.
    element?.focus();
    // Closing while still in the page is what hands the keyboard back.
    return () => element?.close();
  }, []);

  return (
    <dialog
      ref={dialog}
      className={classNames("ui-dialog", size && `ui-dialog-${size}`)}
      aria-label={title}
      tabIndex={-1}
      // Without it a second Escape closes the dialog whatever `onCancel` says.
      closedby={locked ? "none" : "closerequest"}
      onCancel={(event) => {
        event.preventDefault();
        if (!locked) onClose();
      }}
      // The browser may close it anyway on a second Escape with nothing in between.
      onClose={(event) => {
        if (!event.currentTarget.open) onClose();
      }}
    >
      <Heading level="title">{title}</Heading>
      <div className="ui-dialog-body">{children}</div>
      <div className="ui-dialog-actions">
        {note && <span className="ui-dialog-note">{note}</span>}
        {actions}
      </div>
    </dialog>
  );
}
