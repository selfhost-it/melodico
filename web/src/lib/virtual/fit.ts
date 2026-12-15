/** A column of a table that fits its columns to its width. */
export type Fitted = {
  /** The pixels the column needs, its gap included. */
  need: number;
  /** When the table is too narrow for every column: the lower, the sooner it shows; none, always. */
  rank?: number;
};

/**
 * Which columns show in `width` pixels: those without a rank, then the others by rank while they fit.
 * A column that does not fit leaves its room to the next ones. Answers a flag per column, in their order.
 */
export function fitColumns(columns: readonly Fitted[], width: number): boolean[] {
  const shown = columns.map((c) => c.rank === undefined);
  let left = width - columns.reduce((sum, c) => sum + (c.rank === undefined ? c.need : 0), 0);
  const ranked = columns
    .map((c, i) => ({ ...c, i }))
    .filter((c) => c.rank !== undefined)
    .sort((a, b) => a.rank! - b.rank!);
  for (const c of ranked) {
    if (c.need > left) continue;
    shown[c.i] = true;
    left -= c.need;
  }
  return shown;
}
