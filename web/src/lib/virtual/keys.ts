/** The tab stop: the active item when it lies in [first, end), else the first one rendered. */
export function tabStop(active: number, first: number, end: number): number {
  return active >= first && active < end ? active : first;
}

/** The item index of the element that took the focus, from its closest `data-index`. */
export function focusedIndex(e: FocusEvent): number | null {
  const at = (e.target as Element).closest('[data-index]')?.getAttribute('data-index');
  return at == null ? null : Number(at);
}

/**
 * Where a key moves the focus in a list of `count` items laid out in rows of `cols` (1 for a table), with
 * `pageRows` rows on screen. Null when the key does not move it.
 */
export function nextIndex(
  key: string,
  index: number,
  count: number,
  cols: number,
  pageRows: number
): number | null {
  if (count === 0) return null;
  const last = count - 1;
  const lastRow = Math.floor(last / cols);
  const row = Math.floor(index / cols);
  const page = Math.max(1, pageRows) * cols;
  switch (key) {
    case 'ArrowRight':
      return cols === 1 ? null : Math.min(index + 1, last);
    case 'ArrowLeft':
      return cols === 1 ? null : Math.max(index - 1, 0);
    case 'ArrowDown':
      // From the row above a shorter last row, go to its last item.
      return row < lastRow ? Math.min(index + cols, last) : index;
    case 'ArrowUp':
      return index >= cols ? index - cols : index;
    case 'PageDown':
      return row < lastRow ? Math.min(index + page, last) : index;
    case 'PageUp':
      return index >= page ? index - page : index % cols;
    case 'Home':
      return 0;
    case 'End':
      return last;
    default:
      return null;
  }
}
