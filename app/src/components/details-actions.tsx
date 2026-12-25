// The buttons at the bottom of the panel. A command that fails says why above them.

import { useEffect, useRef, useState } from "react";
import { type JobChoice, jobFiles, problemText, runJobCommand } from "../api.ts";
import { Button } from "../design/button.tsx";
import { Notice } from "../design/notice.tsx";
import type { JobAction } from "../details-view.ts";

interface DetailsActionsProps {
  jobId: string;
  actions: JobAction[];
  onFiles: (id: string, choice: JobChoice) => void;
  /** Opens the question before a delete. */
  onDelete: () => void;
}

export function DetailsActions({ jobId, actions, onFiles, onDelete }: DetailsActionsProps) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  // Another job may be chosen before the file list arrives; then no dialog opens.
  const here = useRef(true);
  useEffect(() => {
    here.current = true;
    return () => {
      here.current = false;
    };
  }, []);

  const run = async (command: NonNullable<JobAction["command"]>) => {
    if (command === "delete") return onDelete();
    setBusy(true);
    setError(undefined);
    try {
      if (command === "files") {
        const choice = await jobFiles(jobId);
        if (here.current) onFiles(jobId, choice);
      } else {
        await runJobCommand(command, jobId);
      }
    } catch (reason) {
      setError(problemText(reason));
    }
    setBusy(false);
  };

  return (
    <>
      {error && (
        <div role="alert">
          <Notice tone="plain">{error}</Notice>
        </div>
      )}
      <div className="details-actions">
        {actions.map(({ label, command }, at) => (
          <Button
            key={label}
            tone={command && at === 0 ? "black" : "white"}
            disabled={!command || busy}
            onClick={command && (() => run(command))}
          >
            {label}
          </Button>
        ))}
      </div>
    </>
  );
}
