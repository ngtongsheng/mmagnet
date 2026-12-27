// Which jobs of the list are selected, as in Explorer. `order` is the ids of the rows the present filter lists.

export interface Selection {
  ids: readonly string[];
  /** Where a Shift+click starts and what Esc goes back to; always one of `ids`. */
  anchor: string | undefined;
}

export const NOTHING: Selection = { ids: [], anchor: undefined };

export const only = (id: string): Selection => ({ ids: [id], anchor: id });

/** Adds or takes away one row, but never the last one. */
function toggle(selection: Selection, id: string, order: readonly string[]): Selection {
  if (!selection.ids.includes(id)) return { ids: [...selection.ids, id], anchor: id };
  const ids = selection.ids.filter((other) => other !== id);
  if (ids.length === 0) return selection;
  return keep({ ids, anchor: selection.anchor }, order);
}

/** The rows from the anchor to this one. */
function range({ anchor }: Selection, id: string, order: readonly string[]): Selection {
  const from = anchor === undefined ? -1 : order.indexOf(anchor);
  const to = order.indexOf(id);
  if (from < 0 || to < 0) return only(id);
  return { ids: order.slice(Math.min(from, to), Math.max(from, to) + 1), anchor };
}

export function clickRow(
  selection: Selection,
  id: string,
  keys: { ctrlKey: boolean; shiftKey: boolean },
  order: readonly string[],
): Selection {
  if (keys.shiftKey) return range(selection, id, order);
  return keys.ctrlKey ? toggle(selection, id, order) : only(id);
}

export function selectAll(selection: Selection, order: readonly string[]): Selection {
  if (order.length === 0) return selection;
  return keep({ ids: order, anchor: selection.anchor }, order);
}

/** Back to the anchor alone. */
export const collapse = (selection: Selection): Selection =>
  selection.anchor === undefined ? selection : only(selection.anchor);

/**
 * Drops the rows that are no longer listed. With none left, the first row is selected. The same object comes back
 * when nothing changes.
 */
export function keep(selection: Selection, order: readonly string[]): Selection {
  const ids = order.filter((id) => selection.ids.includes(id));
  if (ids.length === 0) {
    if (order.length > 0) return only(order[0]);
    return selection.ids.length === 0 ? selection : NOTHING;
  }
  const anchor = selection.anchor !== undefined && ids.includes(selection.anchor) ? selection.anchor : ids[0];
  return ids.length === selection.ids.length && anchor === selection.anchor ? selection : { ids, anchor };
}
