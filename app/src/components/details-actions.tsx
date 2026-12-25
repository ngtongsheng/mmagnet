// The buttons at the bottom of the panel. A command that fails says why above them.

import { useState } from "react";
import { runJobCommand } from "../api.ts";
import { Button } from "../design/button.tsx";
import { Notice } from "../design/notice.tsx";
import type { JobAction } from "../details-view.ts";

export function DetailsActions({ jobId, actions }: { jobId: string; actions: JobAction[] }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();

  const run = async (command: NonNullable<JobAction["command"]>) => {
    setBusy(true);
    setError(undefined);
    try {
      await runJobCommand(command, jobId);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    }
    setBusy(false);
  };

  return (
    <>
      {error && (
        <div role="alert">
          <Notice>{error}</Notice>
        </div>
      )}
      <div className="details-actions">
        {actions.map(({ label, command }) => (
          <Button
            key={label}
            tone={command ? "black" : "white"}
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
