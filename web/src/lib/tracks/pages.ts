import type { InfiniteData } from '@tanstack/svelte-query';

type Pages = InfiniteData<{ items: { id: number }[] }>;

// One membership mask per occupied block of 32 ids. Only the bit position
// wraps at 32 bits. The block number uses the full id, even for sparse ids.
const membership = new WeakMap<unknown[], Map<number, number>>();

/**
 * A rating can move a loaded track past a cursor. Keep the first occurrence
 * in cache order, even if a whole later page is empty after filtering.
 * TanStack calls this when committing a result, never for a cancelled fetch.
 */
export function uniqueTrackPages(previous: unknown, incoming: unknown) {
  const old = previous as Pages | undefined;
  const data = incoming as Pages;
  // A local patch keeps the cursor array and never changes ids.
  if (old?.pageParams === data.pageParams) return data;

  // Transfer the index on append. A reload has a fresh chain even if the
  // cursors are identical. Never reuse the extended index for the old chain.
  let prior: Map<number, number> | undefined;
  if (old && data.pages.length === old.pages.length + 1 && data.pages[0] === old.pages[0]) {
    prior = membership.get(old.pageParams);
    membership.delete(old.pageParams);
  }
  const seen = prior ?? new Map<number, number>();
  const pages = data.pages.slice();
  for (let i = prior ? pages.length - 1 : 0; i < pages.length; i++) {
    const page = pages[i];
    const items = page.items.filter(({ id }) => {
      const block = Math.floor(id / 32);
      const bit = 1 << (id % 32);
      const mask = seen.get(block) ?? 0;
      if (mask & bit) return false;
      seen.set(block, mask | bit);
      return true;
    });
    if (items.length !== page.items.length) pages[i] = { ...page, items };
  }
  membership.set(data.pageParams, seen);
  return { ...data, pages };
}
