import { describe, expect, test } from "vitest";
import type { EntryOffer, OfferedFile } from "./api.ts";
import {
  afterAdding,
  chooseFiles,
  downloadButton,
  leftOutLine,
  listRow,
  picks,
  type Row,
  reviewSummary,
  reviewTitle,
  startRows,
  tickRow,
  viewRows,
} from "./review.ts";

const file = (index: number, size: number, allowlisted = true): OfferedFile => ({
  index,
  name: `file ${index}`,
  size,
  allowlisted,
});

const offer = (changes: Partial<EntryOffer> = {}): EntryOffer => ({
  name: "Listed name",
  files: [file(0, 2e9)],
  freeBytes: 412e9,
  ...changes,
});

const repeat = (unfinished: boolean, held = false) => ({ id: "8", name: "old", unfinished, held });

const rows = (count: number) =>
  startRows(Array.from({ length: count }, (_, entry) => ({ entry, name: `entry ${entry}` })));

const listed = (...offers: EntryOffer[]): Row[] =>
  offers.reduce((all, one, entry) => listRow(all, entry, { offer: one }), rows(offers.length));

const ticks = (all: Row[]) => viewRows(all).map((row) => row.ticked);
const notes = (all: Row[]) => viewRows(all).map((row) => row.note?.text);

describe("start ticks", () => {
  test("ready rows are ticked with the default files, repeats are not", () => {
    const some = offer({ files: [file(0, 1e9), file(1, 5e6, false)] });
    const all = listed(some, offer({ repeat: repeat(false) }), offer({ repeat: repeat(true) }));
    expect(ticks(all)).toEqual([true, false, false]);
    expect(notes(all)).toEqual(["1 of 2 files", "Already downloaded", "In the list"]);
    expect(viewRows(all).map((row) => row.locked)).toEqual([false, false, true]);
    expect(picks(all)).toEqual([{ entry: 0, files: [0] }]);
  });

  test("a held job is in the list, and can be added again", () => {
    const all = listed(offer({ repeat: repeat(false, true) }));
    expect(notes(all)).toEqual(["In the list"]);
    expect(picks(tickRow(all, 0, true))).toEqual([{ entry: 0, files: [0] }]);
  });

  test("no default files: unticked and locked until files are chosen", () => {
    const all = listed(offer({ files: [file(0, 1e6, false)] }));
    expect(viewRows(all)[0]).toMatchObject({ ticked: false, locked: true, size: "0 B" });
    expect(viewRows(all)[0]?.choice).toBeDefined();
    expect(picks(chooseFiles(all, 0, [0]))).toEqual([{ entry: 0, files: [0] }]);
  });

  test("a failed row says why and cannot be ticked", () => {
    const all = tickRow(listRow(rows(1), 0, { problem: "No peers." }), 0, true);
    expect(viewRows(all)[0]).toMatchObject({ ticked: false, locked: true, waiting: false, name: "entry 0" });
    expect(notes(all)).toEqual(["No peers."]);
  });
});

describe("late answers", () => {
  test("a waiting row starts ticked and says that the list is on its way", () => {
    expect(viewRows(rows(1))[0]).toMatchObject({ ticked: true, waiting: true, size: undefined });
    expect(notes(rows(1))).toEqual(["Getting the list"]);
  });

  test("the user's own tick stays", () => {
    const unticked = tickRow(rows(1), 0, false);
    expect(ticks(listRow(unticked, 0, { offer: offer() }))).toEqual([false]);
    const ticked = tickRow(rows(1), 0, true);
    expect(ticks(listRow(ticked, 0, { offer: offer({ repeat: repeat(false) }) }))).toEqual([true]);
  });
});

describe("twins", () => {
  test("only one of two same torrents can be ticked", () => {
    const all = listed(offer(), offer({ twin: 0 }));
    expect(ticks(all)).toEqual([true, false]);
    expect(viewRows(all)[1]).toMatchObject({ locked: true });
    expect(notes(all)[1]).toBe("In the list");
  });

  test("the twin of a row without a list is as good as any", () => {
    const all = listRow(listRow(rows(2), 1, { offer: offer({ twin: 0 }) }), 0, { problem: "No peers." });
    expect(ticks(all)).toEqual([false, true]);
  });

  test("stays locked once the other one was added", () => {
    const all = listed(offer(), offer({ twin: 0 }));
    expect(ticks(afterAdding(all, [{ entry: 0, id: "10" }]).rows)).toEqual([false]);
  });
});

test("the sum counts the ticked files", () => {
  const all = listed(offer(), offer({ files: [file(0, 3e9)] }), offer({ repeat: repeat(false) }));
  expect(reviewSummary(all)).toBe("5.0 GB, 412 GB free");
  expect(reviewSummary(tickRow(all, 0, false))).toBe("3.0 GB, 412 GB free");
  expect(reviewSummary(rows(2))).toBe("0 B");
  expect(reviewSummary(listed(offer({ freeBytes: null })))).toBe("2.0 GB");
});

test("the button counts the ticked rows and waits for their lists", () => {
  expect(downloadButton(rows(2))).toEqual({ label: "Download 2", off: true });
  const one = listRow(rows(2), 0, { offer: offer() });
  expect(downloadButton(one).off).toBe(true);
  expect(downloadButton(tickRow(one, 1, false))).toEqual({ label: "Download 1", off: false });
  expect(downloadButton(tickRow(tickRow(one, 0, false), 1, false))).toEqual({ label: "Download", off: true });
});

describe("after adding", () => {
  test("all went well", () => {
    const added = [
      { entry: 0, id: "10" },
      { entry: 1, id: "11" },
    ];
    expect(afterAdding(listed(offer(), offer()), added)).toEqual({ rows: [], first: "10", done: true });
  });

  test("a partial failure keeps the failed row with its reason", () => {
    const after = afterAdding(listed(offer(), offer(), offer({ repeat: repeat(false) })), [
      { entry: 0, problem: "The disk is full." },
      { entry: 1, id: "11" },
    ]);
    expect(after).toMatchObject({ first: "11", done: false });
    expect(after.rows.map((row) => row.entry)).toEqual([0, 2]);
    expect(notes(after.rows)).toEqual(["The disk is full.", "Already downloaded"]);
    expect(ticks(after.rows)).toEqual([false, false]);
  });
});

test("counts are worded", () => {
  expect([reviewTitle(1), reviewTitle(3)]).toEqual(["Add 1 download", "Add 3 downloads"]);
  expect([leftOutLine(1), leftOutLine(2)]).toEqual(["1 left out, not a torrent", "2 left out, not torrents"]);
});
