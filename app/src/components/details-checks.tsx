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
import { deliveredFiles } from "../details-view.ts";
import { formatSize } from "../job-view.ts";

/** What a held file offers, all of it with a later feature. A file that is gone offers nothing. */
function HeldActions({ reason }: { reason: NonNullable<CheckBlock["held"]> }) {
  if (reason === "missing") return null;
  return (
    <div className="details-actions">
      <Button tone="black" disabled>
        Delete file
      </Button>
      {reason !== "threat" && (
        <Button tone="white" disabled>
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

export function DetailsChecks({ job, title }: { job: Job; title: string }) {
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
          {block.held && <HeldActions reason={block.held} />}
        </Fragment>
      ))}
      {(job.state === "done" || job.state === "held") && <Delivered job={job} />}
    </>
  );
}
