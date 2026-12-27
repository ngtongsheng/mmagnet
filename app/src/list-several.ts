// The file lists of several torrents. A magnet link can take a minute, so a few are asked for side by side.

import { type EntryOffer, problemText } from "./api.ts";

const AT_ONCE = 4;

/** What came back for one torrent: its files, or why there are none. */
export type Listed = { offer: EntryOffer } | { problem: string };

/** Asks for each entry, at most four at a time. The answer ends it: nothing more is asked for or handed over. */
export function listSeveral(
  entries: number[],
  ask: (entry: number) => Promise<EntryOffer>,
  onListed: (entry: number, listed: Listed) => void,
): () => void {
  const waiting = [...entries];
  let stopped = false;
  const next = async () => {
    for (let entry = waiting.shift(); entry !== undefined && !stopped; entry = waiting.shift()) {
      const listed = await ask(entry).then(
        (offer): Listed => ({ offer }),
        (reason): Listed => ({ problem: problemText(reason) }),
      );
      if (!stopped) onListed(entry, listed);
    }
  };
  for (let lane = 0; lane < AT_ONCE; lane += 1) next();
  return () => {
    stopped = true;
  };
}
