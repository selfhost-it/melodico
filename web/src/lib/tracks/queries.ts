import { createInfiniteQuery, createQuery, focusManager } from '@tanstack/svelte-query';
import { api, keys, queryClient } from '../api';
import type { TracksQuery } from './filters';
import { uniqueTrackPages } from './pages';

/** Tracks per request: the most GET /api/tracks gives. */
const PAGE = 500;

/** The tracks of `query`, page after page: `fetchNextPage` loads the next one. */
export function trackList(query: () => TracksQuery, enabled: () => boolean) {
  return createInfiniteQuery(() => {
    const q = query();
    return {
      enabled: enabled(),
      // Not under keys.tracks: a rating or a favorite patches it instead (api/queries.ts).
      queryKey: [...keys.trackList, q],
      // A stale sort or filter would show its old rows while refetching every page.
      // Keep every cursor while the view uses it, then start fresh on the next visit.
      gcTime: 0,
      // Preserve untouched pages without a deep comparison of every track on reload.
      structuralSharing: uniqueTrackPages,
      queryFn: async ({
        pageParam,
        signal
      }: {
        pageParam: string | undefined;
        signal: AbortSignal;
      }) =>
        (
          await api.GET('/api/tracks', {
            signal,
            params: { query: { ...q, limit: PAGE, cursor: pageParam } }
          })
        ).data!,
      initialPageParam: undefined as string | undefined,
      getNextPageParam: (last: { next?: string | null }) => last.next ?? undefined
    };
  });
}

/**
 * "Casuale": 500 tracks drawn from the whole list of `query` as it is now, not from the pages loaded, in
 * its order: the queue shows it again when shuffle goes off.
 */
export async function drawTracks(query: TracksQuery) {
  const { data } = await api.GET('/api/tracks', {
    params: { query: { ...query, random: true, limit: PAGE } }
  });
  return data!.items;
}

const countKey = (query: TracksQuery) => [...keys.tracks, 'count', query];

/** Plays in another tab send no events. While selection hides Never played,
 * remember a missed focus refresh without requesting a hidden count. */
export function watchHiddenUnplayed(query: TracksQuery) {
  const match = { queryKey: countKey(query), exact: true };
  return focusManager.subscribe((focused) => {
    if (!focused) return;
    void queryClient.cancelQueries(match);
    void queryClient.invalidateQueries({ ...match, refetchType: 'none' });
  });
}

/** The first page may seed its chip. Later user edits update the row in place but
 * leave the page total alone. An invalidation, even during the first fetch, therefore
 * needs its own fresh count. */
export function trackCount(
  query: () => TracksQuery,
  enabled: () => boolean,
  initialTotal?: () => number | undefined
) {
  return createQuery(() => {
    const q = query();
    const total = initialTotal?.();
    return {
      enabled: enabled(),
      queryKey: countKey(q),
      // Selection hides the chips. When it ends refresh only invalidated counts.
      staleTime: Infinity,
      gcTime: 0,
      refetchOnWindowFocus: 'always' as const,
      queryFn: async ({ client, queryKey, signal }) => {
        const state = client.getQueryState(queryKey);
        if (total !== undefined && !state?.isInvalidated && state?.data === undefined) return total;
        return (await api.GET('/api/tracks/count', { signal, params: { query: q } })).data!.total;
      }
    };
  });
}
