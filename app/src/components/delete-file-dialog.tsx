// Whether to delete one held file. Its job stays while it has other held files.

import { Paragraph } from "@ngtongsheng/design-system";
import { deleteHeldFile } from "../api.ts";
import { HarmQuestion } from "./harm-question.tsx";

/** The held file the question is about. */
export interface Deletable {
  jobId: string;
  index: number;
  /** From a stranger. */
  name: string;
}

export function DeleteFileDialog({ file, onClose }: { file: Deletable; onClose: () => void }) {
  return (
    <HarmQuestion
      title={`Delete ${file.name}?`}
      keep="Keep held"
      label="Delete"
      onConfirm={async () => {
        await deleteHeldFile(file.jobId, file.index);
        onClose();
      }}
      onClose={onClose}
    >
      <Paragraph>It is removed from quarantine for good.</Paragraph>
    </HarmQuestion>
  );
}
