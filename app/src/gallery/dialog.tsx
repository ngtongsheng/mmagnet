// A dialog covers the page while it is open, so each state has a button that opens it.

import { useState } from "react";
import { Button } from "../design/button.tsx";
import { Dialog } from "../design/dialog.tsx";
import { Notice } from "../design/notice.tsx";
import { State, States } from "./state.tsx";

const STATES = [
  { name: "narrow", size: "narrow" },
  { name: "normal", size: undefined },
  { name: "large", size: "large" },
  { name: "wide", size: "wide" },
  { name: "locked: Escape does nothing", size: "narrow", locked: true },
  { name: "with a note", size: "wide", note: "691 MB of 696 MB, 412 GB free" },
] as const;

export function DialogStates() {
  const [open, setOpen] = useState<(typeof STATES)[number]>();
  const close = () => setOpen(undefined);
  return (
    <States>
      {STATES.map((state) => (
        <State key={state.name} name={state.name}>
          <Button tone="black" onClick={() => setOpen(state)}>
            Open
          </Button>
        </State>
      ))}
      {open && (
        <Dialog
          title="Release bbb-codec-setup.exe?"
          size={open.size}
          onClose={close}
          locked={"locked" in open}
          note={"note" in open ? open.note : undefined}
          actions={
            <>
              <Button tone="black" onClick={close}>
                Keep held
              </Button>
              <Button tone="danger" onClick={close}>
                Release
              </Button>
            </>
          }
        >
          <Notice tone="plain">It moves to Downloads, marked as from the web.</Notice>
        </Dialog>
      )}
    </States>
  );
}
