// Add: a magnet link or a .torrent file, the wait for its file list, and then the choice of files, or the question about a
// repeat. Several torrents go to the review. A click outside the app starts at the wait, or here with the reason if it was refused. Closing it drops whatever
// answer is still to come.

import { Button, Dialog, Heading, Message, Paragraph, ProgressBar, Stack, TextField } from "@ngtongsheng/design-system";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ageText } from "../age-text.ts";
import {
  type AnyPreview,
  addJob,
  type Choice,
  type Click,
  listSuggestions,
  openPreview,
  pasteText,
  problemText,
  type Suggestion,
} from "../api.ts";
import { TickRow } from "../design/tick-row.tsx";
import { downloadLabel } from "../file-choice.ts";
import { onEnter } from "../on-enter.ts";
import { usePaste } from "../use-paste.ts";
import { webLink } from "../web-link.ts";
import { FilesDialog } from "./files-dialog.tsx";
import { RepeatDialog } from "./repeat-dialog.tsx";
import { ReviewDialog } from "./review-dialog.tsx";
import { WebDialog } from "./web-dialog.tsx";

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
  // Missing until the user ticks or unticks one: the newest is ticked at first.
  const [ticks, setTicks] = useState<ReadonlySet<string>>();
  const [busy, setBusy] = useState(false);
  const opensClick = clicked !== undefined && clicked.refused === null;
  const [waitingSince, setWaitingSince] = useState(() => (opensClick ? Date.now() : undefined));
  const [preview, setPreview] = useState<AnyPreview>();
  const [error, setError] = useState(clicked?.refused ?? undefined);
  // The web link that is asked for now. The field may hold another text than the pasted link.
  const [web, setWeb] = useState(opensClick ? link : undefined);

  useEffect(() => {
    listSuggestions().then(setSuggestions, (reason) => setError((before) => before ?? problemText(reason)));
  }, []);

  // The field, else the ticked suggestions.
  const ticked = suggestions
    .filter(({ name }, index) => (ticks ? ticks.has(name) : index === 0))
    .map(({ name }) => name);
  const [only] = ticked;
  const next: Choice | undefined = typed.trim()
    ? { typed }
    : ticked.length > 1
      ? { suggestions: ticked }
      : only === undefined
        ? undefined
        : { suggestion: only };
  const flipTick = (name: string) =>
    setTicks(new Set(ticked.includes(name) ? ticked.filter((one) => one !== name) : [...ticked, name]));

  // The field keeps one line, so several lines go the way of a paste outside it.
  const pasteLines = (text: string) =>
    pasteText(text).then(
      (click) => click && onPasted(click),
      (reason) => setError(problemText(reason)),
    );

  // What was asked for last: the wait after "Download again" is about the same torrent.
  const asked = useRef<Choice>(undefined);

  const open = async (choice: Choice) => {
    if (!("again" in choice)) asked.current = choice;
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

  const typedAsked = asked.current && "typed" in asked.current ? asked.current.typed : "";
  if (preview && "kind" in preview && preview.kind === "repeat") {
    return (
      <RepeatDialog
        found={preview}
        onAgain={() => {
          setPreview(undefined);
          setWaitingSince(Date.now());
          open({ again: preview.token });
        }}
        onShow={() => onAdded(preview.id)}
        onClose={onClose}
      />
    );
  }
  if (preview && "kind" in preview && preview.kind === "several") {
    return <ReviewDialog key={preview.token} found={preview} onAdded={onAdded} onClose={onClose} />;
  }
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
        typed={MAGNET.test(typedAsked) || LINK.test(typedAsked) ? typedAsked : ""}
        web={web}
        magnet={MAGNET.test(typedAsked) || clicked?.magnet === true}
        since={waitingSince}
        onClose={onClose}
      />
    );
  }

  return (
    <AddForm
      typed={typed}
      onType={setTyped}
      suggestions={suggestions}
      ticked={ticked}
      onTick={flipTick}
      onPasteLines={pasteLines}
      busy={busy}
      error={error}
      onBrowse={() => open({ browse: null })}
      onNext={next && !busy ? () => open(next) : undefined}
      onClose={onClose}
    />
  );
}

interface AddFormProps {
  typed: string;
  onType: (typed: string) => void;
  suggestions: Suggestion[];
  ticked: string[];
  onTick: (name: string) => void;
  /** More than one line pasted into the field. */
  onPasteLines: (text: string) => void;
  busy: boolean;
  error: string | undefined;
  onBrowse: () => void;
  /** Missing while there is nothing to go on with. */
  onNext: (() => void) | undefined;
  onClose: () => void;
}

/** Its own component, so that the focus moves to the link each time this dialog opens. */
function AddForm(props: AddFormProps) {
  const { typed, onType, suggestions, ticked, onTick, onPasteLines, busy, error, onBrowse, onNext, onClose } = props;
  const field = useRef<HTMLInputElement>(null);
  // After the dialog's own effect, which runs first and takes the focus.
  useLayoutEffect(() => field.current?.focus(), []);

  return (
    <Dialog
      title="Add"
      size="wide"
      onClose={onClose}
      closesOutside={false}
      answers={
        <>
          <Button tone="quiet" label="Cancel" onClick={onClose} />
          <Button tone="quiet" label="Browse" onClick={onBrowse} disabled={busy} />
          <Button label="Next" onClick={onNext} disabled={!onNext} />
        </>
      }
    >
      <TextField
        ref={field}
        label="Magnet link, web link or path of a .torrent file"
        value={typed}
        placeholder="Paste links"
        spellCheck={false}
        autoComplete="off"
        onChange={(event) => onType(event.target.value)}
        onKeyDown={onEnter(() => onNext?.())}
        onPaste={(event) => {
          const text = event.clipboardData.getData("text/plain");
          if (text.split("\n").filter((line) => line.trim()).length < 2) return;
          event.preventDefault();
          onPasteLines(text);
        }}
      />
      {suggestions.length > 0 && (
        <Stack gap={8}>
          <Heading level={3} size="body">
            In your Downloads folder
          </Heading>
          <div>
            {suggestions.map(({ name, age }) => (
              <TickRow
                key={name}
                name={name}
                text={ageText(age)}
                on={ticked.includes(name)}
                onFlip={() => onTick(name)}
              />
            ))}
          </div>
        </Stack>
      )}
      {error && <Message tone="failed" lines={[error]} />}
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
      size="wide"
      onClose={onClose}
      closesOutside={false}
      answers={<Button tone="quiet" label="Cancel" onClick={onClose} />}
    >
      {(web || typed) && (
        <TextField
          label={web || link ? "Link" : "Magnet link"}
          value={web ?? typed}
          readOnly
          spellCheck={false}
          autoComplete="off"
        />
      )}
      <ProgressBar label={web ? "Waiting for the site" : "Waiting for the file list"} />
      <Paragraph tone="soft">
        {web
          ? "Asking the site for the name and size. Nothing is downloaded yet."
          : link
            ? "Fetching the .torrent file. Nothing is downloaded yet."
            : magnet
              ? `Asking peers for the list, ${seconds} ${seconds === 1 ? "second" : "seconds"} so far. Nothing is downloaded yet.`
              : "Reading the .torrent file. Nothing is downloaded yet."}
      </Paragraph>
    </Dialog>
  );
}
