//! The "Copy SHA-256" button of a held file.

import { useEffect, useState } from "react";
import { hashHeldFile, problemText } from "../api.ts";
import { Button } from "../design/button.tsx";
import { Notice } from "../design/notice.tsx";
import { TextField } from "../design/text-field.tsx";

type Hashing =
  | { step: "idle" | "computing" | "copied" }
  /** The web view refused the clipboard. */
  | { step: "shown"; hash: string }
  | { step: "failed"; problem: string };

export function CopyHash({ jobId, index }: { jobId: string; index: number }) {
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
      <Button tone="white" onClick={copy} disabled={hashing.step === "computing"}>
        {hashing.step === "copied" ? "Copied" : "Copy SHA-256"}
      </Button>
      {hashing.step === "shown" && <TextField label="SHA-256" value={hashing.hash} />}
      {hashing.step === "failed" && (
        <div role="alert">
          <Notice tone="plain">{hashing.problem}</Notice>
        </div>
      )}
    </>
  );
}
