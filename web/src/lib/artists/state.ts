import type { ArtistSort } from './list';

/** The sorts of the Artists page, the default first. */
export const SORTS = ['name', 'plays', 'added'] as const satisfies ArtistSort[];

const VIEWS = ['grid', 'list'] as const;

/**
 * What the Artists page shows, kept in its address as on Albums:
 * `?sort=plays&genre=Folk&view=list`. The genre is the name of the genre of the cards.
 */
export type ArtistsState = { sort: ArtistSort; genre: string | null; view?: 'grid' | 'list' };

/** The state of the address; anything unknown falls back to the default (`view` to the preferences). */
export function readState(params: Pick<URLSearchParams, 'get'>): ArtistsState {
  return {
    sort: SORTS.find((s) => s === params.get('sort')) ?? 'name',
    genre: params.get('genre') || null,
    view: VIEWS.find((v) => v === params.get('view'))
  };
}

/** The query string of `state`, without its defaults: `''` for the default page. */
export function writeState({ sort, genre, view }: ArtistsState): string {
  const params = new URLSearchParams();
  if (sort !== 'name') params.set('sort', sort);
  if (genre) params.set('genre', genre);
  if (view) params.set('view', view);
  const query = params.toString();
  return query ? `?${query}` : '';
}
