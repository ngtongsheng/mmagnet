// Whether to delete a job, and what of the user's files goes with it.

import { useState } from "react";
import { type AlsoRemove, deleteJob, type Job } from "../api.ts";
import { Paragraph } from "../design/paragraph.tsx";
import { TickRow } from "../design/tick-row.tsx";
import { heldLoss, type RemoveBox, removeBoxes } from "../details-view.ts";
import { jobRow } from "../job-view.ts";
import { HarmQuestion } from "./harm-question.tsx";

interface DeleteDialogProps {
  job: Job;
  /** The job is gone; `problems` names what was left alone. */
  onDeleted: (problems: string[]) => void;
  onClose: () => void;
}

export function DeleteDialog({ job, onDeleted, onClose }: DeleteDialogProps) {
  const [flipped, setFlipped] = useState<Partial<AlsoRemove>>({});
  const boxes = removeBoxes(job);
  const isTicked = ({ what, ticked }: RemoveBox) => flipped[what] ?? ticked;
  // A box that is not shown removes nothing.
  const ticked = (what: keyof AlsoRemove) => boxes.some((box) => box.what === what && isTicked(box));
  const held = heldLoss(job);

  return (
    <HarmQuestion
      title={`Delete ${jobRow(job).name}?`}
      keep="Keep"
      label="Delete"
      // The worker refuses it then.
      disabled={job.state === "checking"}
      onConfirm={async () =>
        onDeleted(await deleteJob(job.id, { downloads: ticked("downloads"), torrent: ticked("torrent") }))
      }
      onClose={onClose}
    >
      <Paragraph tone="plain">It leaves the list and its quarantine data is removed for good.</Paragraph>
      {held && <Paragraph tone="plain">{held}</Paragraph>}
      {boxes.length > 0 && (
        <div>
          {boxes.map((box) => (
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
