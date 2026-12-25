// A web download before it is added: the link, its one file, and the SHA-256 to compare if the site gives one.

import { useState } from "react";
import { addWeb, problemText, type WebPreview } from "../api.ts";
import { Button } from "../design/button.tsx";
import { Dialog } from "../design/dialog.tsx";
import { Notice } from "../design/notice.tsx";
import { TextField } from "../design/text-field.tsx";
import { TickRow } from "../design/tick-row.tsx";
import { formatSize } from "../job-view.ts";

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
      size="large"
      onClose={onClose}
      note="Same checks as a torrent"
      actions={
        <>
          <Button tone="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button tone="black" onClick={download} disabled={!ticked || busy}>
            Download
          </Button>
        </>
      }
    >
      <TextField label="Link" value={link} />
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
        onChange={setSha256}
        onEnter={download}
      />
      {error && (
        <div role="alert">
          <Notice tone="plain">{error}</Notice>
        </div>
      )}
    </Dialog>
  );
}
