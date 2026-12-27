import { describe, expect, it } from 'vitest';
import { defaultSorting, readState, writeState } from './state';
import { noFilters } from './filters';

describe('the Tracks address', () => {
  it('round-trips every control and keeps defaults out of the address', () => {
    expect(writeState({ filters: noFilters, sorting: defaultSorting })).toBe('');
    const query = '?status=favorites&genre=5&decade=2020&quality=lossless&sort=year&order=asc';
    const parsed = readState(new URLSearchParams(query), 2026);
    expect(parsed).toEqual({
      invalid: false,
      filters: { status: 'favorites', genre: 5, decade: 2020, quality: 'lossless' },
      sorting: { sort: 'year', order: 'asc' }
    });
    expect(writeState(parsed)).toBe(query);
    expect(readState(new URLSearchParams('sort=rating')).sorting.order).toBe('desc');
  });

  it('identifies filter and sorting values that cannot safely open a draft', () => {
    for (const query of [
      'status=unknown',
      'genre=0',
      'genre=0x10',
      'genre=2&genre=3',
      'decade=1940',
      'decade=2030',
      'quality=mp3',
      'sort=constructor',
      'order=reverse'
    ]) {
      expect(readState(new URLSearchParams(query), 2026).invalid, query).toBe(true);
    }
  });
});
