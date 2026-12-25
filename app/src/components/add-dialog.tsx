// Add: a magnet link or a .torrent file, the wait for its file list, and then the choice of files. A click outside the app
// starts at the wait, or here with the reason if it was refused. Closing it drops whatever answer is still to come.

import { useEffect, useRef, useState } from "react";
import { ageText } from "../age-text.ts";
import {
  addJob,
  type Choice,
  type Click,
  listSuggestions,
  openPreview,
  type Preview,
  problemText,
  type Suggestion,
  type WebPreview,
} from "../api.ts";
import { Button } from "../design/button.tsx";
import { Dialog } from "../design/dialog.tsx";
import { Heading } from "../design/heading.tsx";
import { Notice } from "../design/notice.tsx";
import { PickRow } from "../design/pick-row.tsx";
import { ProgressBar } from "../design/progress-bar.tsx";
import { TextField } from "../design/text-field.tsx";
import { downloadLabel } from "../file-choice.ts";
import { usePaste } from "../use-paste.ts";
import { webLink } from "../web-link.ts";
import { FilesDialog } from "./files-dialog.tsx";
import { WebDialog } from "./web-dialog.tsx";
import "./add-dialog.css";

/** A magnet link or an info hash. Only their lists take a while: peers have to send them. */
const MAGNET = /^[\s"]*(magnet:|([0-9a-f]{40}|[a-z2-7]{32})[\s"]*$)/i;
/** A link, which the worker asks for. */
const LINK = /^[\s"]*https:\/\//i;

interface AddDialogProps {
  clicked?: Click;
  /** The web link that was pasted, if the click is one. */
  link?: string;
  onClose: () => void;
  onAdded: (id: string) => void;
  /** Ctrl+V outside the field. */
  onPasted: (click: Click, link?: string) => void;
}

export function AddDialog({ clicked, link, onClose, onAdded, onPasted }: AddDialogProps) {
  const [typed, setTyped] = useState("");
  const [suggestions, setSuggestions] = useState<Suggestion[]>([]);
  const [chosen, setChosen] = useState<string>();
  const [busy, setBusy] = useState(false);
  const opensClick = clicked !== undefined && clicked.refused === null;
  const [waitingSince, setWaitingSince] = useState(() => (opensClick ? Date.now() : undefined));
  const [preview, setPreview] = useState<Preview | WebPreview>();
  const [error, setError] = useState(clicked?.refused ?? undefined);
  // The web link that is asked for now. The field may hold another text than the pasted link.
  const [web, setWeb] = useState(opensClick ? link : undefined);

  useEffect(() => {
    listSuggestions().then(setSuggestions, (reason) => setError((before) => before ?? problemText(reason)));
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
    setWeb("typed" in choice ? webLink(choice.typed) : "clicked" in choice ? link : undefined);
    if ("typed" in choice && (MAGNET.test(choice.typed) || LINK.test(choice.typed))) setWaitingSince(Date.now());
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

  usePaste(!preview && waitingSince === undefined, onPasted);

  // The strict mode runs effects twice, and only the newest file list can be added.
  const started = useRef(false);
  useEffect(() => {
    if (!opensClick || started.current) return;
    started.current = true;
    open({ clicked: clicked.number });
  });

  if (preview && "kind" in preview) {
    return <WebDialog link={web ?? ""} found={preview} onAdded={onAdded} onClose={onClose} />;
  }
  if (preview) {
    return (
      <FilesDialog
        offer={preview}
        label={downloadLabel}
        guarded={clicked?.deliberate === false}
        onConfirm={async (files) => onAdded(await addJob(preview.token, files))}
        onClose={onClose}
      />
    );
  }
  if (waitingSince !== undefined) {
    return (
      <Loading
        typed={typed}
        web={web}
        magnet={typed !== "" || clicked?.magnet === true}
        since={waitingSince}
        onClose={onClose}
      />
    );
  }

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
        label="Magnet link, web link or path of a .torrent file"
        value={typed}
        placeholder="Paste a link, or drop a file anywhere"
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
          <Notice tone="plain">{error}</Notice>
        </div>
      )}
    </Dialog>
  );
}

interface LoadingProps {
  /** Empty for a click: the page does not know what was clicked. */
  typed: string;
  web: string | undefined;
  magnet: boolean;
  since: number;
  onClose: () => void;
}

function Loading({ typed, web, magnet, since, onClose }: LoadingProps) {
  const [now, setNow] = useState(since);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(timer);
  }, []);
  const seconds = Math.floor((now - since) / 1000);
  const link = LINK.test(typed);

  return (
    <Dialog
      title={web ? "Web download" : "Getting the file list"}
      size="large"
      onClose={onClose}
      actions={
        <Button tone="black" onClick={onClose}>
          Cancel
        </Button>
      }
    >
      {(web || typed) && <TextField label={web || link ? "Link" : "Magnet link"} value={web ?? typed} />}
      <ProgressBar label={web ? "Waiting for the site" : "Waiting for the file list"} tone="downloading" />
      <Notice tone="soft">
        {web
          ? "Asking the site for the name and size. Nothing is downloaded yet."
          : link
            ? "Fetching the .torrent file. Nothing is downloaded yet."
            : magnet
              ? `Asking peers for the list, ${seconds} ${seconds === 1 ? "second" : "seconds"} so far. Nothing is downloaded yet.`
              : "Reading the .torrent file. Nothing is downloaded yet."}
      </Notice>
    </Dialog>
  );
}
