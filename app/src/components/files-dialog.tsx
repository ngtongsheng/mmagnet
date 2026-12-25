// The choice of files, for a torrent that is about to be added and for a job.

import { useState } from "react";
import { type Offer, problemText } from "../api.ts";
import { Button } from "../design/button.tsx";
import { Dialog } from "../design/dialog.tsx";
import { Notice } from "../design/notice.tsx";
import { TickRow } from "../design/tick-row.tsx";
import {
  ALL_ROW_OVER,
  allTicked,
  choiceSummary,
  flip,
  flipAll,
  pickedFiles,
  startTicks,
  totalSize,
} from "../file-choice.ts";
import { formatSize } from "../job-view.ts";

interface FilesDialogProps {
  offer: Offer;
  /** A job's present choice. Left out for a new torrent, which starts with its allowlisted files. */
  picked?: number[];
  /** The words of the main button. */
  label: (count: number) => string;
  /** A rejection stays in the dialog, with the ticks as they are. */
  onConfirm: (files: number[]) => Promise<void>;
  onClose: () => void;
}

export function FilesDialog({ offer, picked, label, onConfirm, onClose }: FilesDialogProps) {
  const { files } = offer;
  const [ticked, setTicked] = useState(() => startTicks(files, picked));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const chosen = pickedFiles(files, ticked);

  const confirm = async () => {
    setBusy(true);
    setError(undefined);
    try {
      await onConfirm(chosen);
    } catch (reason) {
      setError(problemText(reason));
    }
    setBusy(false);
  };

  return (
    <Dialog
      title={offer.name}
      size="xlarge"
      onClose={onClose}
      note={choiceSummary(files, ticked, offer.freeBytes)}
      actions={
        <>
          <Button tone="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button tone="black" onClick={confirm} disabled={busy || chosen.length === 0}>
            {label(chosen.length)}
          </Button>
        </>
      }
    >
      <div>
        {files.length > ALL_ROW_OVER && (
          <TickRow
            name="All files"
            size={formatSize(totalSize(files))}
            on={allTicked(files, ticked)}
            onFlip={() => setTicked(flipAll(files, ticked))}
          />
        )}
        {files.map((file) => (
          <TickRow
            key={file.index}
            name={file.name}
            badge={file.allowlisted ? undefined : "Will be held"}
            size={formatSize(file.size)}
            on={ticked.has(file.index)}
            onFlip={() => setTicked(flip(ticked, file.index))}
          />
        ))}
      </div>
      {error && (
        <div role="alert">
          <Notice>{error}</Notice>
        </div>
      )}
    </Dialog>
  );
}
