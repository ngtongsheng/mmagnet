import { expect, test, vi } from "vitest";
import type { EntryOffer } from "./api.ts";
import { type Listed, listSeveral } from "./list-several.ts";

const OFFER: EntryOffer = { name: "a", files: [], freeBytes: null };

/** Asks that stay open until they are answered. */
function asks() {
  const open = new Map<number, { resolve: (offer: EntryOffer) => void; reject: (reason: string) => void }>();
  const ask = vi.fn(
    (entry: number) => new Promise<EntryOffer>((resolve, reject) => open.set(entry, { resolve, reject })),
  );
  return { open, ask, asked: () => ask.mock.calls.map(([entry]) => entry) };
}

test("asks for four at a time, and a slow one holds back no other", async () => {
  const { open, ask, asked } = asks();
  const listed: [number, Listed][] = [];
  listSeveral([0, 1, 2, 3, 4, 5], ask, (entry, answer) => listed.push([entry, answer]));
  expect(asked()).toEqual([0, 1, 2, 3]);

  open.get(2)?.resolve(OFFER);
  await vi.waitFor(() => expect(asked()).toEqual([0, 1, 2, 3, 4]));
  open.get(4)?.reject("No peers.");
  await vi.waitFor(() => expect(asked()).toEqual([0, 1, 2, 3, 4, 5]));
  expect(listed).toEqual([
    [2, { offer: OFFER }],
    [4, { problem: "No peers." }],
  ]);
});

test("once stopped it asks for nothing and drops late answers", async () => {
  const { open, ask, asked } = asks();
  const onListed = vi.fn();
  const stop = listSeveral([0, 1, 2, 3, 4], ask, onListed);
  stop();
  open.get(0)?.resolve(OFFER);
  await new Promise((resolve) => setTimeout(resolve));
  expect(asked()).toEqual([0, 1, 2, 3]);
  expect(onListed).not.toHaveBeenCalled();
});
