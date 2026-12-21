import type { components } from '../api/schema';
import type { Audiobook } from './types';

export const sorts = ['added', 'played', 'title', 'author', 'duration'] as const;
export type Sort = (typeof sorts)[number];
export const filters = ['all', 'in_progress', 'not_started', 'finished', 'series'] as const;
export type Filter = Audiobook['status'] | 'all' | 'series';

export type BooksState = { sort: Sort; filter: Filter; view?: components['schemas']['AlbumView'] };

export function readState(params: Pick<URLSearchParams, 'get'>): BooksState {
  const view = params.get('view');
  return {
    sort: sorts.find((value) => value === params.get('sort')) ?? 'played',
    filter: filters.find((value) => value === params.get('filter')) ?? 'all',
    view: view === 'grid' || view === 'list' ? view : undefined
  };
}

export function writeState({ sort, filter, view }: BooksState) {
  const params = new URLSearchParams();
  if (sort !== 'played') params.set('sort', sort);
  if (filter !== 'all') params.set('filter', filter);
  if (view) params.set('view', view);
  return params.size ? '?' + params.toString() : '';
}
