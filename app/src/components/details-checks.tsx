// The checks of the job's files, and the files that are in Downloads.

import { Fragment } from "react";
import type { Job } from "../api.ts";
import { type CheckBlock, checkBlocks } from "../checkpoint.ts";
import { Button } from "../design/button.tsx";
import { Card } from "../design/card.tsx";
import { Checkpoint } from "../design/checkpoint.tsx";
import { FileList } from "../design/file-list.tsx";
import { Heading } from "../design/heading.tsx";
import { Notice } from "../design/notice.tsx";
import { deliveredFiles, releaseWarning } from "../details-view.ts";
import { formatSize } from "../job-view.ts";
import { CopyHash } from "./copy-hash.tsx";
import type { Deletable } from "./delete-file-dialog.tsx";
import type { Releasable } from "./release-dialog.tsx";

interface HeldActionsProps {
  jobId: string;
  index: number;
  reason: NonNullable<CheckBlock["held"]>;
  onDelete: () => void;
  /** Left out where the file may not be released. */
  onRelease?: () => void;
}

/** What a held file offers. A file that is gone offers nothing. */
function HeldActions({ jobId, index, reason, onDelete, onRelease }: HeldActionsProps) {
  if (reason === "missing") return null;
  return (
    <div className="details-actions">
      <Button tone="black" onClick={onDelete}>
        Delete file
      </Button>
      {onRelease && (
        <Button tone="white" onClick={onRelease}>
          Release anyway
        </Button>
      )}
      <CopyHash key={`${jobId}-${index}`} jobId={jobId} index={index} />
    </div>
  );
}

function Delivered({ job }: { job: Job }) {
  const files = deliveredFiles(job).map(({ name, size }) => ({ name, size: formatSize(size) }));
  if (files.length === 0) return null;
  const list = <FileList files={files} />;
  if (job.state !== "held") {
    return (
      <>
        <Heading level="section">Files</Heading>
        {list}
      </>
    );
  }
  return (
    <Card tone="divided">
      <Heading level="section">In Downloads</Heading>
      {list}
    </Card>
  );
}

interface DetailsChecksProps {
  job: Job;
  title: string;
  /** Opens the question before a release. */
  onRelease: (file: Releasable) => void;
  /** Opens the question before a held file is deleted. */
  onDeleteFile: (file: Deletable) => void;
}

export function DetailsChecks({ job, title, onRelease, onDeleteFile }: DetailsChecksProps) {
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
        onDelete={() => onDeleteFile(subject)}
        onRelease={warning === undefined ? undefined : () => onRelease({ ...subject, warning })}
      />
    );
  };
  return (
    <>
      {checkBlocks(job).map((block) => (
        <Fragment key={block.file ?? "job"}>
          {block.held ? (
            <Heading level="section">{block.file ?? ""}</Heading>
          ) : (
            <>
              <Heading level="section">{title}</Heading>
              {block.file && <Notice tone="plain">{block.file}</Notice>}
            </>
          )}
          <Checkpoint steps={block.steps} />
          {block.sentence && <Notice tone="plain">{block.sentence}</Notice>}
          {block.detail && <Notice tone="plain">{block.detail}</Notice>}
          {heldActions(block)}
        </Fragment>
      ))}
      {(job.state === "done" || job.state === "held") && <Delivered job={job} />}
    </>
  );
}
