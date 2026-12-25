import { useEffect, useState } from "react";
import { type Queue, readQueue } from "./api.ts";
import { recordSpeeds, type SpeedHistory } from "./speed-history.ts";

const PAUSE_MS = 1000;

/**
 * The live queue and the speeds it has had since the window opened. After an error the last queue stays, and `error`
 * says what is wrong until the next answer. `before` is for the preview boards, which start with a history.
 */
export function useQueue(before: SpeedHistory = new Map()) {
  const [queue, setQueue] = useState<Queue>();
  const [speeds, setSpeeds] = useState(before);
  const [error, setError] = useState<string>();

  useEffect(
    () =>
      followQueue(
        readQueue,
        (answer) => {
          const now = Date.now();
          setSpeeds((history) => recordSpeeds(history, answer.jobs, now));
          setQueue(answer);
          setError(undefined);
        },
        setError,
      ),
    [],
  );

  return { queue, speeds, error };
}

/** Asks again one pause after each answer, so a slow worker is never asked twice at once. Returns what ends it. */
export function followQueue(
  read: () => Promise<Queue>,
  onQueue: (queue: Queue) => void,
  onError: (sentence: string) => void,
): () => void {
  let ended = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const ask = async () => {
    try {
      const queue = await read();
      if (!ended) onQueue(queue);
    } catch (reason) {
      if (!ended) onError(reason instanceof Error ? reason.message : String(reason));
    }
    if (!ended) timer = setTimeout(ask, PAUSE_MS);
  };
  ask();
  return () => {
    ended = true;
    clearTimeout(timer);
  };
}
