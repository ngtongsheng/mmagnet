import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Queue } from "./api.ts";
import { followQueue } from "./use-queue.ts";

const EMPTY: Queue = { jobs: [], vpn: { adapter: null, state: "open" } };

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

test("asks again one second after each answer, also after an error, until it is ended", async () => {
  const read = vi.fn(async () => EMPTY).mockRejectedValueOnce("Cannot read the queue: gone");
  const onQueue = vi.fn();
  const onError = vi.fn();
  const end = followQueue(read, onQueue, onError);

  await vi.advanceTimersByTimeAsync(999);
  expect(read).toHaveBeenCalledTimes(1);
  expect(onError).toHaveBeenCalledExactlyOnceWith("Cannot read the queue: gone");

  await vi.advanceTimersByTimeAsync(1);
  expect(onQueue).toHaveBeenCalledExactlyOnceWith(EMPTY);

  end();
  await vi.advanceTimersByTimeAsync(5000);
  expect(read).toHaveBeenCalledTimes(2);
});

test("an answer that comes after the end is dropped", async () => {
  const onQueue = vi.fn();
  const read = () => new Promise<Queue>((answer) => setTimeout(answer, 3000, EMPTY));
  const end = followQueue(read, onQueue, vi.fn());
  end();
  await vi.advanceTimersByTimeAsync(5000);
  expect(onQueue).not.toHaveBeenCalled();
});
