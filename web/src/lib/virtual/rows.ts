/** A row on screen: its index in the list and its top in px. */
export type RowSlot = { index: number; start: number };

/**
 * The rows of a list of `count` rows of `rowHeight` px that a viewport `height` px high shows from
 * `scrollTop`, with `overscan` more on each side. O(rows on screen): a longer list costs nothing more,
 * where TanStack Virtual measures every row again each time the count grows.
 */
export function rowWindow(
  scrollTop: number,
  height: number,
  rowHeight: number,
  count: number,
  overscan: number
): RowSlot[] {
  // A list that got shorter shows its end until the scroll position follows.
  const top = Math.max(0, Math.min(scrollTop, count * rowHeight - height));
  const first = Math.max(0, Math.floor(top / rowHeight) - overscan);
  const end = Math.min(count, Math.ceil((top + height) / rowHeight) + overscan);
  const slots: RowSlot[] = [];
  for (let index = first; index < end; index++) slots.push({ index, start: index * rowHeight });
  return slots;
}
