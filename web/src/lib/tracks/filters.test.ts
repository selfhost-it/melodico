import { describe, expect, it } from 'vitest';
import { decades, noFilters, queryOf, statuses, statusesFor } from './filters';

describe('the filters of the Tracks page', () => {
  it('asks for every track without filters', () => {
    expect(queryOf(noFilters)).toEqual({});
  });

  it('turns each status into its parameter', () => {
    expect(queryOf({ ...noFilters, status: 'favorites' })).toEqual({ favorites: true });
    expect(queryOf({ ...noFilters, status: 'rated' })).toEqual({ min_rating: 1 });
    expect(queryOf({ ...noFilters, status: 'unplayed' })).toEqual({ unplayed: true });
    expect(queryOf({ ...noFilters, status: 'disabled' })).toEqual({ disabled: true });
  });

  it('keeps genre, decade and quality for the count of another status', () => {
    const filters = { status: 'favorites', genre: 4, decade: 1990, quality: 'lossless' } as const;
    expect(queryOf(filters, 'unplayed')).toEqual({
      genre: 4,
      year_from: 1990,
      year_to: 1999,
      quality: 'lossless',
      unplayed: true
    });
  });

  it('shows a listener no chip of favorites or ratings', () => {
    expect(statusesFor(true)).toEqual(statuses);
    expect(statusesFor(false)).toEqual(['all', 'unplayed', 'disabled']);
  });

  it('lists the decades from the current one back to the 1950s', () => {
    expect(decades(2026)).toEqual([2020, 2010, 2000, 1990, 1980, 1970, 1960, 1950]);
    expect(decades(1950)).toEqual([1950]);
  });
});
