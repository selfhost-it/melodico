import { firstIndexByLetter, letterOf } from '../virtual/letters';
import type { Sort } from './state';

type Album = { id: number; favorite: boolean; group_key?: string | null };

/** The server already orders each page. Reapply that order after a local or streamed edit,
 * using its exact keys (title and artist keys can differ from their displayed names). */
export function favoritesFirst<T extends Album>(
  albums: T[],
  sort: Sort,
  favorite: (album: T) => boolean
): T[] {
  const text = sort === 'title' || sort === 'artist';
  const items = albums.map((album) => {
    const on = favorite(album);
    return on === album.favorite ? album : { ...album, favorite: on };
  });
  return items.sort((a, b) => {
    if (a.favorite !== b.favorite) return a.favorite ? -1 : 1;
    const x = a.group_key,
      y = b.group_key;
    if (x == null || y == null) return 0;
    if (!text) return Number(y) - Number(x) || b.id - a.id;
    return x === y ? a.id - b.id : x < y ? -1 : 1;
  });
}

/** Prefer a match in the main group, falling back to a favorite. */
export function albumLetters(names: string[], albums: Album[], grouped: boolean) {
  const first = firstIndexByLetter(names);
  if (grouped) {
    for (let i = 0; i < albums.length; i++) {
      if (albums[i].favorite) continue;
      const letter = letterOf(names[i]);
      if (albums[first.get(letter)!].favorite) first.set(letter, i);
    }
  }
  return first;
}
