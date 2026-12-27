// The one question before several jobs are deleted, and the deleting after the answer.

import { type AlsoRemove, type Job, problemText } from "./api.ts";
import { count, deliveredFiles, heldLoss, type RemoveBox } from "./details-view.ts";
import { jobRow } from "./job-view.ts";

/** What to ask about the selected jobs that are still listed. */
export function severalQuestion(jobs: Job[]) {
  // The worker refuses a job that is being checked.
  const targets = jobs.filter((job) => job.state !== "checking");
  const checking = jobs.length - targets.length;
  const one = targets.length === 1;

  const boxes: RemoveBox[] = [];
  const finished = targets.filter((job) => deliveredFiles(job).length > 0).length;
  if (finished > 0) {
    const label = `Also move ${count(finished, "finished download")} to the Recycle Bin`;
    boxes.push({ what: "downloads", label, ticked: false });
  }
  const torrents = targets.filter((job) => job.torrent !== null).length;
  if (torrents > 0) {
    const label = `Also move ${count(torrents, ".torrent file")} to the Recycle Bin`;
    boxes.push({ what: "torrent", label, ticked: true });
  }

  return {
    targets,
    title: `Delete ${count(targets.length || jobs.length, "download")}?`,
    leaves:
      targets.length === 0
        ? undefined
        : `${one ? "It leaves the list and its" : "They leave the list and their"} quarantine data is removed for good.`,
    held: heldLoss({ files: targets.flatMap((job) => job.files) }),
    stays:
      checking === 0
        ? undefined
        : `${count(checking, "download")} ${checking === 1 ? "is being checked and stays" : "are being checked and stay"}.`,
    boxes,
  };
}

/**
 * Deletes one job after another and answers with what was left behind, each line with its job's name. `current` gives a
 * job as it is now, or undefined when it has left the queue.
 */
export async function deleteSeveral(
  ids: string[],
  ticked: AlsoRemove,
  current: (id: string) => Job | undefined,
  remove: (id: string, also: AlsoRemove) => Promise<string[]>,
): Promise<string[]> {
  const left: string[] = [];
  for (const id of ids) {
    const job = current(id);
    if (!job) continue;
    const also = {
      downloads: ticked.downloads && deliveredFiles(job).length > 0,
      torrent: ticked.torrent && job.torrent !== null,
    };
    const name = jobRow(job).name;
    try {
      for (const problem of await remove(id, also)) left.push(`${name}: ${problem}`);
    } catch (reason) {
      left.push(`${name}: ${problemText(reason)}`);
    }
  }
  return left;
}
