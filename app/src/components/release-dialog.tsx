// Whether a held file may leave quarantine after all, with the risk in words.

import { releaseFile } from "../api.ts";
import { Notice } from "../design/notice.tsx";
import { HarmQuestion } from "./harm-question.tsx";

/** The held file the question is about. */
export interface Releasable {
  jobId: string;
  index: number;
  /** From a stranger. */
  name: string;
  warning: string;
}

export function ReleaseDialog({ file, onClose }: { file: Releasable; onClose: () => void }) {
  return (
    <HarmQuestion
      title={`Release ${file.name}?`}
      keep="Keep held"
      label="Release"
      onConfirm={async () => {
        await releaseFile(file.jobId, file.index);
        onClose();
      }}
      onClose={onClose}
    >
      <Notice tone="warning">{file.warning}</Notice>
      <Notice tone="soft">It moves to Downloads, marked as from the web.</Notice>
    </HarmQuestion>
  );
}
