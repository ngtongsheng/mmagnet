import { expect, test } from "vitest";
import { parseClick, parseDrag, parsePreview, parseQueue, parseReadError } from "./api.ts";
import sample from "./queue-sample.json";

test("a real answer comes through unchanged", () => {
  expect(parseQueue(sample)).toEqual(sample);
});

test("a held VPN lock keeps its reason", () => {
  const vpn = { adapter: "WireGuard", state: "held", reason: "not connected" };
  expect(parseQueue({ jobs: [], vpn })).toEqual({ jobs: [], vpn });
});

test("an older worker gives no VPN state", () => {
  expect(parseQueue({ jobs: [], vpn: null })).toEqual({ jobs: [], vpn: null });
});

test("a drag says no more than the name of the one file", () => {
  expect(parseDrag({ file: "a.torrent", path: "C:/a.torrent" })).toEqual({ file: "a.torrent" });
  expect(parseDrag({ file: null })).toEqual({ file: null });
  expect(parseDrag(null)).toBeNull();
  expect(() => parseDrag({ file: 1 })).toThrow('"file"');
});

test("a click says no more than its number, its kind and why it is refused", () => {
  const click = { number: 2, magnet: false, refused: "Refused: not a magnet link.", deliberate: true };
  expect(parseClick(click)).toEqual(click);
  expect(parseClick(null)).toBeNull();
  expect(() => parseClick({ ...click, magnet: "magnet:?x" })).toThrow('"magnet"');
});

test("a failed read keeps its kind, and anything else is no worker error", () => {
  const gone = { kind: "worker", message: "Cannot read the queue: gone" };
  expect(parseReadError(gone)).toEqual(gone);
  expect(parseReadError(new Error("unreadable"))).toEqual({ kind: "other", message: "unreadable" });
  expect(parseReadError("no such command")).toEqual({ kind: "other", message: "no such command" });
});

test.each([
  ["queue", null],
  ["jobs", { ...sample, jobs: {} }],
  ["job state", { ...sample, jobs: [{ ...sample.jobs[0], state: "sleeping" }] }],
  ["name", { ...sample, jobs: [{ ...sample.jobs[0], name: 7 }] }],
  ["cause", { ...sample, jobs: [{ ...sample.jobs[0], cause: "bored" }] }],
  ["VPN state", { ...sample, vpn: { adapter: null } }],
])("a wrong %s is refused by name", (field, answer) => {
  expect(() => parseQueue(answer)).toThrow(`"${field}"`);
});

test("the preview of a web download is its own kind and holds no link", () => {
  const found = { kind: "web", token: 2, name: "a.pdf", size: 7, allowlisted: false };
  expect(parsePreview({ ...found, url: "https://example.org/a.pdf" })).toEqual(found);
});
