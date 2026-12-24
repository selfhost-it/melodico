/**
 * The tracks the user selected on the Tracks page, by id, and the row a range starts from:
 * the last row clicked or toggled.
 */
export type Selection = { ids: ReadonlySet<number>; anchor: { id: number; index: number } | null };
type Row = { id: number };
type Rows = Pick<readonly Row[], 'length' | 'at'> & Iterable<Row>;

export const noSelection: Selection = { ids: new Set(), anchor: null };

/** A plain click on a row: that row alone. */
export function only(rows: Rows, index: number): Selection {
  const id = rows.at(index)!.id;
  return { ids: new Set([id]), anchor: { id, index } };
}

/** Ctrl/⌘+click, the checkbox or Space on it: the row in or out, the others as they are. */
export function toggle(selection: Selection, rows: Rows, index: number): Selection {
  const ids = new Set(selection.ids);
  const id = rows.at(index)!.id;
  if (ids.has(id)) ids.delete(id);
  else ids.add(id);
  return { ids, anchor: { id, index } };
}

// A refetch may move the anchor to another page. Usually its index still works,
// or it is the focused row. Search only when both positions miss.
function start(anchor: Selection['anchor'], rows: Rows, from: number) {
  if (anchor) {
    if (rows.at(anchor.index)?.id === anchor.id) return anchor;
    if (rows.at(from)?.id !== anchor.id) {
      let index = 0;
      for (const row of rows) {
        if (row.id === anchor.id) return { id: row.id, index };
        index++;
      }
    }
  }
  return { id: rows.at(from)!.id, index: from };
}

/**
 * Shift+click or Shift+arrows: the rows from the anchor to `index`, instead of the selection, or on top
 * of it with `add` (Ctrl/⌘+Shift+click). Without an anchor the range starts at `from`.
 */
export function range(
  selection: Selection,
  rows: Rows,
  index: number,
  { add = false, from = index }: { add?: boolean; from?: number } = {}
): Selection {
  const anchor = start(selection.anchor, rows, Math.min(from, rows.length - 1));
  const ids = new Set(add ? selection.ids : []);
  for (let i = Math.min(anchor.index, index); i <= Math.max(anchor.index, index); i++) {
    ids.add(rows.at(i)!.id);
  }
  return { ids, anchor };
}

/**
 * A click on row `index`: with Shift the range from the anchor, with `keep` (Ctrl/⌘ or the checkbox)
 * the row in or out, else that row alone.
 */
export function click(
  selection: Selection,
  rows: Rows,
  index: number,
  { shift = false, keep = false }: { shift?: boolean; keep?: boolean } = {}
): Selection {
  if (shift) return range(selection, rows, index, { add: keep });
  return keep ? toggle(selection, rows, index) : only(rows, index);
}

/** The header checkbox: every row loaded, or none when all of them are in already. */
export function all(selection: Selection, rows: Rows): Selection {
  const ids = new Set<number>();
  let every = rows.length > 0 && selection.ids.size >= rows.length;
  for (const row of rows) {
    ids.add(row.id);
    every &&= selection.ids.has(row.id);
  }
  return every ? noSelection : { ids, anchor: selection.anchor };
}
