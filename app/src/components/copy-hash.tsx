//! The "Copy SHA-256" button of a held file.

import { Button, TextField } from "@ngtongsheng/design-system";
import { useEffect, useState } from "react";
import { hashHeldFile, problemText } from "../api.ts";
import { Paragraph } from "../design/paragraph.tsx";

type Hashing =
  | { step: "idle" | "computing" | "copied" }
  /** The web view refused the clipboard. */
  | { step: "shown"; hash: string }
  | { step: "failed"; problem: string };

interface CopyHashProps {
  jobId: string;
  index: number;
  tone: "white" | "quiet";
}

export function CopyHash({ jobId, index, tone }: CopyHashProps) {
  const [hashing, setHashing] = useState<Hashing>({ step: "idle" });

  useEffect(() => {
    if (hashing.step !== "copied") return;
    const timer = setTimeout(() => setHashing({ step: "idle" }), 2000);
    return () => clearTimeout(timer);
  }, [hashing.step]);

  const copy = async () => {
    setHashing({ step: "computing" });
    try {
      const hash = await hashHeldFile(jobId, index);
      await navigator.clipboard.writeText(hash).then(
        () => setHashing({ step: "copied" }),
        () => setHashing({ step: "shown", hash }),
      );
    } catch (reason) {
      setHashing({ step: "failed", problem: problemText(reason) });
    }
  };

  return (
    <>
      <Button
        size="small"
        tone={tone}
        label={hashing.step === "copied" ? "Copied" : "Copy SHA-256"}
        onClick={copy}
        disabled={hashing.step === "computing"}
      />
      {hashing.step === "shown" && (
        <TextField label="SHA-256" value={hashing.hash} readOnly spellCheck={false} autoComplete="off" />
      )}
      {hashing.step === "failed" && (
        <div role="alert">
          <Paragraph tone="plain">{hashing.problem}</Paragraph>
        </div>
      )}
    </>
  );
}
