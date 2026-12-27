// Two or more jobs are selected: how many, how large they are together, and the button that deletes them.

import { Button, Card, Heading, Stack } from "@ngtongsheng/design-system";
import type { Job } from "../api.ts";
import { severalDetails } from "../details-view.ts";
import "./details.css";

export function DetailsSeveral({ jobs, onDelete }: { jobs: Job[]; onDelete: () => void }) {
  const view = severalDetails(jobs);
  return (
    <Card gap={16} className="details">
      <Stack gap={8}>
        <Heading level={2}>{view.title}</Heading>
        {view.size && <span>{view.size}</span>}
      </Stack>
      <div className="details-body" />
      <Stack direction="row" gap={8}>
        <Button label="Delete" size="small" tone="black" onClick={onDelete} />
      </Stack>
    </Card>
  );
}
