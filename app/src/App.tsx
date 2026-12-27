import {
  AppShell,
  Button,
  Card,
  EmptyArea,
  Message,
  Paragraph,
  Stack,
  type WindowActions,
} from "@ngtongsheng/design-system";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import mark from "../src-tauri/icons/icon.svg";
import {
  type Click,
  type Drag,
  followClicks,
  followDrag,
  type Job,
  type JobChoice,
  problemText,
  runJobCommand,
  selectFiles,
} from "./api.ts";
import { AddDialog } from "./components/add-dialog.tsx";
import { AppHeader } from "./components/app-header.tsx";
import { DeleteDialog } from "./components/delete-dialog.tsx";
import { type Deletable, DeleteFileDialog } from "./components/delete-file-dialog.tsx";
import { DeleteSeveralDialog } from "./components/delete-several-dialog.tsx";
import { Details } from "./components/details.tsx";
import { DetailsSeveral } from "./components/details-several.tsx";
import { FilesDialog } from "./components/files-dialog.tsx";
import { FilterCards } from "./components/filter-cards.tsx";
import { JobList } from "./components/job-list.tsx";
import { type Releasable, ReleaseDialog } from "./components/release-dialog.tsx";
import { SettingsDialog } from "./components/settings-dialog.tsx";
import { VpnBar } from "./components/vpn-bar.tsx";
import { VpnDialog } from "./components/vpn-dialog.tsx";
import { WorkerStopped } from "./components/worker-stopped.tsx";
import { DropArea } from "./design/drop-area.tsx";
import { offersOpenFolder } from "./details-view.ts";
import { type Filter, inFilter, shownJob } from "./job-view.ts";
import { clickRow, collapse, keep, NOTHING, only, selectAll } from "./selection.ts";
import type { SpeedHistory } from "./speed-history.ts";
import { usePaste } from "./use-paste.ts";
import { useQueue } from "./use-queue.ts";
import { useSelectionKeys } from "./use-selection-keys.ts";
import { useWindowShown } from "./use-window-shown.ts";
import "./components/app.css";

const windowActions: WindowActions = {
  minimise: () => getCurrentWindow().minimize(),
  maximise: () => getCurrentWindow().toggleMaximize(),
  close: () => getCurrentWindow().close(),
};

/** The dialog of a choice or question that is open over the window. */
type Open =
  | { kind: "add" }
  | { kind: "clicked"; click: Click; link?: string }
  | { kind: "files"; id: string; choice: JobChoice }
  | { kind: "delete"; job: Job }
  | { kind: "delete-several"; ids: string[] }
  | { kind: "release"; file: Releasable }
  | { kind: "delete-file"; file: Deletable }
  | { kind: "vpn" }
  | { kind: "settings" };

/** The Add dialog, or none: what a paste or a drop may replace. */
const takesAdd = (open: Open | undefined) => !open || open.kind === "add" || open.kind === "clicked";

