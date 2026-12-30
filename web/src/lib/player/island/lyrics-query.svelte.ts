import { createQuery } from '@tanstack/svelte-query';
import { untrack } from 'svelte';
import { api, body, keys, queryClient } from '../../api';
import { serverQuery } from '../../shell/session';
import type { AudioEngine } from '../engine.svelte';

const path = '/api/tracks/{id}/lyrics';
export const lyricsKey = (id: number) => [...keys.library, 'lyrics', id];

/** Only the local read may be repeated by a scan, a reconnect or a settings change. */
export function localLyrics(id: number) {
  return createQuery(() => ({
    queryKey: lyricsKey(id),
    queryFn: async ({ signal }) => body(await api.GET(path, { params: { path: { id } }, signal })),
    staleTime: 30_000,
    retry: false,
    refetchOnWindowFocus: false
  }));
}

/** One import for the current song, even if the player is collapsed or the listener pauses. */
export function lyricImports(engine: AudioEngine) {
  const server = serverQuery();
  const id = $derived(engine.track?.id);
  const view = $state({ tab: 'queue', top: 0, seek: 0 });
  let busy = $state(false);
  let failed = $state(false);
  let requested = false;

  async function load(track: number, automatic: boolean) {
    if (busy || track !== id) return;
    busy = true;
    failed = false;
    requested = true;
    const queryKey = lyricsKey(track);
    try {
      // No observer on this key: refetching the local lyrics can never repeat a POST.
      const result = await queryClient.fetchQuery({
        queryKey: [...queryKey, 'import'],
        queryFn: async ({ signal }) =>
          body(
            await api.POST(path, {
              params: { path: { id: track }, query: automatic ? { trigger: 'play' } : {} },
              signal
            })
          ),
        retry: false,
        networkMode: 'always',
        gcTime: 0
      });
      if (id !== track) return;
      // A local read which started before the import must not replace its result.
      void queryClient.cancelQueries({ queryKey, exact: true });
      queryClient.setQueryData(queryKey, result);
    } catch {
      if (id === track) failed = true;
    } finally {
      if (id === track) busy = false;
    }
  }

  $effect(() => {
    const track = id;
    view.top = 0;
    requested = false;
    busy = false;
    failed = false;
    return () => {
      if (track !== undefined)
        void queryClient.cancelQueries({ queryKey: [...lyricsKey(track), 'import'] });
    };
  });

  $effect(() => {
    const track = id;
    if (
      track !== undefined &&
      engine.state === 'playing' &&
      server.data?.features?.lyrics_auto &&
      !requested
    )
      untrack(() => void load(track, true));
  });

  return {
    view,
    get busy() {
      return busy;
    },
    get failed() {
      return failed;
    },
    request: (track: number) => void load(track, false)
  };
}

export type LyricImports = ReturnType<typeof lyricImports>;
