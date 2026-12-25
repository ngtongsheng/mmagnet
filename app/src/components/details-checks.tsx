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
import type { Releasable } from "./release-dialog.tsx";

interface HeldActionsProps {
  reason: NonNullable<CheckBlock["held"]>;
  /** Left out where the file may not be released. */
  onRelease?: () => void;
}

/** What a held file offers. Deleting it and copying its hash come later. A file that is gone offers nothing. */
function HeldActions({ reason, onRelease }: HeldActionsProps) {
  if (reason === "missing") return null;
  return (
    <div className="details-actions">
      <Button tone="black" disabled>
        Delete file
      </Button>
      {onRelease && (
        <Button tone="white" onClick={onRelease}>
          Release anyway
        </Button>
      )}
      <Button tone="white" disabled>
        Copy SHA-256
      </Button>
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
}

export function DetailsChecks({ job, title, onRelease }: DetailsChecksProps) {
  /** What the question about a held block needs, where there is a question to ask. */
  const release = ({ held, index, file }: CheckBlock) => {
    if (held === undefined || index === undefined || file === undefined) return undefined;
    const warning = releaseWarning({ name: file, reason: held });
    return warning === undefined ? undefined : () => onRelease({ jobId: job.id, index, name: file, warning });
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
              {block.file && <Notice>{block.file}</Notice>}
            </>
          )}
          <Checkpoint steps={block.steps} />
          {block.sentence && <Notice>{block.sentence}</Notice>}
          {block.detail && <Notice>{block.detail}</Notice>}
          {block.held && <HeldActions reason={block.held} onRelease={release(block)} />}
        </Fragment>
      ))}
      {(job.state === "done" || job.state === "held") && <Delivered job={job} />}
    </>
  );
}
