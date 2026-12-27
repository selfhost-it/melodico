/** A fresh number for a page saving a book or the music queue. */
export function playbackId(): number {
  const [high, low] = crypto.getRandomValues(new Uint32Array(2));
  return (high & 0x1fffff) * 2 ** 32 + low;
}

let id: number | undefined;

/** The number of this page, independent of the other tabs and gone with it. */
export function pageId(): number {
  return (id ??= playbackId());
}
