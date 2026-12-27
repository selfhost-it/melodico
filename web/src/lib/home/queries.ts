import { createQuery } from '@tanstack/svelte-query';
import { booksEnabled, booksKey, listBooks } from '../audiobooks/api';
import { api, body, keys } from '../api';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { startTracks } from '../player/start';
import type { Mix } from './home';

// The data of the Home page: GET /api/me/home and GET /api/me/mixes (docs/library-api.md).

/** The time zone of the browser: the Home counts days, weeks and months in it. */
const timeZone = () => Intl.DateTimeFormat().resolvedOptions().timeZone;

export const homeQuery = () =>
  createQuery(() => ({
    queryKey: [...keys.home, 'stats'],
    queryFn: async () =>
      body(await api.GET('/api/me/home', { params: { query: { tz: timeZone() } } }))
  }));

/** Share the progress invalidation prefix with the audiobook library. */
export const homeBooksQuery = (enabled: () => boolean) =>
  createQuery(() => ({
    queryKey: [...booksKey, 'resume', 'home'],
    queryFn: async ({ signal }) => (await listBooks('sort=home&limit=7', signal)).items,
    enabled: booksEnabled(enabled())
  }));

/** The mixes of today; only with the music library (`enabled`). */
export const mixesQuery = (enabled: () => boolean) =>
  createQuery(() => ({
    queryKey: [...keys.home, 'mixes'],
    queryFn: async () =>
      body(await api.GET('/api/me/mixes', { params: { query: { tz: timeZone() } } })),
    enabled: enabled()
  }));

/** Only requested once the mix list is known to be empty. */
export const firstAlbumQuery = (enabled: () => boolean) =>
  createQuery(() => ({
    queryKey: [...keys.home, 'first-album'],
    queryFn: async () =>
      body(await api.GET('/api/albums', { params: { query: { limit: 1 } } })).items[0] ?? null,
    enabled: enabled()
  }));

/** Plays the tracks of `mix` today in place of the queue. Call it from a gesture of the user. */
export async function playMix(mix: Mix): Promise<void> {
  const seed = mix.kind === 'artist_radio' ? mix.artist?.id : undefined;
  const tracks = api
    .GET('/api/mixes/{kind}', {
      params: { path: { kind: mix.kind }, query: { tz: timeZone(), seed } }
    })
    .then(({ data }) => data?.tracks ?? []);
  await startTracks(tracks, (player, list) => {
    if (!list.length) toast(m.home_mix_play_empty());
    return player.play(list);
  });
}
