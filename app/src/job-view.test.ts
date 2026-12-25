import { expect, test } from "vitest";
import { type Cause, type Job, type JobState, parseQueue } from "./api.ts";
import { chosenJob, countJobs, type Filter, formatSize, formatSpeed, formatTimeLeft, jobRow } from "./job-view.ts";

/** As an older worker answers: no cause, peers, reached or check. */
const BARE: Job = {
  id: "a",
  name: "film",
  infoHash: "0123456789abcdef0123456789abcdef01234567",
  state: "queued",
  paused: false,
  detail: null,
  waiting: null,
  cause: null,
  peers: null,
  progress: null,
  reached: null,
  files: [],
  check: null,
  torrent: null,
  web: false,
};
const job = (changes: Partial<Job>): Job => ({ ...BARE, ...changes });
const held = (index: number) =>
  ({ index, name: `${index}.exe`, size: 1, state: "held", reason: "not-allowlisted", detail: "exe" }) as const;

test.each<[JobState, Filter | null, string, string | undefined]>([
  ["queued", null, "idle", "list"],
  ["fetching", "downloading", "downloading", undefined],
  ["downloading", "downloading", "downloading", undefined],
  ["checking", "checking", "checking", undefined],
  ["held", "held", "held", undefined],
  ["done", "done", "done", undefined],
  ["rejected", null, "idle", "close"],
  ["failed", null, "idle", "close"],
  ["cancelled", null, "idle", "close"],
])("a %s job has its tone, icon and filter", (state, filter, tone, icon) => {
  const one = job({ state });
  expect(jobRow(one)).toMatchObject({ tone, icon });
  expect(countJobs([one], "all")).toBe(1);
  for (const other of ["downloading", "checking", "held", "done"] as const) {
    expect(countJobs([one], other)).toBe(other === filter ? 1 : 0);
  }
});

test.each<[JobState, string]>([
  ["checking", "Checking"],
  ["done", "In Downloads"],
  ["rejected", "Rejected"],
  ["failed", "Failed"],
  ["cancelled", "Cancelled"],
])("a %s job says so", (state, text) => {
  expect(jobRow(job({ state, waiting: "a sentence", cause: "no-slot" }))).toMatchObject({ text, strong: false });
});

test("a held job counts its held files", () => {
  const files = (count: number) => Array.from({ length: count }, (_, index) => held(index));
  expect(jobRow(job({ state: "held", files: files(1) })).text).toBe("1 file held");
  expect(jobRow(job({ state: "held", files: files(2) })).text).toBe("2 files held");
});

test.each<[Cause, string]>([
  ["paused", "Paused"],
  ["disk-full", "Disk full"],
  ["network-held", "Waiting for VPN"],
  ["no-slot", "Waiting for a slot"],
  ["file-list", "Getting files"],
  ["disk-check", "Checking disk"],
  ["no-peers", "No peers yet"],
  ["no-answer", "No peer answers"],
  ["no-complete-copy", "No peer has the rest"],
  ["peers-silent", "Peers send nothing"],
])("the cause %s reads %s", (cause, text) => {
  const progress = { doneBytes: 1, totalBytes: 4, bytesPerSecond: 0 };
  expect(jobRow(job({ state: "downloading", cause, waiting: "a sentence", progress }))).toMatchObject({
    text,
    strong: false,
    time: undefined,
    progress: 0.25,
  });
});

test("speed and time left show while bytes come", () => {
  const progress = { doneBytes: 3.782e9, totalBytes: 6.1e9, bytesPerSecond: 11.4e6 };
  expect(jobRow(job({ state: "downloading", progress }))).toMatchObject({
    text: "11.4 MB/s",
    strong: true,
    time: "3 min",
    progress: 0.62,
  });
});

test("only a job that moved and can go on has a bar", () => {
  const reached = { doneBytes: 71, totalBytes: 100 };
  expect(jobRow(job({ paused: true, cause: "paused", reached })).progress).toBe(0.71);
  expect(jobRow(job({ paused: true, cause: "paused", reached })).icon).toBeUndefined();
  expect(jobRow(job({ reached: { doneBytes: 0, totalBytes: 0 } })).progress).toBeUndefined();
  const progress = { doneBytes: 100, totalBytes: 100, bytesPerSecond: 5 };
  expect(jobRow(job({ state: "checking", progress }))).toMatchObject({ text: "Checking", progress: undefined });
});

test("a job without a name shows the start of its info hash", () => {
  expect(jobRow(job({ name: null })).name).toBe("01234567");
});

test("an answer without the new fields shows the worker's sentence", () => {
  const queue = parseQueue({ jobs: [job({ waiting: "paused until you resume it", paused: true })], vpn: VPN });
  expect(jobRow(queue.jobs[0])).toMatchObject({ text: "paused until you resume it", progress: undefined });
  expect(jobRow(job({ state: "downloading" })).text).toBe("");
});
const VPN = { adapter: null, state: "open" };

test("the chosen job stays by id, else the first is chosen", () => {
  const jobs = [job({ id: "a" }), job({ id: "b" })];
  expect(chosenJob(jobs, "b")?.id).toBe("b");
  expect(chosenJob(jobs, "gone")?.id).toBe("a");
  expect(chosenJob(jobs, undefined)?.id).toBe("a");
  expect(chosenJob([], "a")).toBeUndefined();
});

test("sizes and speeds are decimal", () => {
  expect([512, 42_000, 691e6, 999.7e6, 6.1e9].map(formatSize)).toEqual([
    "512 B",
    "42 KB",
    "691 MB",
    "1.0 GB",
    "6.1 GB",
  ]);
  expect([0, 40_000, 2.1e6].map(formatSpeed)).toEqual(["0 MB/s", "40 KB/s", "2.1 MB/s"]);
});

test("time left", () => {
  expect([0, 59, 60, 2460, 3599, 7200, 86_399, 260_000].map(formatTimeLeft)).toEqual([
    "<1 min",
    "<1 min",
    "1 min",
    "41 min",
    "1 h",
    "2 h",
    "1 d",
    "3 d",
  ]);
});
