import type { components } from '../api/schema';
import { m } from '../paraglide/messages';

export type Column = components['schemas']['Column'];
export type Sort = components['schemas']['TrackSort'];
export type Direction = components['schemas']['Direction'];
export type Sorting = { sort: Sort; order: Direction };
/** What a cell of a row shows: the fixed columns and the optional ones. */
export type Kind = 'select' | 'play' | 'title' | Column | 'actions';

export type Optional = {
  key: Column;
  sort: Sort;
  /** The CSS grid track. */
  width: string;
  /** The pixels a flexible column needs to show (VirtualTable). */
  min?: number;
  /** On a narrow screen, the lower the rank the longer the column shows (VirtualTable). */
  rank: number;
  numeric?: boolean;
  label: () => string;
};

/**
 * The columns the user may show or hide ("Scegli le colonne"), in their order on screen.
 * Title, artist and the actions always show; on a narrow screen the columns of the highest ranks hide.
 */
export const optional: readonly Optional[] = [
  {
    key: 'album',
    sort: 'album',
    width: 'minmax(0, 0.8fr)',
    min: 80,
    rank: 1,
    label: m.tracks_col_album
  },
  { key: 'rating', sort: 'rating', width: '136px', rank: 3, label: m.tracks_col_rating },
  { key: 'plays', sort: 'plays', width: '64px', numeric: true, rank: 4, label: m.tracks_col_plays },
  { key: 'last_played', sort: 'last', width: '112px', rank: 6, label: m.tracks_col_last_played },
  { key: 'genre', sort: 'genre', width: '96px', rank: 8, label: m.tracks_col_genre },
  { key: 'year', sort: 'year', width: '48px', numeric: true, rank: 7, label: m.tracks_col_year },
  { key: 'added', sort: 'added', width: '104px', rank: 9, label: m.tracks_col_added },
  {
    key: 'duration',
    sort: 'duration',
    width: '64px',
    numeric: true,
    rank: 2,
    label: m.tracks_col_duration
  },
  { key: 'quality', sort: 'quality', width: '124px', rank: 5, label: m.tracks_col_quality }
];

/** The columns of a user who never chose: the default of `tracks_columns` (docs/auth.md). */
export const defaultColumns: readonly Column[] = [
  'album',
  'rating',
  'plays',
  'duration',
  'quality'
];

/** The optional columns of a user: a listener has no rating of their own (docs/permissions.md). */
export function columnsFor(contribute: boolean): Optional[] {
  return optional.filter((c) => contribute || c.key !== 'rating');
}

/** The columns `chosen` shows to a user who may `contribute` or not, in their order on screen. */
export function shownColumns(chosen: readonly Column[], contribute: boolean): Optional[] {
  return columnsFor(contribute).filter((c) => chosen.includes(c.key));
}

/** `chosen` with `key` shown if hidden, hidden if shown, in the order on screen. */
export function toggled(chosen: readonly Column[], key: Column): Column[] {
  const on = !chosen.includes(key);
  return optional.map((c) => c.key).filter((k) => (k === key ? on : chosen.includes(k)));
}

/** The direction each sort starts with, as GET /api/tracks has it (docs/library-api.md). */
export const firstOrder: Record<Sort, Direction> = {
  artist: 'asc',
  title: 'asc',
  album: 'asc',
  genre: 'asc',
  year: 'desc',
  added: 'desc',
  duration: 'desc',
  rating: 'desc',
  plays: 'desc',
  last: 'desc',
  quality: 'desc'
};

/** The sorting after a click on `sort`: the other direction for the current sort, else its first one. */
export function nextSorting(current: Sorting, sort: Sort): Sorting {
  if (current.sort !== sort) return { sort, order: firstOrder[sort] };
  return { sort, order: current.order === 'asc' ? 'desc' : 'asc' };
}

/** How a direction reads: "dalla A alla Z" for names, "dal più recente" for dates, else "crescente". */
export function directionLabel({ sort, order }: Sorting): string {
  const asc = order === 'asc';
  if (['title', 'artist', 'album', 'genre'].includes(sort))
    return asc ? m.sort_a_z() : m.sort_z_a();
  if (sort === 'added' || sort === 'last') return asc ? m.sort_oldest() : m.sort_newest();
  return asc ? m.sort_ascending() : m.sort_descending();
}
