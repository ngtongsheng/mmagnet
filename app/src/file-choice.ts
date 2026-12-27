// What a file list says about the ticked files: which start ticked, their sum and the words of the button.

import type { JunkReason, OfferedFile } from "./api.ts";
import { formatSize } from "./job-view.ts";

/** Longer lists get a first row that ticks all of them or none. */
export const ALL_ROW_OVER = 10;

/** A new torrent starts with its allowlisted files that are not likely junk, a job with its present choice. */
export const startTicks = (files: OfferedFile[], picked?: number[]): ReadonlySet<number> =>
  new Set(picked ?? files.filter((file) => file.allowlisted && !file.junk).map((file) => file.index));

const JUNK_WORDS: Record<JunkReason, string> = {
  sample: "sample",
  promo: "promo",
  link: "web link",
  info: "info file",
  "read-me": "read-me",
  "tiny-video": "tiny video",
};

export const junkLabel = (reason: JunkReason): string => `Likely junk, ${JUNK_WORDS[reason]}`;

export function flip(ticked: ReadonlySet<number>, index: number): ReadonlySet<number> {
  const next = new Set(ticked);
  if (!next.delete(index)) next.add(index);
  return next;
}

export const allTicked = (files: OfferedFile[], ticked: ReadonlySet<number>): boolean =>
  files.every((file) => ticked.has(file.index));

export const flipAll = (files: OfferedFile[], ticked: ReadonlySet<number>): ReadonlySet<number> =>
  new Set(allTicked(files, ticked) ? [] : files.map((file) => file.index));

/** The ticked files, as the worker takes them. */
export const pickedFiles = (files: OfferedFile[], ticked: ReadonlySet<number>): number[] =>
  files.filter((file) => ticked.has(file.index)).map((file) => file.index);

export const totalSize = (files: OfferedFile[]): number => files.reduce((sum, file) => sum + file.size, 0);

/** "412 GB free" */
export const freeText = (bytes: number): string => `${formatSize(bytes).replace(".0 GB", " GB")} free`;

/** "691 MB of 696 MB, 412 GB free" */
export function choiceSummary(files: OfferedFile[], ticked: ReadonlySet<number>, freeBytes: number | null): string {
  const picked = totalSize(files.filter((file) => ticked.has(file.index)));
  const sum = `${formatSize(picked)} of ${formatSize(totalSize(files))}`;
  if (freeBytes === null) return sum;
  return `${sum}, ${freeText(freeBytes)}`;
}

export const downloadLabel = (count: number): string => `Download ${count} ${count === 1 ? "file" : "files"}`;
