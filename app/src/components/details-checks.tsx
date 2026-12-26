// The checks of the job's files, and the files that are in Downloads.

import { Button, Heading, Stack } from "@ngtongsheng/design-system";
import type { Job } from "../api.ts";
import { type CheckBlock, checkBlocks } from "../checkpoint.ts";
import { Checkpoint } from "../design/checkpoint.tsx";
import { FileList } from "../design/file-list.tsx";
import { Paragraph } from "../design/paragraph.tsx";
import { deliveredFiles, releaseWarning } from "../details-view.ts";
import { formatSize } from "../job-view.ts";
import { CopyHash } from "./copy-hash.tsx";
import type { Deletable } from "./delete-file-dialog.tsx";
import type { Releasable } from "./release-dialog.tsx";

interface HeldActionsProps {
  jobId: string;
  index: number;
  reason: NonNullable<CheckBlock["held"]>;
  /** The tone that shows on the job's card. The one black button is in the panel's bottom row. */
  secondary: "white" | "quiet";
  onDelete: () => void;
  /** Left out where the file may not be released. */
  onRelease?: () => void;
}

/** What a held file offers. A file that is gone offers nothing. */
function HeldActions({ jobId, index, reason, secondary, onDelete, onRelease }: HeldActionsProps) {
  if (reason === "missing") return null;
  return (
    <Stack direction="row" gap={8} wrap>
      <Button size="small" tone={secondary} label="Delete file" onClick={onDelete} />
      {onRelease && <Button size="small" tone={secondary} label="Release anyway" onClick={onRelease} />}
      <CopyHash key={`${jobId}-${index}`} jobId={jobId} index={index} tone={secondary} />
    </Stack>
  );
}

function Delivered({ job }: { job: Job }) {
  const files = deliveredFiles(job).map(({ name, size }) => ({ name, size: formatSize(size) }));
  if (files.length === 0) return null;
  const list = <FileList files={files} />;
  if (job.state !== "held") {
    return (
      <Stack gap={8}>
        <Heading level={3} size="body">
          Files
        </Heading>
        {list}
      </Stack>
    );
  }
  return (
    <Stack gap={8}>
      <Heading level={3} size="body">
        In Downloads
      </Heading>
      {list}
    </Stack>
  );
}

interface DetailsChecksProps {
  job: Job;
  title: string;
  secondary: HeldActionsProps["secondary"];
  /** Opens the question before a release. */
  onRelease: (file: Releasable) => void;
  /** Opens the question before a held file is deleted. */
  onDeleteFile: (file: Deletable) => void;
}

export function DetailsChecks({ job, title, secondary, onRelease, onDeleteFile }: DetailsChecksProps) {
  /** The buttons under a held file's block; their questions need to know the file. */
  const heldActions = ({ held, index, file }: CheckBlock) => {
    if (held === undefined || index === undefined || file === undefined) return null;
    const subject = { jobId: job.id, index, name: file };
    const warning = releaseWarning({ name: file, reason: held });
    return (
      <HeldActions
        jobId={job.id}
        index={index}
        reason={held}
        secondary={secondary}
        onDelete={() => onDeleteFile(subject)}
        onRelease={warning === undefined ? undefined : () => onRelease({ ...subject, warning })}
      />
    );
  };
  return (
    <>
      {checkBlocks(job).map((block) => (
        <Stack gap={8} key={block.file ?? "job"}>
          {block.held ? (
            <Heading level={3} size="body">
              {block.file ?? ""}
            </Heading>
          ) : (
            <>
              <Heading level={3} size="body">
                {title}
              </Heading>
              {block.file && <Paragraph tone="plain">{block.file}</Paragraph>}
            </>
          )}
          <Checkpoint steps={block.steps} />
          {block.sentence && <Paragraph tone="plain">{block.sentence}</Paragraph>}
          {block.detail && <Paragraph tone="plain">{block.detail}</Paragraph>}
          {heldActions(block)}
        </Stack>
      ))}
      {(job.state === "done" || job.state === "held") && <Delivered job={job} />}
    </>
  );
}
