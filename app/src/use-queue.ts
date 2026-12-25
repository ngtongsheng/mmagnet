import { useEffect, useRef, useState } from "react";
import { parseReadError, type Queue, type ReadError, readQueue } from "./api.ts";
import { recordSpeeds, type SpeedHistory } from "./speed-history.ts";

const PAUSE_MS = 1000;

/**
 * The live queue and the speeds it has had since the window opened. After an error the last queue stays, and `error`
 * says what is wrong until the next answer. `starting` is true from `startAgain` until the read it asked for has ended.
 * `before` is for the preview boards, which start with a history.
 */
export function useQueue(before: SpeedHistory = new Map()) {
  const [queue, setQueue] = useState<Queue>();
  const [speeds, setSpeeds] = useState(before);
  const [error, setError] = useState<ReadError>();
  const [starting, setStarting] = useState(false);
  const follower = useRef<ReturnType<typeof followQueue>>(undefined);

  useEffect(() => {
    follower.current = followQueue(
      readQueue,
      (answer) => {
        const now = Date.now();
        setSpeeds((history) => recordSpeeds(history, answer.jobs, now));
        setQueue(answer);
        setError(undefined);
        setStarting(false);
      },
      (failure, started) => {
        setError(failure);
        if (started) setStarting(false);
      },
    );
    return follower.current.end;
  }, []);

  const startAgain = () => {
    setStarting(true);
    follower.current?.startAgain();
  };

  return { queue, speeds, error, starting, startAgain };
}

/**
 * Asks again one pause after each answer, so a slow worker is never asked twice at once. A read may start the worker,
 * except after one that found none: then only `startAgain` lets the next one do so, so a worker that cannot start is not
 * started every second, and one that is back is still found.
 */
export function followQueue(
  read: (start: boolean) => Promise<Queue>,
  onQueue: (queue: Queue) => void,
  onError: (error: ReadError, started: boolean) => void,
) {
  let ended = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let noWorker = false;
  let asked = false;
  const ask = async () => {
    timer = undefined;
    const start = asked || !noWorker;
    asked = false;
    try {
      const queue = await read(start);
      noWorker = false;
      if (!ended) onQueue(queue);
    } catch (reason) {
      const error = parseReadError(reason);
      noWorker = error.kind === "worker";
      if (!ended) onError(error, start);
    }
    if (!ended) timer = setTimeout(ask, asked ? 0 : PAUSE_MS);
  };
  ask();
  return {
    end() {
      ended = true;
      clearTimeout(timer);
    },
    /** Asks with a start at once, or right after the read that is on. */
    startAgain() {
      asked = true;
      if (timer === undefined) return;
      clearTimeout(timer);
      ask();
    },
  };
}
