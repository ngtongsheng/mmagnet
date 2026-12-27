import { expect, test } from "vitest";
import { clickRow, collapse, keep, NOTHING, only, type Selection, selectAll } from "./selection.ts";

const ORDER = ["a", "b", "c", "d", "e"];
const plain = { ctrlKey: false, shiftKey: false };
const ctrl = { ctrlKey: true, shiftKey: false };
const shift = { ctrlKey: false, shiftKey: true };

const clicks = (...steps: [string, typeof plain][]): Selection =>
  steps.reduce((selection, [id, keys]) => clickRow(selection, id, keys, ORDER), NOTHING);

test("a click selects one", () => {
  expect(clicks(["b", plain], ["c", ctrl], ["d", plain])).toEqual(only("d"));
});

test("Ctrl+click adds and takes away, never the last one", () => {
  expect(clicks(["b", plain], ["d", ctrl])).toEqual({ ids: ["b", "d"], anchor: "d" });
  expect(clicks(["b", plain], ["d", ctrl], ["b", ctrl])).toEqual({ ids: ["d"], anchor: "d" });
  expect(clicks(["b", plain], ["b", ctrl])).toEqual(only("b"));
});

test("taking away the anchor moves it to a row that stays", () => {
  expect(clicks(["c", plain], ["a", ctrl], ["a", ctrl])).toEqual(only("c"));
});

test("Shift+click selects from the anchor to the row, in list order", () => {
  expect(clicks(["b", plain], ["d", shift])).toEqual({ ids: ["b", "c", "d"], anchor: "b" });
  expect(clicks(["b", plain], ["d", shift], ["a", shift])).toEqual({ ids: ["a", "b"], anchor: "b" });
  expect(clicks(["c", shift])).toEqual(only("c"));
});

test("Ctrl+A selects every listed row and keeps the anchor", () => {
  expect(selectAll(only("c"), ORDER)).toEqual({ ids: ORDER, anchor: "c" });
  expect(selectAll(NOTHING, [])).toBe(NOTHING);
});

test("Esc goes back to the anchor", () => {
  expect(collapse(selectAll(only("c"), ORDER))).toEqual(only("c"));
  expect(collapse(NOTHING)).toBe(NOTHING);
});

test("jobs that leave the queue or the filter leave the selection", () => {
  const several = clicks(["b", plain], ["d", shift]);
  expect(keep(several, ["a", "c", "d"])).toEqual({ ids: ["c", "d"], anchor: "c" });
  expect(keep(several, ["a", "e"])).toEqual(only("a"));
  expect(keep(several, [])).toBe(NOTHING);
});

test("a selection that still stands comes back as it is", () => {
  const several = clicks(["b", plain], ["d", shift]);
  expect(keep(several, ORDER)).toBe(several);
  expect(keep(NOTHING, [])).toBe(NOTHING);
  expect(keep(NOTHING, ORDER)).toEqual(only("a"));
});
