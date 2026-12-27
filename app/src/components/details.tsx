// The chosen job: what it is, what happens to it, and what can be done with it. The middle scrolls; the name and the
// buttons stay in view.

import { Block, Card, Figure, Heading, Paragraph, ScrollArea, Stack } from "@ngtongsheng/design-system";
import type { Job, JobChoice } from "../api.ts";
import { TONE_HUE } from "../design/job-tone.ts";
import { SpeedCurve } from "../design/speed-curve.tsx";
import { jobDetails } from "../details-view.ts";
import type { SpeedSample } from "../speed-history.ts";
import type { Deletable } from "./delete-file-dialog.tsx";
import { DetailsActions } from "./details-actions.tsx";
import { DetailsChecks } from "./details-checks.tsx";
import type { Releasable } from "./release-dialog.tsx";
import "./details.css";

interface DetailsProps {
  job: Job;
  /** The speeds of the last minute, oldest first. */
  speeds: readonly SpeedSample[];
  /** False while the window is closed to the tray or minimised. */
  shown: boolean;
  /** Opens the choice of files. */
  onFiles: (id: string, choice: JobChoice) => void;
  onDelete: (job: Job) => void;
  onRelease: (file: Releasable) => void;
  onDeleteFile: (file: Deletable) => void;
}

export function Details({ job, speeds, shown, onFiles, onDelete, onRelease, onDeleteFile }: DetailsProps) {
  const view = jobDetails(job);
  const hue = TONE_HUE[view.tone];
  // On a plain white card a white button would not show.
  const secondary = hue ? "white" : "quiet";
  return (
    <Card hue={hue} gap={16} className="details">
      <Stack gap={8}>
        <Heading level={2}>{view.name}</Heading>
        {view.summary && <span>{view.summary}</span>}
      </Stack>
      <ScrollArea className="details-body">
        <Stack gap={16}>
          {view.figure && <Figure {...view.figure} />}
          {view.curve && <SpeedCurve samples={speeds} still={!shown} />}
          <DetailsChecks
            job={job}
            title={view.checksTitle}
            secondary={secondary}
            onRelease={onRelease}
            onDeleteFile={onDeleteFile}
          />
          {view.status?.title === undefined ? (
            view.status && <Paragraph>{view.status.sentence}</Paragraph>
          ) : (
            <Block>
              <Heading level={3} size="body">
                {view.status.title}
              </Heading>
              <Paragraph>{view.status.sentence}</Paragraph>
            </Block>
          )}
          {view.problem && <Paragraph>{view.problem}</Paragraph>}
        </Stack>
      </ScrollArea>
      <DetailsActions
        jobId={job.id}
        actions={view.actions}
        secondary={secondary}
        onFiles={onFiles}
        onDelete={() => onDelete(job)}
      />
    </Card>
  );
}
