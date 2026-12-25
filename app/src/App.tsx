import { useState } from "react";
import { AppHeader } from "./components/app-header.tsx";
import { Details } from "./components/details.tsx";
import { FilterCards } from "./components/filter-cards.tsx";
import { JobList } from "./components/job-list.tsx";
import { WorkerStopped } from "./components/worker-stopped.tsx";
import { EmptyArea } from "./design/empty-area.tsx";
import { Notice } from "./design/notice.tsx";
import { chosenJob, type Filter, inFilter } from "./job-view.ts";
import type { SpeedHistory } from "./speed-history.ts";
import { useQueue } from "./use-queue.ts";
import "./components/app.css";

export default function App({ speedsBefore }: { speedsBefore?: SpeedHistory }) {
  const { queue, speeds, error, starting, startAgain } = useQueue(speedsBefore);
  const [filter, setFilter] = useState<Filter>("all");
  const [chosenId, setChosenId] = useState<string>();

  const shown = queue?.jobs.filter((job) => inFilter(job, filter)) ?? [];
  // Kept in state, so that the first row stays chosen when the order changes.
  const job = chosenJob(shown, chosenId);
  if (queue && job?.id !== chosenId) setChosenId(job?.id);

  return (
    <main className="app">
      <AppHeader vpn={queue?.vpn ?? undefined} />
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
            title="Paste a link or drop a file"
            hint="Files are checked before they reach your Downloads folder."
          />
        ) : (
          <div className="app-body">
            <JobList jobs={shown} chosenId={job?.id} onPick={setChosenId} />
            {job && (
              <Details
                key={job.id}
                job={job}
                speeds={speeds.get(job.id)?.map((sample) => sample.bytesPerSecond) ?? []}
              />
            )}
          </div>
        ))}
    </main>
  );
}
