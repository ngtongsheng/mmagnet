// Whether to delete the selected jobs, and what of the user's files goes with them.

import { Paragraph } from "@ngtongsheng/design-system";
import { useEffect, useRef, useState } from "react";
import { type AlsoRemove, deleteJob, type Job } from "../api.ts";
import { deleteSeveral, severalQuestion } from "../delete-several.ts";
import { TickRow } from "../design/tick-row.tsx";
import type { RemoveBox } from "../details-view.ts";
import { HarmQuestion } from "./harm-question.tsx";

interface DeleteSeveralDialogProps {
  /** The jobs that were selected when the question was asked. */
  ids: string[];
  /** The queue as it is now. */
  jobs: Job[];
  /** The deleting has ended; `problems` names what is left. */
  onDeleted: (problems: string[]) => void;
  onClose: () => void;
}

export function DeleteSeveralDialog({ ids, jobs, onDeleted, onClose }: DeleteSeveralDialogProps) {
  const [flipped, setFlipped] = useState<Partial<AlsoRemove>>({});
  // The question as it was answered: the jobs leave the queue one by one while they are deleted.
  const [answered, setAnswered] = useState<ReturnType<typeof severalQuestion>>();
  const latest = useRef(jobs);
  useEffect(() => {
    latest.current = jobs;
  }, [jobs]);

  const view = answered ?? severalQuestion(jobs.filter(({ id }) => ids.includes(id)));
  const isTicked = ({ what, ticked }: RemoveBox) => flipped[what] ?? ticked;
  // A box that is not shown removes nothing.
  const ticked = (what: keyof AlsoRemove) => view.boxes.some((box) => box.what === what && isTicked(box));

  return (
    <HarmQuestion
      title={view.title}
      keep="Keep"
      label="Delete"
      disabled={view.targets.length === 0}
      onConfirm={async () => {
        setAnswered(view);
        const problems = await deleteSeveral(
          view.targets.map(({ id }) => id),
          { downloads: ticked("downloads"), torrent: ticked("torrent") },
          (id) => latest.current.find((job) => job.id === id),
          deleteJob,
        );
        onDeleted(problems);
      }}
      onClose={onClose}
    >
      {view.leaves && <Paragraph>{view.leaves}</Paragraph>}
      {view.held && <Paragraph>{view.held}</Paragraph>}
      {view.stays && <Paragraph>{view.stays}</Paragraph>}
      {view.boxes.length > 0 && (
        <div>
          {view.boxes.map((box) => (
            <TickRow
              key={box.what}
              name={box.label}
              on={isTicked(box)}
              onFlip={() => setFlipped({ ...flipped, [box.what]: !isTicked(box) })}
            />
          ))}
        </div>
      )}
    </HarmQuestion>
  );
}
