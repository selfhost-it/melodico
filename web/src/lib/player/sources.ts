import { api } from '../api';
import { tracksIn } from '../playlists/page';
import type { Kind } from '../search/results';
import type { QueueTrack } from './queue.svelte';

/** The artist radio of today of the artist `id`, in the time zone of the browser. */
export async function artistRadio(id: number): Promise<QueueTrack[]> {
  const tz = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const { data } = await api.GET('/api/mixes/{kind}', {
    params: { path: { kind: 'artist_radio' }, query: { tz, seed: id } }
  });
  return data?.tracks ?? [];
}

/** An item of the library to play: `target` is the album of a track. */
export type Playable = { kind: Kind; id: number; target: number };

async function album(id: number, signal?: AbortSignal): Promise<QueueTrack[]> {
  const { data } = await api.GET('/api/albums/{id}', { signal, params: { path: { id } } });
  return data ? data.discs.flatMap((disc) => disc.tracks) : [];
}

/**
 * The tracks of the playlist `id` in its order, without those gone from the library. A smart playlist
 * gives its first 500, as on its page, or with `random` 500 drawn from all of them.
 */
export async function playlistTracks(id: number, random?: boolean): Promise<QueueTrack[]> {
  const { data } = await api.GET('/api/playlists/{id}', {
    params: { path: { id }, query: { limit: 500, random } }
  });
  return tracksIn(data?.tracks ?? []);
}

/**
 * The tracks that play for `item`: an album by disc and number, a playlist in its order, the albums of
 * an artist from the newest (the collaborations of an artist who is only a guest), a track alone.
 */
export async function tracksOf(item: Playable, signal?: AbortSignal): Promise<QueueTrack[]> {
  switch (item.kind) {
    case 'album':
      return album(item.id, signal);
    case 'track':
      return (await album(item.target, signal)).filter((t) => t.id === item.id);
    case 'playlist':
      return playlistTracks(item.id);
    case 'artist': {
      const { data } = await api.GET('/api/artists/{id}', {
        signal,
        params: { path: { id: item.id } }
      });
      if (!data) return [];
      if (!data.albums.length) return data.collaborations;
      const albums = await Promise.all(data.albums.map((a) => album(a.id, signal)));
      return albums.flat();
    }
  }
}
