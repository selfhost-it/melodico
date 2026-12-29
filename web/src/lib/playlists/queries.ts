import { createQuery } from '@tanstack/svelte-query';
import { ApiError, api, keys, queryClient } from '../api';
import type { components } from '../api/schema';
import { meQuery, type Me } from '../shell/session';
import { coverPanel } from './cover';

export type PlaylistSummary = components['schemas']['PlaylistSummary'];
export type Playlist = components['schemas']['Playlist'];

// Keep the first account response and any later permission checks reactive,
// even if a retry pauses until the browser comes back online.
function musicAccess() {
  const me = meQuery();
  return () => me.fetchStatus === 'idle' && me.isSuccess && me.data.libraries.includes('music');
}

/**
 * The playlists of the user and the shared ones, the last changed first (docs/playlists.md);
 * playlist.changed reloads them. Call it while a component starts.
 */
export function playlistsQuery() {
  const allowed = musicAccess();
  return createQuery(() => ({
    queryKey: keys.playlists,
    queryFn: async ({ signal }) => (await api.GET('/api/playlists', { signal })).data ?? [],
    enabled: allowed()
  }));
}

/**
 * The page of the playlist `id`: the playlist and its tracks in order; null when it is not found.
 * shortcut: a smart playlist shows its first 500 tracks (the most the API gives at once); page
 * through with offset if one ever needs more.
 */
export function playlistQuery(id: () => number) {
  const allowed = musicAccess();
  return createQuery(() => ({
    queryKey: [...keys.playlists, id()],
    enabled: allowed(),
    queryFn: async ({ signal }): Promise<Playlist | null> => {
      try {
        const { data } = await api.GET('/api/playlists/{id}', {
          signal,
          params: { path: { id: id() }, query: { limit: 500 } }
        });
        return data ?? null;
      } catch (e) {
        if (e instanceof ApiError && e.status === 404) return null;
        throw e;
      }
    }
  }));
}

/** A failed history update must never interrupt playback. Only the list needs reordering. */
export async function markPlayed(id: number): Promise<void> {
  try {
    await api.POST('/api/playlists/{id}/played', { params: { path: { id } } });
    await queryClient.invalidateQueries({ queryKey: keys.playlists, exact: true });
  } catch {
    // Best effort, like the player's listening history.
  }
}

export function canEditCover(playlist: Playlist | null | undefined, me: Me | undefined) {
  return (
    !!me?.libraries.includes('music') &&
    me.role !== 'listener' &&
    !!(playlist?.mine || (playlist?.shared && me.role === 'admin'))
  );
}

export const coverPanelKey = (id: number) => [...keys.playlists, id, 'covers'] as const;
export function coverPanelQuery(id: number, enabled: () => boolean) {
  const allowed = musicAccess();
  return createQuery(() => ({
    queryKey: coverPanelKey(id),
    queryFn: ({ signal }) => coverPanel(api, id, signal),
    // A resync can invalidate the panel before the view receives the new role.
    enabled:
      enabled() &&
      allowed() &&
      (() =>
        canEditCover(
          queryClient.getQueryData<Playlist | null>([...keys.playlists, id]),
          queryClient.getQueryData<Me>(keys.me)
        )),
    staleTime: 0,
    gcTime: 0
  }));
}

export const missingPageSize = 50;

/** Read only the affected rows, including for large playlists. */
export function unavailableQuery(id: () => number, offset: () => number, owner: () => boolean) {
  const allowed = musicAccess();
  return createQuery(() => {
    const playlist = id();
    const start = offset();
    return {
      queryKey: [...keys.playlists, playlist, 'unavailable', start],
      enabled: owner() && allowed(),
      queryFn: async ({ signal }) => {
        try {
          const answer = await api.GET('/api/playlists/{id}/unavailable', {
            params: { path: { id: playlist }, query: { offset: start, limit: missingPageSize } },
            signal
          });
          return answer.data ?? [];
        } catch (e) {
          if (e instanceof ApiError && (e.status === 403 || e.status === 404)) return null;
          throw e;
        }
      }
    };
  });
}
