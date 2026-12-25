// A dialog covers the page while it is open, so each state has a button that opens it.

import { useState } from "react";
import { Button } from "../design/button.tsx";
import { Dialog } from "../design/dialog.tsx";
import { Notice } from "../design/notice.tsx";
import { State, States } from "./state.tsx";

const STATES = [
  { name: "small", size: "small" },
  { name: "medium", size: "medium" },
  { name: "large", size: "large" },
  { name: "xlarge", size: "xlarge" },
  { name: "locked: Escape does nothing", size: "small", locked: true },
  { name: "with a note", size: "xlarge", note: "691 MB of 696 MB, 412 GB free" },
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
              <Button tone="red" onClick={close}>
                Release
              </Button>
            </>
          }
        >
          <Notice>It moves to Downloads, marked as from the web.</Notice>
        </Dialog>
      )}
    </States>
  );
}
