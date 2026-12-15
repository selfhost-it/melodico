import type { components, operations } from '../api/schema';

/** The query of GET /api/tracks. */
export type TracksQuery = NonNullable<operations['tracks_list']['parameters']['query']>;
export type QualityClass = components['schemas']['QualityClass'];

/** The status chips of the Tracks page: "Tutti", "Preferiti", "Con voto", "Mai ascoltati", "Disattivati". */
export type Status = 'all' | 'favorites' | 'rated' | 'unplayed' | 'disabled';
export const statuses: readonly Status[] = ['all', 'favorites', 'rated', 'unplayed', 'disabled'];

/** The chips of a user: a listener has no favorites or ratings (docs/permissions.md). */
export function statusesFor(contribute: boolean): readonly Status[] {
  return contribute ? statuses : statuses.filter((s) => s !== 'favorites' && s !== 'rated');
}

/** The filters of the Tracks page: a status, and a genre, a decade and a quality class or all. */
export type Filters = {
  status: Status;
  genre: number | null;
  /** The first year of a decade: 1990 is 1990 to 1999. */
  decade: number | null;
  quality: QualityClass | null;
};

export const noFilters: Filters = { status: 'all', genre: null, decade: null, quality: null };

/** The query of `filters`, with `status` instead of theirs (the counts of the chips). */
export function queryOf(filters: Filters, status: Status = filters.status): TracksQuery {
  const query: TracksQuery = {};
  if (filters.genre !== null) query.genre = filters.genre;
  if (filters.decade !== null) {
    query.year_from = filters.decade;
    query.year_to = filters.decade + 9;
  }
  if (filters.quality) query.quality = filters.quality;
  if (status === 'favorites') query.favorites = true;
  if (status === 'rated') query.min_rating = 1;
  if (status === 'unplayed') query.unplayed = true;
  if (status === 'disabled') query.disabled = true;
  return query;
}

/** The decades of the year filter, the newest first: from that of `year` back to the 1950s. */
export function decades(year: number): number[] {
  const list: number[] = [];
  for (let d = Math.floor(year / 10) * 10; d >= 1950; d -= 10) list.push(d);
  return list;
}
