// The review of several torrents: which rows are ticked, what each one says and what the button does. A row follows
// what its file list says until the user ticks or unticks it.

import type { Added, EntryOffer, Pick, SeveralPreview } from "./api.ts";
import { freeText, pickedFiles, startTicks, totalSize } from "./file-choice.ts";
import { formatSize } from "./job-view.ts";
import type { Listed } from "./list-several.ts";

export interface Row {
  entry: number;
  /** From a stranger. The file list brings a better one. */
  name: string;
  listed?: Listed;
  /** The user's own tick. Missing while the row follows its default. */
  own?: boolean;
  /** The files chosen by the user. Missing for the default ones. */
  chosen?: number[];
  /** Why adding it failed. */
  refused?: string;
}

/** A remark on a row: a tag for a repeat, the reason it failed, or a few words. */
export type Note = { kind: "tag" | "problem" | "words"; text: string };

/** A row as it is shown. */
export interface RowView {
  entry: number;
  name: string;
  note: Note | undefined;
  /** Of the files that would be added. Missing without a file list. */
  size: string | undefined;
  ticked: boolean;
  /** It cannot be ticked. */
  locked: boolean;
  /** The file list is still asked for. */
  waiting: boolean;
  /** The file list to choose from, and what is picked of it. Missing while there is nothing to choose. */
  choice: { offer: EntryOffer; picked: number[] } | undefined;
}

export const startRows = (entries: SeveralPreview["entries"]): Row[] => entries.map((entry) => ({ ...entry }));

const change = (rows: Row[], entry: number, changes: Partial<Row>): Row[] =>
  rows.map((row) => (row.entry === entry ? { ...row, ...changes } : row));

export const listRow = (rows: Row[], entry: number, listed: Listed): Row[] => change(rows, entry, { listed });

export const tickRow = (rows: Row[], entry: number, own: boolean): Row[] => change(rows, entry, { own });

export const chooseFiles = (rows: Row[], entry: number, chosen: number[]): Row[] => change(rows, entry, { chosen });

const offerOf = (row: Row) => (row.listed && "offer" in row.listed ? row.listed.offer : undefined);

const listProblem = (row: Row) => (row.listed && "problem" in row.listed ? row.listed.problem : undefined);

const pickedOf = (row: Row, offer: EntryOffer) => row.chosen ?? pickedFiles(offer.files, startTicks(offer.files));

function view(row: Row, rows: Row[]): RowView {
  const offer = offerOf(row);
  const problem = row.refused ?? listProblem(row);
  const picked = offer ? pickedOf(row, offer) : [];
  const repeat = offer?.repeat;
  // The other one is added instead, or was. Only if its list failed is this one as good as any.
  const other = offer?.twin === undefined ? undefined : rows.find(({ entry }) => entry === offer.twin);
  const twin = offer?.twin !== undefined && (other === undefined || listProblem(other) === undefined);
  const locked =
    problem !== undefined || repeat?.unfinished === true || twin || (offer !== undefined && picked.length === 0);

  let note: Note | undefined;
  if (problem !== undefined) note = { kind: "problem", text: problem };
  else if (!offer) note = { kind: "words", text: "Getting the list" };
  else if (repeat) {
    note = { kind: "tag", text: repeat.unfinished || repeat.held ? "In the list" : "Already downloaded" };
  } else if (twin) note = { kind: "tag", text: "In the list" };
  else if (picked.length < offer.files.length) {
    note = { kind: "words", text: `${picked.length} of ${offer.files.length} files` };
  }

  return {
    entry: row.entry,
    name: offer?.name ?? row.name,
    note,
    size: offer && formatSize(totalSize(offer.files.filter(({ index }) => picked.includes(index)))),
    ticked: !locked && (row.own ?? !(repeat || twin)),
    locked,
    waiting: !offer && problem === undefined,
    choice: offer && problem === undefined && !repeat?.unfinished && !twin ? { offer, picked } : undefined,
  };
}

export const viewRows = (rows: Row[]): RowView[] => rows.map((row) => view(row, rows));

/** "14.1 GB, 412 GB free": the ticked files, as far as their lists are here. */
export function reviewSummary(rows: Row[]): string {
  let sum = 0;
  let free: number | null = null;
  for (const row of rows) {
    const offer = offerOf(row);
    if (!offer) continue;
    free = offer.freeBytes ?? free;
    if (!view(row, rows).ticked) continue;
    const picked = pickedOf(row, offer);
    sum += totalSize(offer.files.filter(({ index }) => picked.includes(index)));
  }
  return free === null ? formatSize(sum) : `${formatSize(sum)}, ${freeText(free)}`;
}

export function downloadButton(rows: Row[]): { label: string; off: boolean } {
  const ticked = viewRows(rows).filter((row) => row.ticked);
  return {
    label: ticked.length === 0 ? "Download" : `Download ${ticked.length}`,
    off: ticked.length === 0 || ticked.some((row) => row.waiting),
  };
}

/** What to add: the ticked rows with their files. */
export const picks = (rows: Row[]): Pick[] =>
  viewRows(rows).flatMap((row) => (row.ticked && row.choice ? [{ entry: row.entry, files: row.choice.picked }] : []));

/**
 * The rows that stay after adding: the added ones are gone, the failed ones say why. `first` is the first new job, and
 * `done` says that nothing failed.
 */
export function afterAdding(rows: Row[], added: Added[]): { rows: Row[]; first: string | undefined; done: boolean } {
  const outcome = new Map(added.map((one) => [one.entry, one]));
  const left = rows.flatMap((row) => {
    const one = outcome.get(row.entry);
    if (!one) return [row];
    return "id" in one ? [] : [{ ...row, refused: one.problem }];
  });
  const [first] = added.flatMap((one) => ("id" in one ? [one.id] : []));
  return { rows: left, first, done: added.every((one) => "id" in one) };
}

export const reviewTitle = (count: number): string => `Add ${count} ${count === 1 ? "download" : "downloads"}`;

/** How much of what was handed over is no torrent. */
export const leftOutLine = (count: number): string =>
  count === 1 ? "1 left out, not a torrent" : `${count} left out, not torrents`;
