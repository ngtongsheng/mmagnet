// The jobs of the chosen filter, in the worker's order.

import { Card, ScrollArea, Stack } from "@ngtongsheng/design-system";
import type { Job } from "../api.ts";
import { JobRow } from "../design/job-row.tsx";
import { jobRow } from "../job-view.ts";
import "./job-list.css";

interface JobListProps {
  jobs: Job[];
  chosenId: string | undefined;
  onPick: (id: string) => void;
}

export function JobList({ jobs, chosenId, onPick }: JobListProps) {
  return (
    <Card gap={16} className="job-list">
      <ScrollArea className="job-list-rows">
        <Stack gap={8}>
          {jobs.map((job) => (
            <JobRow key={job.id} {...jobRow(job)} selected={job.id === chosenId} onPick={() => onPick(job.id)} />
          ))}
        </Stack>
      </ScrollArea>
    </Card>
  );
}
