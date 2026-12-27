import { expect, test } from "vitest";
import { copiedFiles } from "./copied-files.ts";

test("each file comes after its length, and what is no torrent comes empty", async () => {
  // The same bytes as in `paste_drop/tests.rs`.
  const body = await copiedFiles([new Blob(["de"]), new Blob(["MZ"]), new Blob(["d"])]);
  expect([...body]).toEqual([2, 0, 0, 0, 100, 101, 0, 0, 0, 0, 1, 0, 0, 0, 100]);
});

test("a file that is too large or cannot be read comes empty", async () => {
  const large = new Blob(["d", new Uint8Array(16 * 1024 * 1024)]);
  const folder = new Blob(["d"]);
  folder.slice = () => {
    throw new Error("not found");
  };
  expect([...(await copiedFiles([large, folder]))]).toEqual([0, 0, 0, 0, 0, 0, 0, 0]);
});

test("reading ends at one torrent too many", async () => {
  const body = await copiedFiles(Array.from({ length: 80 }, () => new Blob(["d"])));
  expect(body.length).toBe(51 * 5);
});
