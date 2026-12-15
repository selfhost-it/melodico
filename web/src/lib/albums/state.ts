import type { components } from '../api/schema';

export type Sort = components['schemas']['AlbumSort'];
export type View = components['schemas']['AlbumView'];

/** The sorts of "Ordina:" on the Albums page, the default first. */
export const SORTS = ['added', 'title', 'artist', 'year', 'plays'] as const satisfies Sort[];

/** What the Albums page shows, kept in its address: `?sort=title&genre=3&view=list`. */
export type AlbumsState = { sort: Sort; genre?: number; view?: View };

/** The state of the address; anything unknown falls back to the default (`view` to the preferences). */
export function readState(params: Pick<URLSearchParams, 'get'>): AlbumsState {
  const sort = SORTS.find((s) => s === params.get('sort')) ?? 'added';
  const genre = Number(params.get('genre'));
  const view = params.get('view');
  return {
    sort,
    genre: Number.isInteger(genre) && genre > 0 ? genre : undefined,
    view: view === 'grid' || view === 'list' ? view : undefined
  };
}

/** The query string of `state`, without its defaults: `''` for the default page. */
export function writeState({ sort, genre, view }: AlbumsState): string {
  const params = new URLSearchParams();
  if (sort !== 'added') params.set('sort', sort);
  if (genre !== undefined) params.set('genre', String(genre));
  if (view) params.set('view', view);
  const query = params.toString();
  return query ? `?${query}` : '';
}

/** The sorts whose order the letter index follows, with the name of each album it reads. */
export function indexName(sort: Sort, album: { title: string; artist?: string | null }): string {
  return sort === 'artist' ? (album.artist ?? '') : album.title;
}
