// The choice of files, for a torrent that is about to be added and for a job.

import { useEffect, useState } from "react";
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
  junkLabel,
  pickedFiles,
  startTicks,
  totalSize,
} from "../file-choice.ts";
import { formatSize } from "../job-view.ts";

/** How long a guarded dialog is on screen before its main button works. */
const GUARD_MS = 1000;

interface FilesDialogProps {
  offer: Offer;
  /** A job's present choice. Left out for a new torrent. */
  picked?: number[];
  /** The words of the main button. */
  label: (count: number) => string;
  /** The dialog came by a click outside the app, so a key or click may still be meant for another window. */
  guarded?: boolean;
  /** A rejection stays in the dialog, with the ticks as they are. */
  onConfirm: (files: number[]) => Promise<void>;
  onClose: () => void;
}

export function FilesDialog({ offer, picked, label, guarded = false, onConfirm, onClose }: FilesDialogProps) {
  const { files } = offer;
  const [ticked, setTicked] = useState(() => startTicks(files, picked));
  const [busy, setBusy] = useState(false);
  const [waiting, setWaiting] = useState(guarded);
  useEffect(() => {
    const timer = setTimeout(() => setWaiting(false), GUARD_MS);
    return () => clearTimeout(timer);
  }, []);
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
      size="wide"
      onClose={onClose}
      note={choiceSummary(files, ticked, offer.freeBytes)}
      actions={
        <>
          <Button tone="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button tone="black" onClick={confirm} disabled={busy || waiting || chosen.length === 0}>
            {label(chosen.length)}
          </Button>
        </>
      }
    >
      <div>
        {files.length > ALL_ROW_OVER && (
          <TickRow
            name="All files"
            text={formatSize(totalSize(files))}
            on={allTicked(files, ticked)}
            onFlip={() => setTicked(flipAll(files, ticked))}
          />
        )}
        {files.map((file) => (
          <TickRow
            key={file.index}
            name={file.name}
            badge={file.allowlisted ? undefined : "Will be held"}
            note={file.junk && junkLabel(file.junk)}
            text={formatSize(file.size)}
            on={ticked.has(file.index)}
            onFlip={() => setTicked(flip(ticked, file.index))}
          />
        ))}
      </div>
      {error && (
        <div role="alert">
          <Notice tone="plain">{error}</Notice>
        </div>
      )}
    </Dialog>
  );
}
