import { useState } from "react";
import { type JobChoice, selectFiles } from "./api.ts";
import { AddDialog } from "./components/add-dialog.tsx";
import { AppHeader } from "./components/app-header.tsx";
import { Details } from "./components/details.tsx";
import { FilesDialog } from "./components/files-dialog.tsx";
import { FilterCards } from "./components/filter-cards.tsx";
import { JobList } from "./components/job-list.tsx";
import { WorkerStopped } from "./components/worker-stopped.tsx";
import { EmptyArea } from "./design/empty-area.tsx";
import { Notice } from "./design/notice.tsx";
import { chosenJob, type Filter, inFilter } from "./job-view.ts";
import type { SpeedHistory } from "./speed-history.ts";
import { useQueue } from "./use-queue.ts";
import "./components/app.css";

/** The dialog of a choice that is open over the window. */
type Open = { kind: "add" } | { kind: "files"; id: string; choice: JobChoice };

export default function App({ speedsBefore }: { speedsBefore?: SpeedHistory }) {
  const { queue, speeds, error, starting, startAgain } = useQueue(speedsBefore);
  const [filter, setFilter] = useState<Filter>("all");
  const [chosenId, setChosenId] = useState<string>();

  const [open, setOpen] = useState<Open>();
  // A job that was just added, until the queue lists it.
  const [added, setAdded] = useState<string>();
  const close = () => setOpen(undefined);
  const add = () => setOpen({ kind: "add" });

  const shown = queue?.jobs.filter((job) => inFilter(job, filter)) ?? [];
  // Kept in state, so that the first row stays chosen when the order changes.
  const job = chosenJob(shown, chosenId);
  if (added !== undefined && queue?.jobs.some(({ id }) => id === added)) {
    setAdded(undefined);
    setFilter("all");
    setChosenId(added);
  } else if (queue && job?.id !== chosenId) {
    setChosenId(job?.id);
  }

  return (
    <main className="app">
      <AppHeader vpn={queue?.vpn ?? undefined} onAdd={queue ? add : undefined} />
      {error?.kind === "other" && (
        <div role="alert">
          <Notice>{error.message}</Notice>
        </div>
      )}
      {queue && <FilterCards jobs={queue.jobs} filter={filter} onPick={setFilter} />}
      {error?.kind === "worker" && <WorkerStopped starting={starting} onStart={startAgain} />}
      {queue &&
        (queue.jobs.length === 0 ? (
          <EmptyArea
            label="Add a download"
            title="Paste a magnet link or the path of a .torrent file"
            hint="Files are checked before they reach your Downloads folder."
            onPick={add}
          />
        ) : (
          <div className="app-body">
            <JobList jobs={shown} chosenId={job?.id} onPick={setChosenId} />
            {job && (
              <Details
                key={job.id}
                job={job}
                speeds={speeds.get(job.id)?.map((sample) => sample.bytesPerSecond) ?? []}
                onFiles={(id, choice) => setOpen({ kind: "files", id, choice })}
              />
            )}
          </div>
        ))}
      {open?.kind === "add" && (
        <AddDialog
          onClose={close}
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
    </main>
  );
}
