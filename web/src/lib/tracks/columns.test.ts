import { describe, expect, it } from 'vitest';
import {
  defaultColumns,
  directionLabel,
  nextSorting,
  columnsFor,
  optional,
  shownColumns,
  toggled
} from './columns';

describe('the columns of the tracks table', () => {
  it('shows the chosen columns in their order on screen, whatever the order saved', () => {
    expect(shownColumns(['quality', 'album', 'year'], true).map((c) => c.key)).toEqual([
      'album',
      'year',
      'quality'
    ]);
    expect(shownColumns(defaultColumns, true)).toHaveLength(5);
  });

  it('leaves "Il tuo voto" out for a listener', () => {
    expect(shownColumns(defaultColumns, false).map((c) => c.key)).toEqual([
      'album',
      'plays',
      'duration',
      'quality'
    ]);
    expect(columnsFor(false).map((c) => c.key)).not.toContain('rating');
    expect(columnsFor(true)).toEqual(optional);
  });

  it('toggles a column and keeps the order on screen', () => {
    expect(toggled(['quality', 'album'], 'year')).toEqual(['album', 'year', 'quality']);
    expect(toggled(['album', 'year', 'quality'], 'year')).toEqual(['album', 'quality']);
    expect(toggled([], 'plays')).toEqual(['plays']);
  });

  it('sorts each optional column by its own key', () => {
    expect(new Set(optional.map((c) => c.sort)).size).toBe(optional.length);
  });
});

describe('the sorting of the tracks table', () => {
  it('starts a new sort in its own direction, and turns the current one round', () => {
    const byArtist = { sort: 'artist', order: 'asc' } as const;
    expect(nextSorting(byArtist, 'title')).toEqual({ sort: 'title', order: 'asc' });
    expect(nextSorting(byArtist, 'plays')).toEqual({ sort: 'plays', order: 'desc' });
    expect(nextSorting(byArtist, 'artist')).toEqual({ sort: 'artist', order: 'desc' });
    expect(nextSorting({ sort: 'added', order: 'desc' }, 'added')).toEqual({
      sort: 'added',
      order: 'asc'
    });
  });

  it('names the direction as the design does', () => {
    expect(directionLabel({ sort: 'title', order: 'asc' })).toBe('dalla A alla Z');
    expect(directionLabel({ sort: 'artist', order: 'desc' })).toBe('dalla Z alla A');
    expect(directionLabel({ sort: 'added', order: 'desc' })).toBe('dal più recente');
    expect(directionLabel({ sort: 'last', order: 'asc' })).toBe('dal più vecchio');
    expect(directionLabel({ sort: 'rating', order: 'desc' })).toBe('decrescente');
    expect(directionLabel({ sort: 'year', order: 'asc' })).toBe('crescente');
  });
});
