import { InfiniteQueryObserver, QueryClient } from '@tanstack/svelte-query';
import { expect, it, vi } from 'vitest';
import { keys, patchTrackLists } from '../api/queries';
import { uniqueTrackPages } from './pages';
import { TrackRows } from './rows';

it('keeps the first id, including across empty pages and sparse blocks above 32 bits', () => {
  const high = 2 ** 40 + 31;
  const first = { items: [{ id: 31 }, { id: 32 }, { id: high }] };
  const pageParams = [undefined, 'a', 'b'];
  const pages = [first, { items: [{ id: 31 }] }, { items: [{ id: high }, { id: 33 }] }];
  const chain = uniqueTrackPages(undefined, { pages, pageParams });
  expect(chain.pageParams).toBe(pageParams);
  expect(chain.pages[0]).toBe(first);
  expect(chain.pages[1].items).toEqual([]);
  const rows = new TrackRows(chain.pages);
  expect(rows.selected(new Set([31, 33]))).toEqual([{ id: 31 }, { id: 33 }]);
  expect(rows.slice(0, 500).map((row) => row.id)).toEqual([31, 32, high, 33]);
  expect(pages[1].items).toHaveLength(1);
});

it('inspects just the appended page after an edit and rebuilds membership on reload', () => {
  const first = uniqueTrackPages(undefined, {
    pages: [{ items: [{ id: 1 }] }],
    pageParams: [undefined]
  });
  const updated = { items: [{ id: 1, rating: 1 }] };
  const inspect = vi.spyOn(updated.items, 'filter');
  const patched = uniqueTrackPages(first, { ...first, pages: [updated] });
  const second = { items: [{ id: 1 }, { id: 2 }] };
  const pageParams = [undefined, 'a'];
  const appended = uniqueTrackPages(patched, { pages: [updated, second], pageParams });
  expect(appended.pages[0]).toBe(updated);
  expect(inspect).not.toHaveBeenCalled();
  expect(appended.pages[1].items).toEqual([{ id: 2 }]);
  const fresh = { pages: [second, { items: [{ id: 3 }] }], pageParams: pageParams.slice() };
  expect(uniqueTrackPages(appended, fresh)).toEqual(fresh);
});

it('a cancelled append does not consume ids or affect a reset of the same key', async () => {
  const client = new QueryClient();
  const queryKey = [...keys.trackList, { sort: 'rating' }];
  const stale = Promise.withResolvers<void>();
  let block = true;
  const observer = new InfiniteQueryObserver(client, {
    queryKey,
    structuralSharing: uniqueTrackPages,
    initialPageParam: 0,
    getNextPageParam: () => 1,
    queryFn: async ({ pageParam }) => {
      if (pageParam && block) await stale.promise;
      return { items: (pageParam ? [1, 2] : [1]).map((id) => ({ id, rating: 5 })) };
    }
  });
  await observer.refetch();
  const request = observer.fetchNextPage();
  await client.cancelQueries({ queryKey });
  stale.resolve();
  await request;
  block = false;
  patchTrackLists(client, { kind: 'track', id: 1, rating: 1 });
  await observer.fetchNextPage();
  patchTrackLists(client, { kind: 'track', id: 1, rating: 2 });
  const pages = () => observer.getCurrentResult().data?.pages;
  expect(client.getQueryData(queryKey)).toEqual({
    pageParams: [0, 1],
    pages: [{ items: [{ id: 1, rating: 2 }] }, { items: [{ id: 2, rating: 5 }] }]
  });
  await client.resetQueries({ queryKey });
  await observer.refetch();
  expect(pages()).toEqual([{ items: [{ id: 1, rating: 5 }] }]);
  client.clear();
});
