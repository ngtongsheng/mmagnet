// Two or more jobs are selected: how many, and how large they are together.

import { Card, Heading, Stack } from "@ngtongsheng/design-system";
import type { Job } from "../api.ts";
import { severalDetails } from "../details-view.ts";
import "./details.css";

export function DetailsSeveral({ jobs }: { jobs: Job[] }) {
  const view = severalDetails(jobs);
  return (
    <Card gap={16} className="details">
      <Stack gap={8}>
        <Heading level={2}>{view.title}</Heading>
        {view.size && <span>{view.size}</span>}
      </Stack>
    </Card>
  );
}
