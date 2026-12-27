import { firstOrder, type Sort, type Sorting } from './columns';
import { statuses, decades, type QualityClass, type Filters } from './filters';

export type TrackState = { filters: Filters; sorting: Sorting };
export const defaultSorting: Sorting = { sort: 'artist', order: 'asc' };

const qualities: QualityClass[] = ['hires', 'lossless', 'lossy'];
function knownSort(sort: string | null): sort is Sort {
  return sort !== null && Object.hasOwn(firstOrder, sort);
}

/** Parse only Tracks controls. A malformed filter must never silently broaden a smart playlist. */
export function readState(
  params: Pick<URLSearchParams, 'get' | 'getAll' | 'has'>,
  year = new Date().getFullYear()
): TrackState & { invalid: boolean } {
  const status = statuses.find((s) => s === params.get('status'));
  const quality = qualities.find((q) => q === params.get('quality'));
  const genre = Number(params.get('genre'));
  const validGenre =
    Number.isSafeInteger(genre) && genre > 0 && String(genre) === params.get('genre');
  const decade = decades(year).find((d) => String(d) === params.get('decade'));
  const rawSort = params.get('sort');
  const sort = knownSort(rawSort) ? rawSort : defaultSorting.sort;
  const rawOrder = params.get('order');
  const order = rawOrder === 'asc' || rawOrder === 'desc' ? rawOrder : firstOrder[sort];
  const invalid =
    (params.has('status') && !status) ||
    (params.has('genre') && !validGenre) ||
    (params.has('quality') && !quality) ||
    (params.has('decade') && !decade) ||
    (params.has('sort') && !knownSort(rawSort)) ||
    (params.has('order') && rawOrder !== order) ||
    ['status', 'genre', 'quality', 'decade', 'sort', 'order'].some(
      (key) => params.getAll(key).length > 1
    );
  return {
    filters: {
      status: status ?? 'all',
      genre: validGenre ? genre : null,
      quality: quality ?? null,
      decade: decade ?? null
    },
    sorting: { sort, order },
    invalid
  };
}

/** The same query string opens Tracks, its draft and the original selection on cancel. */
export function writeState({ filters, sorting }: TrackState): string {
  const params = new URLSearchParams();
  if (filters.status !== 'all') params.set('status', filters.status);
  if (filters.genre !== null) params.set('genre', String(filters.genre));
  if (filters.decade !== null) params.set('decade', String(filters.decade));
  if (filters.quality) params.set('quality', filters.quality);
  if (sorting.sort !== defaultSorting.sort) params.set('sort', sorting.sort);
  if (sorting.order !== firstOrder[sorting.sort]) params.set('order', sorting.order);
  const query = params.toString();
  return query ? '?' + query : '';
}
