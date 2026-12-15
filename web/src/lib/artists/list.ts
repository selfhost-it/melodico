import { api } from '../api';
import type { components } from '../api/schema';
import { m } from '../paraglide/messages';

export type Artist = components['schemas']['ArtistCard'];
export type ArtistSort = components['schemas']['ArtistSort'];

/**
 * Every artist of the list in the order of `sort`, page after page: the alphabetical index needs
 * them all, and the virtual grid and table render only those on screen.
 */
export async function allArtists(sort: ArtistSort): Promise<Artist[]> {
  const items: Artist[] = [];
  let cursor: string | undefined;
  do {
    const { data } = await api.GET('/api/artists', {
      params: { query: { sort, limit: 500, cursor } }
    });
    if (!data) break;
    items.push(...data.items);
    cursor = data.next ?? undefined;
  } while (cursor);
  return items;
}

/**
 * The picture of an artist whose `image` is `version`, whose longest side is `size`: with its version
 * the response is immutable (docs/images.md).
 */
export const artistImage = (id: number, size: 64 | 128 | 256 | 512, version: string) =>
  `/api/images/artist/${id}?size=${size}&v=${encodeURIComponent(version)}`;

/** "Elettronica · 2 album · 23 brani": the genre, when known, then the counts. */
export function artistMeta(artist: Artist): string {
  const counts = [
    m.albums_count({ count: artist.album_count }),
    m.tracks_count({ count: artist.track_count })
  ];
  return (artist.genre ? [artist.genre, ...counts] : counts).join(' · ');
}
