/** A view of the pages in cursor order, with one offset per page. Pages can be short. */
export class TrackRows<T extends { id: number }> {
  readonly length: number;
  private readonly ends: number[];

  constructor(private readonly pages: readonly { items: readonly T[] }[]) {
    let count = 0;
    this.ends = pages.map(({ items }) => (count += items.length));
    this.length = count;
  }

  at(index: number): T | undefined {
    if (index < 0 || index >= this.length) return undefined;
    let lo = 0;
    let hi = this.ends.length;
    while (lo < hi) {
      const mid = Math.floor((lo + hi) / 2);
      if (index < this.ends[mid]) hi = mid;
      else lo = mid + 1;
    }
    return this.pages[lo].items[index - (this.ends[lo - 1] ?? 0)];
  }

  /** Only materialize the tracks going to the queue. */
  slice(start: number, end: number): T[] {
    const tracks: T[] = [];
    for (let i = start; i < Math.min(end, this.length); i++) tracks.push(this.at(i)!);
    return tracks;
  }

  *[Symbol.iterator]() {
    for (const page of this.pages) yield* page.items;
  }

  /** The selection bar and its actions use list order, including after a sort. */
  selected(ids: ReadonlySet<number>): T[] {
    const picked: T[] = [];
    if (!ids.size) return picked;
    for (const { items } of this.pages) {
      for (const track of items) {
        if (ids.has(track.id)) picked.push(track);
        if (picked.length === ids.size) return picked;
      }
    }
    return picked;
  }
}
