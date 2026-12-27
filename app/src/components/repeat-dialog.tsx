// Shown instead of the choice of files, for a torrent whose job is in the list already. The dialog keeps the keyboard, so
// a stray key after a click outside the app answers nothing.

import { Button, Dialog, Paragraph } from "@ngtongsheng/design-system";
import type { RepeatPreview } from "../api.ts";

interface RepeatDialogProps {
  found: RepeatPreview;
  onAgain: () => void;
  onShow: () => void;
  onClose: () => void;
}

export function RepeatDialog({ found, onAgain, onShow, onClose }: RepeatDialogProps) {
  const { name, unfinished, held } = found;

  return (
    <Dialog
      title={unfinished || held ? "This is already in the list" : "You already downloaded this"}
      onClose={onClose}
      answers={
        <>
          <Button tone="quiet" label="Cancel" onClick={onClose} />
          {!unfinished && <Button tone="quiet" label="Download again" onClick={onAgain} />}
          <Button label="Show it" onClick={onShow} />
        </>
      }
    >
      <Paragraph>{name}</Paragraph>
    </Dialog>
  );
}
