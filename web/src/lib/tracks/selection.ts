/**
 * The tracks the user selected on the Tracks page, by id, and the row a range starts from:
 * the last row clicked or toggled.
 */
export type Selection = { ids: ReadonlySet<number>; anchor: number | null };
type Row = { id: number };

export const noSelection: Selection = { ids: new Set(), anchor: null };

/** A plain click on a row: that row alone. */
export function only(rows: readonly Row[], index: number): Selection {
  return { ids: new Set([rows[index].id]), anchor: index };
}

/** Ctrl/⌘+click, the checkbox or Space on it: the row in or out, the others as they are. */
export function toggle(selection: Selection, rows: readonly Row[], index: number): Selection {
  const ids = new Set(selection.ids);
  const id = rows[index].id;
  if (ids.has(id)) ids.delete(id);
  else ids.add(id);
  return { ids, anchor: index };
}

/**
 * Shift+click or Shift+arrows: the rows from the anchor to `index`, instead of the selection, or on top
 * of it with `add` (Ctrl/⌘+Shift+click). Without an anchor the range starts at `from`.
 */
export function range(
  selection: Selection,
  rows: readonly Row[],
  index: number,
  { add = false, from = index }: { add?: boolean; from?: number } = {}
): Selection {
  const anchor = Math.min(selection.anchor ?? from, rows.length - 1);
  const ids = new Set(add ? selection.ids : []);
  for (let i = Math.min(anchor, index); i <= Math.max(anchor, index); i++) ids.add(rows[i].id);
  return { ids, anchor };
}

/**
 * A click on row `index`: with Shift the range from the anchor, with `keep` (Ctrl/⌘ or the checkbox)
 * the row in or out, else that row alone.
 */
export function click(
  selection: Selection,
  rows: readonly Row[],
  index: number,
  { shift = false, keep = false }: { shift?: boolean; keep?: boolean } = {}
): Selection {
  if (shift) return range(selection, rows, index, { add: keep });
  return keep ? toggle(selection, rows, index) : only(rows, index);
}

/** The header checkbox: every row loaded, or none when all of them are in already. */
export function all(selection: Selection, rows: readonly Row[]): Selection {
  if (rows.length > 0 && rows.every((r) => selection.ids.has(r.id))) return noSelection;
  return { ids: new Set(rows.map((r) => r.id)), anchor: selection.anchor };
}
