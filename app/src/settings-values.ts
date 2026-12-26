// The numbers of the Settings dialog: their steps and limits, and what typed text means.

import type { Read, TypingRules } from "@ngtongsheng/design-system";

/** The library holds them as 32-bit numbers. */
const MOST = 4_294_967_295;

/** Steps of 10 up to 100, then of 50, never below `least`. */
export function stepUpload(value: number, direction: 1 | -1, least: number): number {
  const fine = direction === 1 ? value < 100 : value <= 100;
  const step = fine ? 10 : 50;
  const next = direction === 1 ? (Math.floor(value / step) + 1) * step : (Math.ceil(value / step) - 1) * step;
  return Math.min(Math.max(next, least), MOST);
}

export const stepActive = (value: number, direction: 1 | -1): number => Math.min(Math.max(value + direction, 1), MOST);

export const uploadText = (value: number) => `${value} KB/s`;

/** Null is no limit. */
export const downloadText = (value: number | null) => (value === null ? "None" : uploadText(value));

/** None, 100, 250, 500, then doubling. */
export function stepDownload(value: number | null, direction: 1 | -1): number | null {
  const steps = [100, 250, 500];
  while (steps[steps.length - 1] < (value ?? 0)) steps.push(steps[steps.length - 1] * 2);
  if (direction === -1) return steps.filter((step) => value !== null && step < value).pop() ?? null;
  if (value === null) return steps[0];
  return Math.min(steps.find((step) => step > value) ?? steps[steps.length - 1] * 2, MOST);
}

/** Null for an empty field or "None"; undefined if it is no limit and no number from `least`. */
export function readDownload(typed: string, least: number): number | null | undefined {
  return /^\s*(?:none)?\s*$/i.test(typed) ? null : readNumber(typed, least);
}

/** The number in what was typed, with or without its unit; undefined if it is none or below `least`. */
export function readNumber(typed: string, least: number): number | undefined {
  const digits = /^\s*(\d+)\s*(?:kb\/s)?\s*$/i.exec(typed)?.[1];
  const value = Number(digits);
  return digits !== undefined && value >= least && value <= MOST ? value : undefined;
}

const read = <V>(value: V | undefined, error: string): Read<V> =>
  value === undefined ? { ok: false, error } : { ok: true, value };

/** The library greys a button for null; at an end the steps above give the same number back. */
const moved = (from: number, next: number) => (next === from ? null : next);

/** `set` is the value that is set: a step from a text that cannot be read starts there. */
export const uploadRules = (least: number, set: number): TypingRules<number> => ({
  read: (text) => read(readNumber(text, least), `The upload limit is a number from ${least} KB/s.`),
  step: (text, direction) => {
    const from = readNumber(text, least) ?? set;
    return moved(from, stepUpload(from, direction, least));
  },
});

export const activeRules = (set: number): TypingRules<number> => ({
  read: (text) => read(readNumber(text, 1), "Downloads at once is a number from 1."),
  step: (text, direction) => {
    const from = readNumber(text, 1) ?? set;
    return moved(from, stepActive(from, direction));
  },
});

/** The limit is wrapped, because the library's null is "nothing that way" and Magnet's is "no limit". */
export const downloadRules = (least: number, set: number | null): TypingRules<{ kbps: number | null }> => ({
  read: (text) => {
    const kbps = readDownload(text, least);
    return read(
      kbps === undefined ? undefined : { kbps },
      `The download limit is None or a number from ${least} KB/s.`,
    );
  },
  step: (text, direction) => {
    const typed = readDownload(text, least);
    const from = typed === undefined ? set : typed;
    const kbps = stepDownload(from, direction);
    return kbps === from ? null : { kbps };
  },
});
