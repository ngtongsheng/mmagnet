// A web download before it is added: the link, its one file, and the SHA-256 to compare if the site gives one.

import { Button, Dialog, TextField } from "@ngtongsheng/design-system";
import { useState } from "react";
import { addWeb, problemText, type WebPreview } from "../api.ts";
import { DialogError } from "../design/dialog-error.tsx";
import { TickRow } from "../design/tick-row.tsx";
import { formatSize } from "../job-view.ts";
import { onEnter } from "../on-enter.ts";

interface WebDialogProps {
  /** Only shown: the Rust side keeps the link that is downloaded. */
  link: string;
  found: WebPreview;
  onAdded: (id: string) => void;
  onClose: () => void;
}

export function WebDialog({ link, found, onAdded, onClose }: WebDialogProps) {
  const [ticked, setTicked] = useState(true);
  const [sha256, setSha256] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();

  const download = async () => {
    if (!ticked || busy) return;
    setBusy(true);
    setError(undefined);
    try {
      onAdded(await addWeb(found.token, sha256));
    } catch (reason) {
      setError(problemText(reason));
    }
    setBusy(false);
  };

  return (
    <Dialog
      title="Web download"
      size="wide"
      onClose={onClose}
      hint="Same checks as a torrent"
      answers={
        <>
          <Button tone="quiet" label="Cancel" onClick={onClose} />
          <Button label="Download" onClick={download} disabled={!ticked || busy} />
        </>
      }
    >
      <TextField label="Link" value={link} readOnly spellCheck={false} autoComplete="off" />
      <div>
        <TickRow
          name={found.name}
          badge={found.allowlisted ? undefined : "Will be held"}
          text={formatSize(found.size)}
          on={ticked}
          onFlip={() => setTicked(!ticked)}
        />
      </div>
      <TextField
        label="SHA-256, if the site gives one"
        captioned
        value={sha256}
        placeholder="Optional"
        spellCheck={false}
        autoComplete="off"
        onChange={(event) => setSha256(event.target.value)}
        onKeyDown={onEnter(download)}
      />
      {error && <DialogError>{error}</DialogError>}
    </Dialog>
  );
}
