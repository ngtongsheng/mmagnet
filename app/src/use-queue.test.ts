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
  const failure = { kind: "other", message: "Cannot read the queue: bad config" };
  const read = vi.fn(async (_start: boolean) => EMPTY).mockRejectedValueOnce(failure);
  const onQueue = vi.fn();
  const onError = vi.fn();
  const { end } = followQueue(read, onQueue, onError);

  await vi.advanceTimersByTimeAsync(999);
  expect(read).toHaveBeenCalledTimes(1);
  expect(onError).toHaveBeenCalledExactlyOnceWith(failure, true);

  await vi.advanceTimersByTimeAsync(1);
  expect(onQueue).toHaveBeenCalledExactlyOnceWith(EMPTY);

  end();
  await vi.advanceTimersByTimeAsync(5000);
  expect(read).toHaveBeenCalledTimes(2);
});

test("an answer that comes after the end is dropped", async () => {
  const onQueue = vi.fn();
  const read = () => new Promise<Queue>((answer) => setTimeout(answer, 3000, EMPTY));
  const { end } = followQueue(read, onQueue, vi.fn());
  end();
  await vi.advanceTimersByTimeAsync(5000);
  expect(onQueue).not.toHaveBeenCalled();
});

const GONE = { kind: "worker", message: "Cannot read the queue: gone" };

test("after a worker error no read starts one, until one answers again", async () => {
  const read = vi
    .fn(async (_start: boolean) => EMPTY)
    .mockRejectedValueOnce(GONE)
    .mockRejectedValueOnce(GONE);
  const { end } = followQueue(read, vi.fn(), vi.fn());
  await vi.advanceTimersByTimeAsync(3000);
  expect(read.mock.calls.map(([start]) => start)).toEqual([true, false, false, true]);
  end();
});

test("start again asks at once with a start, and only once", async () => {
  const read = vi.fn(async (_start: boolean): Promise<Queue> => {
    throw GONE;
  });
  const { end, startAgain } = followQueue(read, vi.fn(), vi.fn());
  await vi.advanceTimersByTimeAsync(100);
  startAgain();
  expect(read.mock.calls.map(([start]) => start)).toEqual([true, true]);
  await vi.advanceTimersByTimeAsync(1000);
  expect(read.mock.calls.map(([start]) => start)).toEqual([true, true, false]);
  end();
});

test("start again during a read asks right after it", async () => {
  const read = vi.fn((_start: boolean) => new Promise<Queue>((_, fail) => setTimeout(fail, 500, GONE)));
  const { end, startAgain } = followQueue(read, vi.fn(), vi.fn());
  await vi.advanceTimersByTimeAsync(1600);
  startAgain();
  await vi.advanceTimersByTimeAsync(500);
  expect(read.mock.calls.map(([start]) => start)).toEqual([true, false, true]);
  end();
});
