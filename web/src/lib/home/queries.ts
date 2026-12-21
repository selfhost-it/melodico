import { createQuery } from '@tanstack/svelte-query';
import { booksKey, listBooks } from '../audiobooks/api';
import { api, keys } from '../api';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { appPlayer } from '../player/app';
import { shelfBooks, type Mix } from './home';

// The data of the Home page: GET /api/me/home and GET /api/me/mixes (docs/library-api.md).

/** The time zone of the browser: the Home counts days, weeks and months in it. */
const timeZone = () => Intl.DateTimeFormat().resolvedOptions().timeZone;

/** The body of an answer: the client throws on every answer that is not ok (api/client.ts). */
const body = <T>(answer: { data?: T }) => answer.data as T;

export const homeQuery = () =>
  createQuery(() => ({
    queryKey: [...keys.home, 'stats'],
    queryFn: async () =>
      body(await api.GET('/api/me/home', { params: { query: { tz: timeZone() } } }))
  }));

/** Latest unfinished book and total in progress. Progress writes invalidate this library key. */
export const resumeQuery = (enabled: () => boolean) =>
  createQuery(() => ({
    queryKey: [...booksKey, 'resume'],
    queryFn: () => listBooks('status=in_progress&sort=recent&limit=1'),
    enabled: enabled()
  }));

/** Share the progress invalidation prefix with the audiobook library. */
export const homeBooksQuery = (enabled: () => boolean) =>
  createQuery(() => ({
    queryKey: [...booksKey, 'resume', 'home'],
    queryFn: async () => {
      const [current, fresh, finished] = await Promise.all([
        listBooks('status=in_progress&sort=recent&limit=7'),
        listBooks('status=not_started&sort=added&limit=7'),
        listBooks('status=finished&sort=recent&limit=7')
      ]);
      return shelfBooks(current.items, fresh.items, finished.items);
    },
    enabled: enabled()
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
  const { data } = await api.GET('/api/mixes/{kind}', {
    params: { path: { kind: mix.kind }, query: { tz: timeZone(), seed } }
  });
  if (data?.tracks.length) appPlayer().play(data.tracks);
  else toast(m.home_mix_play_empty());
}
