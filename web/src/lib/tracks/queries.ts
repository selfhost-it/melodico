import { createInfiniteQuery, createQuery } from '@tanstack/svelte-query';
import { api, keys } from '../api';
import type { TracksQuery } from './filters';

/** Tracks per request: the most GET /api/tracks gives. */
const PAGE = 500;

/** The tracks of `query`, page after page: `fetchNextPage` loads the next one. */
export function trackList(query: () => TracksQuery) {
  return createInfiniteQuery(() => {
    const q = query();
    return {
      // Not under keys.tracks: a rating or a favorite patches it instead (api/queries.ts).
      queryKey: [...keys.trackList, q],
      queryFn: async ({ pageParam }: { pageParam: string | undefined }) =>
        (
          await api.GET('/api/tracks', {
            params: { query: { ...q, limit: PAGE, cursor: pageParam } }
          })
        ).data!,
      initialPageParam: undefined as string | undefined,
      getNextPageParam: (last: { next?: string | null }) => last.next ?? undefined
    };
  });
}

/** How many tracks `query` has: the counts of the filter chips. */
export function trackCount(query: () => TracksQuery) {
  return createQuery(() => {
    const q = query();
    return {
      queryKey: [...keys.tracks, 'count', q],
      queryFn: async () =>
        (await api.GET('/api/tracks', { params: { query: { ...q, limit: 1 } } })).data!.total
    };
  });
}
