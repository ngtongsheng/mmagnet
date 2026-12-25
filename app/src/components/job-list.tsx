// The jobs of the chosen filter, in the worker's order.

import { Card, Stack } from "@ngtongsheng/design-system";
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
    <div className="job-list">
      <Card>
        <Stack gap={8} className="job-list-rows">
          {jobs.map((job) => (
            <JobRow key={job.id} {...jobRow(job)} selected={job.id === chosenId} onPick={() => onPick(job.id)} />
          ))}
        </Stack>
      </Card>
    </div>
  );
}
