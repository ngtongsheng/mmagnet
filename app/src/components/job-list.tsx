// The jobs of the chosen filter, in the worker's order.

import { Card, ScrollArea, Stack } from "@ngtongsheng/design-system";
import type { Job } from "../api.ts";
import { JobRow } from "../design/job-row.tsx";
import { jobRow } from "../job-view.ts";
import "./job-list.css";

interface JobListProps {
  jobs: Job[];
  selectedIds: readonly string[];
  onPick: (id: string, keys: { ctrlKey: boolean; shiftKey: boolean }) => void;
  onOpen: (job: Job) => void;
}

export function JobList({ jobs, selectedIds, onPick, onOpen }: JobListProps) {
  return (
    <Card gap={16} className="job-list">
      <ScrollArea className="job-list-rows">
        <Stack gap={8}>
          {jobs.map((job) => (
            <JobRow
              key={job.id}
              {...jobRow(job)}
              selected={selectedIds.includes(job.id)}
              onPick={(keys) => onPick(job.id, keys)}
              onOpen={() => onOpen(job)}
            />
          ))}
        </Stack>
      </ScrollArea>
    </Card>
  );
}
