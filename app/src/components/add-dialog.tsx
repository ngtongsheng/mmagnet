// Add: a magnet link or a .torrent file, the wait for its file list, and then the choice of files. Closing it drops
// whatever answer is still to come.

import { useEffect, useState } from "react";
import { ageText } from "../age-text.ts";
import {
  addJob,
  type Choice,
  listSuggestions,
  openPreview,
  type Preview,
  problemText,
  type Suggestion,
} from "../api.ts";
import { Button } from "../design/button.tsx";
import { Dialog } from "../design/dialog.tsx";
import { Heading } from "../design/heading.tsx";
import { Notice } from "../design/notice.tsx";
import { PickRow } from "../design/pick-row.tsx";
import { ProgressBar } from "../design/progress-bar.tsx";
import { TextField } from "../design/text-field.tsx";
import { downloadLabel } from "../file-choice.ts";
import { FilesDialog } from "./files-dialog.tsx";
import "./add-dialog.css";

/** Only a magnet link's list takes a while: peers have to send it. */
const MAGNET = /^[\s"]*magnet:/;

interface AddDialogProps {
  onClose: () => void;
  onAdded: (id: string) => void;
}

export function AddDialog({ onClose, onAdded }: AddDialogProps) {
  const [typed, setTyped] = useState("");
  const [suggestions, setSuggestions] = useState<Suggestion[]>([]);
  const [chosen, setChosen] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [waitingSince, setWaitingSince] = useState<number>();
  const [preview, setPreview] = useState<Preview>();
  const [error, setError] = useState<string>();

  useEffect(() => {
    listSuggestions().then(setSuggestions, (reason) => setError(problemText(reason)));
  }, []);

  // The field, else the chosen suggestion.
  const chosenName = chosen ?? suggestions[0]?.name;
  const next: Choice | undefined = typed.trim()
    ? { typed }
    : chosenName === undefined
      ? undefined
      : { suggestion: chosenName };

  const open = async (choice: Choice) => {
    setBusy(true);
    setError(undefined);
    if ("typed" in choice && MAGNET.test(choice.typed)) setWaitingSince(Date.now());
    try {
      // Null: the file dialog was closed.
      const answer = await openPreview(choice);
      if (answer) setPreview(answer);
    } catch (reason) {
      setError(problemText(reason));
    }
    setBusy(false);
    setWaitingSince(undefined);
  };

  if (preview) {
    return (
      <FilesDialog
        offer={preview}
        label={downloadLabel}
        onConfirm={async (files) => onAdded(await addJob(preview.token, files))}
        onClose={onClose}
      />
    );
  }
  if (waitingSince !== undefined) return <Loading typed={typed} since={waitingSince} onClose={onClose} />;

  const submit = () => {
    if (next && !busy) open(next);
  };

  return (
    <Dialog
      title="Add"
      size="large"
      onClose={onClose}
      actions={
        <>
          <Button tone="quiet" onClick={() => open({ browse: null })} disabled={busy}>
            Browse
          </Button>
          <Button tone="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button tone="black" onClick={submit} disabled={!next || busy}>
            Next
          </Button>
        </>
      }
    >
      <TextField
        label="Magnet link or path of a .torrent file"
        value={typed}
        placeholder="Paste a magnet link or the path of a .torrent file"
        onChange={setTyped}
        onEnter={submit}
        focused
      />
      {suggestions.length > 0 && (
        <div className="add-suggestions">
          <Heading level="section">In your Downloads folder</Heading>
          {suggestions.map(({ name, age }) => (
            <PickRow
              key={name}
              icon="download"
              name={name}
              text={ageText(age)}
              selected={name === chosenName}
              onPick={() => setChosen(name)}
            />
          ))}
        </div>
      )}
      {error && (
        <div role="alert">
          <Notice>{error}</Notice>
        </div>
      )}
    </Dialog>
  );
}

function Loading({ typed, since, onClose }: { typed: string; since: number; onClose: () => void }) {
  const [now, setNow] = useState(since);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(timer);
  }, []);
  const seconds = Math.floor((now - since) / 1000);

  return (
    <Dialog
      title="Getting the file list"
      size="large"
      onClose={onClose}
      actions={
        <Button tone="black" onClick={onClose}>
          Cancel
        </Button>
      }
    >
      <TextField label="Magnet link" value={typed} />
      <ProgressBar label="Waiting for the file list" tone="downloading" />
      <Notice tone="soft">
        {`Asking peers for the list, ${seconds} ${seconds === 1 ? "second" : "seconds"} so far. Nothing is downloaded yet.`}
      </Notice>
    </Dialog>
  );
}
