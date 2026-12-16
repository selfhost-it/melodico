import type { components } from '../api/schema';
import { artistImage } from '../artists/list';
import { artistName } from '../i18n/names';
import { playlistCoverUrl } from '../playlists/cover';

type Found = components['schemas']['Found'];

export type Kind = 'album' | 'artist' | 'track' | 'playlist';

/**
 * A result of the palette. `target` is the id of the page it opens: a track opens its album.
 * `detail` holds the parts of the second line, `albums` the count of an artist.
 */
export type Item = {
  kind: Kind;
  id: number;
  target: number;
  title: string;
  detail: (string | null | undefined)[];
  albums?: number;
  cover?: string;
};

export type Group = { kind: Kind; items: Item[] };

/** The cover of an album, none for an album without one: asking for it would be a 404. */
const albumCover = (id: number, hash?: string | null) =>
  hash ? `/api/images/album/${id}?size=64&v=${hash}` : undefined;

/** The results by kind, in the order of the palette: albums, artists, tracks, playlists; no empty kind. */
export function groups(found: Found): Group[] {
  const all: Group[] = [
    {
      kind: 'album',
      items: found.albums.map((a) => ({
        kind: 'album',
        id: a.id,
        target: a.id,
        title: a.title,
        detail: [artistName(a.artist), a.year?.toString()],
        cover: albumCover(a.id, a.cover_hash)
      }))
    },
    {
      kind: 'artist',
      items: found.artists.map((a) => ({
        kind: 'artist',
        id: a.id,
        target: a.id,
        title: artistName(a.name),
        detail: [],
        albums: a.album_count,
        cover: a.image ? artistImage(a.id, 64, a.image) : undefined
      }))
    },
    {
      kind: 'track',
      items: found.tracks.map((t) => ({
        kind: 'track',
        id: t.id,
        target: t.album_id,
        title: t.title,
        detail: [artistName(t.artist), t.album],
        cover: albumCover(t.album_id, t.cover_hash)
      }))
    },
    {
      kind: 'playlist',
      items: found.playlists.map((p) => ({
        kind: 'playlist',
        id: p.id,
        target: p.id,
        title: p.name,
        detail: [],
        cover: playlistCoverUrl(p, 64)
      }))
    }
  ];
  return all.filter((g) => g.items.length > 0);
}

/** The option `delta` steps from `index` in a list of `count`, wrapping around at both ends. */
export function move(index: number, delta: number, count: number): number {
  return count === 0 ? 0 : (((index + delta) % count) + count) % count;
}
