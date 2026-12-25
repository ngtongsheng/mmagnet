import { expect, test } from "vitest";
import { parseQueue } from "./api.ts";
import sample from "./queue-sample.json";

test("a real answer comes through unchanged", () => {
  expect(parseQueue(sample)).toEqual(sample);
});

test("a held VPN lock keeps its reason", () => {
  const vpn = { adapter: "WireGuard", state: "held", reason: "not connected" };
  expect(parseQueue({ jobs: [], vpn })).toEqual({ jobs: [], vpn });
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
