/** A timed line starts at this millisecond. A plain text has no timestamps. */
type Timestamp = { start?: number | null };

/** Last line starting at or before the player's time, including after a backward seek. */
export function currentLine(lines: readonly Timestamp[], seconds: number): number {
  const ms = Math.round(seconds * 1000);
  let left = 0;
  let right = lines.length;
  while (left < right) {
    const mid = Math.floor((left + right) / 2);
    const start = lines[mid].start;
    if (start != null && start <= ms) left = mid + 1;
    else right = mid;
  }
  return left - 1;
}