export default function App({ speedsBefore }: { speedsBefore?: SpeedHistory }) {
  const { queue, speeds, error, starting, startAgain } = useQueue(speedsBefore);
  const shown = useWindowShown(queue);
  const [filter, setFilter] = useState<Filter>("all");
  const [selection, setSelection] = useState(NOTHING);

  const [open, setOpen] = useState<Open>();
  // A job that was just added, until the queue lists it.
  const [added, setAdded] = useState<string>();
  // Only this dialog: its command may end after a click has put another one in its place.
  const close = () => setOpen((now) => (now === open ? undefined : now));
  // The job of a clicked notification, until there is a queue to look in.
  const [toShow, setToShow] = useState<string>();
  useEffect(
    () =>
      followClicks(
        // A drop while a question is open does nothing.
        (click) => setOpen((now) => (click.deliberate && !takesAdd(now) ? now : { kind: "clicked", click })),
        setToShow,
      ),
    [],
  );
  const [drag, setDrag] = useState<Drag | null>(null);
  useEffect(() => followDrag(setDrag), []);
  const pasted = (click: Click, link?: string) => setOpen({ kind: "clicked", click, link });
  // In the Add dialog, it listens itself.
  usePaste(!open && queue !== undefined && error?.kind !== "worker", pasted);
  const add = () => setOpen({ kind: "add" });
  const openVpn = () => setOpen({ kind: "vpn" });
  // What the last delete left alone.
  const [problems, setProblems] = useState<string[]>([]);

  // Why the folder of a double-clicked job did not open.
  const [openProblem, setOpenProblem] = useState<string>();
  const openFolder = async (job: Job) => {
    if (!offersOpenFolder(job)) return;
    setOpenProblem(undefined);
    try {
      await runJobCommand("open_folder", job.id);
    } catch (reason) {
      setOpenProblem(problemText(reason));
    }
  };

  const listed = queue?.jobs.filter((job) => inFilter(job, filter)) ?? [];
  const order = listed.map(({ id }) => id);
  const selected = listed.filter(({ id }) => selection.ids.includes(id));
  const job = selected.length === 1 ? selected[0] : undefined;
  const askDelete = () => {
    if (job) setOpen({ kind: "delete", job });
    else if (selected.length > 1) setOpen({ kind: "delete-several", ids: selected.map(({ id }) => id) });
  };
  useSelectionKeys(
    () => setSelection((now) => selectAll(now, order)),
    () => setSelection(collapse),
    askDelete,
  );
  // Kept in state, so that the first row stays selected when the order changes.
  const kept = queue ? keep(selection, order) : selection;
  if (added !== undefined && queue?.jobs.some(({ id }) => id === added)) {
    setAdded(undefined);
    setFilter("all");
    setSelection(only(added));
  } else if (queue && toShow !== undefined) {
    setToShow(undefined);
    const found = shownJob(queue.jobs, toShow);
    if (found) {
      setFilter(found.filter);
      setSelection(only(found.chosenId));
    }
  } else if (kept !== selection) {
    setSelection(kept);
  }

  return (
    <AppShell
      name="Magnet"
      logo={<img src={mark} width={32} height={32} alt="" />}
      windowActions={windowActions}
      tools={
        <AppHeader
          vpn={queue?.vpn ?? undefined}
          onVpn={queue ? openVpn : undefined}
          onSettings={queue ? () => setOpen({ kind: "settings" }) : undefined}
          onAdd={queue ? add : undefined}
        />
      }
    >
      <Stack gap={16} className="app">
        {error?.kind === "other" && (
          <div role="alert">
            <Paragraph>{error.message}</Paragraph>
          </div>
        )}
        {queue && <FilterCards jobs={queue.jobs} filter={filter} onPick={setFilter} />}
        {problems.length > 0 && (
          <Message tone="failed" title="Deleted, but not everything." lines={problems}>
            <Button size="small" tone="white" label="Close" onClick={() => setProblems([])} />
          </Message>
        )}
        {openProblem !== undefined && (
          <Message tone="failed" lines={[openProblem]}>
            <Button size="small" tone="white" label="Close" onClick={() => setOpenProblem(undefined)} />
          </Message>
        )}
        {queue?.vpn?.state === "held" && <VpnBar vpn={queue.vpn} onPick={openVpn} />}
        {error?.kind === "worker" && <WorkerStopped starting={starting} onStart={startAgain} />}
        {queue &&
          (queue.jobs.length === 0 ? (
            <Card className="app-empty">
              <EmptyArea
                icon="download"
                label="Add a download"
                title="Paste a link or drop a file"
                hint="Files are checked before they reach your Downloads folder."
                onClick={add}
              />
            </Card>
          ) : (
            <Stack direction="row" gap={16} className="app-body">
              <JobList
                jobs={listed}
                selectedIds={selection.ids}
                onPick={(id, keys) => setSelection((now) => clickRow(now, id, keys, order))}
                onOpen={openFolder}
              />
              {selected.length > 1 && <DetailsSeveral jobs={selected} onDelete={askDelete} />}
              {job && (
                <Details
                  key={job.id}
                  job={job}
                  speeds={speeds.get(job.id) ?? []}
                  shown={shown}
                  onFiles={(id, choice) => setOpen({ kind: "files", id, choice })}
                  onDelete={(job) => setOpen({ kind: "delete", job })}
                  onRelease={(file) => setOpen({ kind: "release", file })}
                  onDeleteFile={(file) => setOpen({ kind: "delete-file", file })}
                />
              )}
            </Stack>
          ))}
        {(open?.kind === "add" || open?.kind === "clicked") && (
          <AddDialog
            // A new click starts a new dialog.
            key={open.kind === "clicked" ? open.click.number : "add"}
            clicked={open.kind === "clicked" ? open.click : undefined}
            link={open.kind === "clicked" ? open.link : undefined}
            onClose={close}
            onPasted={pasted}
            onAdded={(id) => {
              setAdded(id);
              close();
            }}
          />
        )}
        {open?.kind === "files" && (
          <FilesDialog
            offer={open.choice}
            picked={open.choice.picked}
            label={() => "Save"}
            onConfirm={async (files) => {
              await selectFiles(open.id, files);
              close();
            }}
            onClose={close}
          />
        )}
        {open?.kind === "delete" && (
          <DeleteDialog
            // As it is now; the dialog stays if the queue drops it before the answer is here.
            job={queue?.jobs.find(({ id }) => id === open.job.id) ?? open.job}
            onDeleted={(left) => {
              setProblems(left);
              close();
            }}
            onClose={close}
          />
        )}
        {open?.kind === "delete-several" && (
          <DeleteSeveralDialog
            ids={open.ids}
            jobs={queue?.jobs ?? []}
            onDeleted={(left) => {
              setProblems(left);
              close();
            }}
            onClose={close}
          />
        )}
        {open?.kind === "release" && <ReleaseDialog file={open.file} onClose={close} />}
        {open?.kind === "delete-file" && <DeleteFileDialog file={open.file} onClose={close} />}
        {open?.kind === "vpn" && <VpnDialog onClose={close} />}
        {open?.kind === "settings" && <SettingsDialog onClose={close} />}
        {drag && takesAdd(open) && (
          <DropArea
            title={drag.file === null && !drag.several ? "Drop one .torrent file" : "Drop to choose files"}
            name={drag.several ? `${drag.several} .torrent files` : drag.file}
          />
        )}
      </Stack>
    </AppShell>
  );
}
