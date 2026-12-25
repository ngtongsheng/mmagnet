// The marks of the four checks a file passes before it leaves quarantine. A check says "Passed" only when that is
// known. The gate runs the scan first, so it can run or fail while the rows above it are still open.

import type { Check, GateStep, HeldReason, Job } from "./api.ts";
import type { CheckpointStep } from "./design/checkpoint.tsx";

/** The rows in the order they are drawn. */
const ROWS: readonly { step: GateStep; name: string; running: string }[] = [
  { step: "allowed-type", name: "Allowed type", running: "Checking" },
  { step: "content", name: "Content matches name", running: "Checking" },
  { step: "scan", name: "Defender scan", running: "Scanning" },
  { step: "move", name: "Marked as from the web", running: "Marking" },
];

type Mark = Omit<CheckpointStep, "name">;

const OPEN: Mark = { state: "open" };
const PASSED: Mark = { state: "passed", word: "Passed" };
const failed = (word: string): Mark => ({ state: "failed", word });

/** A row that is not named here is open. */
const HELD: Record<HeldReason, Partial<Record<GateStep, Mark>>> = {
  "not-allowlisted": { "allowed-type": failed("Not allowed") },
  "type-mismatch": { "allowed-type": PASSED, content: failed("Does not match") },
  threat: { scan: failed("Threat found") },
  unscanned: { scan: failed("Not scanned") },
  "not-moved": { move: failed("Not moved") },
  missing: {},
};

export interface CheckBlock {
  /** The file the block is about, where the panel has to say it. */
  file?: string;
  steps: CheckpointStep[];
  /** Why a held file is held, in words under its marks. */
  sentence?: string;
  /** The gate's own words about a held file. */
  detail?: string;
  /** Set for a held file, with its `index`. */
  held?: HeldReason;
  index?: number;
}

const steps = (mark: (step: GateStep, running: string) => Mark): CheckpointStep[] =>
  ROWS.map(({ step, name, running }) => ({ name, ...mark(step, running) }));

const during = (check: Check | null) =>
  steps((step, running) => {
    if (check?.passed.includes(step)) return PASSED;
    return check?.running === step ? { state: "running", word: running } : OPEN;
  });

/** One block for each held file, one for a job on its way, none where nothing is known. */
export function checkBlocks(job: Job): CheckBlock[] {
  switch (job.state) {
    case "held":
      return job.files.flatMap((file) => {
        if (file.state !== "held") return [];
        return {
          file: file.name,
          held: file.reason,
          index: file.index,
          steps: steps((step) => HELD[file.reason][step] ?? OPEN),
          sentence: file.reason === "missing" ? "The file is gone from quarantine" : undefined,
          detail: file.reason === "not-allowlisted" ? undefined : file.detail,
        };
      });
    case "checking": {
      const several = job.files.length > 1;
      const checked = several ? job.files.find((file) => file.index === job.check?.file) : undefined;
      return [{ file: checked?.name, steps: during(job.check) }];
    }
    case "done":
      // A file that the user released did not pass, so a job with one has no row to show.
      return job.files.length > 0 && job.files.every((file) => file.state === "clean")
        ? [{ steps: steps(() => PASSED) }]
        : [];
    case "fetching":
    case "downloading":
      return job.waiting === null ? [{ steps: steps(() => OPEN) }] : [];
    default:
      return [];
  }
}
