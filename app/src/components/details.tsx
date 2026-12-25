// The chosen job: what it is, what happens to it, and what can be done with it. The middle scrolls; the name and the
// buttons stay in view.

import { Block, Card, Stack } from "@ngtongsheng/design-system";
import type { Job, JobChoice } from "../api.ts";
import { Figure } from "../design/figure.tsx";
import { Heading } from "../design/heading.tsx";
import { TONE_HUE } from "../design/job-tone.ts";
import { Paragraph } from "../design/paragraph.tsx";
import { SpeedCurve } from "../design/speed-curve.tsx";
import { jobDetails } from "../details-view.ts";
import type { Deletable } from "./delete-file-dialog.tsx";
import { DetailsActions } from "./details-actions.tsx";
import { DetailsChecks } from "./details-checks.tsx";
import type { Releasable } from "./release-dialog.tsx";
import "./details.css";

interface DetailsProps {
  job: Job;
  /** Bytes per second over the last five minutes, oldest first. */
  speeds: number[];
  /** Opens the choice of files. */
  onFiles: (id: string, choice: JobChoice) => void;
  onDelete: (job: Job) => void;
  onRelease: (file: Releasable) => void;
  onDeleteFile: (file: Deletable) => void;
}

export function Details({ job, speeds, onFiles, onDelete, onRelease, onDeleteFile }: DetailsProps) {
  const view = jobDetails(job);
  const hue = TONE_HUE[view.tone];
  // On a plain white card a white button would not show.
  const secondary = hue ? "white" : "quiet";
  return (
    <div className="details">
      <Card hue={hue}>
        <Stack gap={16} className="details-content">
          <Stack gap={8}>
            <Heading level="title">{view.name}</Heading>
            {view.summary && <span>{view.summary}</span>}
          </Stack>
          <Stack gap={16} className="details-body">
            {view.figure && <Figure {...view.figure} />}
            {view.curve && <SpeedCurve samples={speeds} />}
            <DetailsChecks
              job={job}
              title={view.checksTitle}
              secondary={secondary}
              onRelease={onRelease}
              onDeleteFile={onDeleteFile}
            />
            {view.status?.title === undefined ? (
              view.status && <Paragraph tone="plain">{view.status.sentence}</Paragraph>
            ) : (
              <Block>
                <Heading level="section">{view.status.title}</Heading>
                <Paragraph tone="plain">{view.status.sentence}</Paragraph>
              </Block>
            )}
            {view.problem && <Paragraph tone="plain">{view.problem}</Paragraph>}
          </Stack>
          <DetailsActions
            jobId={job.id}
            actions={view.actions}
            secondary={secondary}
            onFiles={onFiles}
            onDelete={() => onDelete(job)}
          />
        </Stack>
      </Card>
    </div>
  );
}
