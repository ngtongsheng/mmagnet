// Several torrents in one list, added with one button. Their file lists arrive one by one. A click on a name opens the
// choice of files of that torrent, and Cancel and Save come back here.

import { Button, Dialog, Message, Paragraph } from "@ngtongsheng/design-system";
import { useEffect, useState } from "react";
import { addSeveral, listEntry, problemText, type SeveralPreview } from "../api.ts";
import { ReviewRow } from "../design/review-row.tsx";
import { listSeveral } from "../list-several.ts";
import {
  afterAdding,
  chooseFiles,
  downloadButton,
  leftOutLine,
  listRow,
  picks,
  reviewSummary,
  reviewTitle,
  startRows,
  tickRow,
  viewRows,
} from "../review.ts";
import { FilesDialog } from "./files-dialog.tsx";

interface ReviewDialogProps {
  found: SeveralPreview;
  /** All went well; the id of the first new job. */
  onAdded: (id: string) => void;
  onClose: () => void;
}

export function ReviewDialog({ found, onAdded, onClose }: ReviewDialogProps) {
  const [rows, setRows] = useState(() => startRows(found.entries));
  const [choosing, setChoosing] = useState<number>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();

  useEffect(
    () =>
      listSeveral(
        found.entries.map(({ entry }) => entry),
        (entry) => listEntry(found.token, entry),
        (entry, listed) => setRows((now) => listRow(now, entry, listed)),
      ),
    [found],
  );

  const views = viewRows(rows);
  const button = downloadButton(rows);

  const add = async () => {
    setBusy(true);
    setError(undefined);
    try {
      const added = await addSeveral(found.token, picks(rows));
      const after = afterAdding(rows, added);
      if (after.done && after.first !== undefined) return onAdded(after.first);
      setRows((now) => afterAdding(now, added).rows);
    } catch (reason) {
      setError(problemText(reason));
    }
    setBusy(false);
  };

  const choice = views.find(({ entry }) => entry === choosing)?.choice;
  if (choosing !== undefined && choice) {
    return (
      <FilesDialog
        offer={choice.offer}
        picked={choice.picked}
        label={() => "Save"}
        onConfirm={async (files) => {
          setRows((now) => chooseFiles(now, choosing, files));
          setChoosing(undefined);
        }}
        onClose={() => setChoosing(undefined)}
      />
    );
  }

  return (
    <Dialog
      title={reviewTitle(rows.length)}
      size="wide"
      onClose={onClose}
      closesOutside={false}
      hint={reviewSummary(rows)}
      answers={
        <>
          <Button tone="quiet" label="Cancel" onClick={onClose} />
          <Button label={button.label} onClick={add} disabled={busy || button.off} />
        </>
      }
    >
      <div>
        {views.map((row) => (
          <ReviewRow
            key={row.entry}
            name={row.name}
            note={row.note}
            size={row.size}
            on={row.ticked}
            locked={row.locked}
            onFlip={() => setRows((now) => tickRow(now, row.entry, !row.ticked))}
            onOpen={row.choice && (() => setChoosing(row.entry))}
          />
        ))}
      </div>
      {found.leftOut > 0 && <Paragraph tone="soft">{leftOutLine(found.leftOut)}</Paragraph>}
      {error && <Message tone="failed" lines={[error]} />}
    </Dialog>
  );
}
