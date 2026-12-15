/** How many cells of at least `min` pixels fit in `width`, with `gap` between them; at least one. */
export function columnsFor(width: number, min: number, gap: number): number {
  return Math.max(1, Math.floor((width + gap) / (min + gap)));
}
