import { createQuery } from '@tanstack/svelte-query';
import { ApiError, api, keys } from '../api';
import type { components } from '../api/schema';

export type PlaylistSummary = components['schemas']['PlaylistSummary'];
export type Playlist = components['schemas']['Playlist'];

/**
 * The playlists of the user and the shared ones, the last changed first (docs/playlists.md);
 * playlist.changed reloads them. Call it while a component starts.
 */
export const playlistsQuery = (enabled: () => boolean = () => true) =>
  createQuery(() => ({
    queryKey: keys.playlists,
    queryFn: async () => (await api.GET('/api/playlists')).data ?? [],
    enabled: enabled()
  }));

/**
 * The page of the playlist `id`: the playlist and its tracks in order; null when it is not found.
 * shortcut: a smart playlist shows its first 500 tracks (the most the API gives at once); page
 * through with offset if one ever needs more.
 */
export const playlistQuery = (id: () => number) =>
  createQuery(() => ({
    queryKey: [...keys.playlists, id()],
    queryFn: async (): Promise<Playlist | null> => {
      try {
        const { data } = await api.GET('/api/playlists/{id}', {
          params: { path: { id: id() }, query: { limit: 500 } }
        });
        return data ?? null;
      } catch (e) {
        if (e instanceof ApiError && e.status === 404) return null;
        throw e;
      }
    }
  }));
