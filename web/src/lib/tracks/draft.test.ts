import { describe, expect, it } from 'vitest';
import { noFilters, type Filters, queryOf } from './filters';
import { smartDraft } from './draft';
import type { Sorting } from './columns';

const sorting: Sorting = { sort: 'artist', order: 'asc' };
const draft = (change: Partial<Filters>, sort: Sorting = sorting) =>
  smartDraft({ ...noFilters, ...change }, sort, 2026);

describe('the smart playlist draft from Tracks', () => {
  it('distinguishes no filters from unsupported or invalid filters', () => {
    expect(draft({})).toEqual({ kind: 'empty' });
    expect(draft({ status: 'disabled', genre: 5 })).toEqual({ kind: 'disabled' });
    for (const filters of [
      { decade: 1940 },
      { decade: 2030 },
      { decade: 2013 },
      { genre: 0 },
      { genre: 1.5 }
    ]) {
      expect(draft(filters)).toEqual({ kind: 'invalid' });
    }
  });

  it('keeps the query predicates and does not limit the draft to loaded tracks', () => {
    const cases: [Partial<Filters>, object, object][] = [
      [{ status: 'favorites' }, { favorites: true }, { field: 'favorite', op: 'is', value: true }],
      [{ status: 'rated' }, { min_rating: 1 }, { field: 'rating', op: 'gte', value: 1 }],
      [{ status: 'unplayed' }, { unplayed: true }, { field: 'plays', op: 'never', value: null }],
      [{ genre: 34 }, { genre: 34 }, { field: 'genre', op: 'is', value: 34 }],
      [{ quality: 'hires' }, { quality: 'hires' }, { field: 'quality', op: 'is', value: 'hires' }],
      [{ quality: 'lossy' }, { quality: 'lossy' }, { field: 'quality', op: 'is', value: 'lossy' }],
      [
        { quality: 'lossless' },
        { quality: 'lossless' },
        { field: 'quality', op: 'not', value: 'lossy' }
      ]
    ];
    for (const [filters, query, rule] of cases) {
      expect(queryOf({ ...noFilters, ...filters })).toEqual(query);
      expect(draft(filters)).toEqual({
        kind: 'ready',
        fallback: false,
        smart: { v: 1, match: 'all', rules: [rule], order: 'artist_album', limit: null }
      });
    }
  });

  it('combines all criteria, bounds past decades and leaves this decade open', () => {
    expect(
      draft({ status: 'favorites', genre: 42, decade: 1950, quality: 'lossless' })
    ).toMatchObject({
      smart: {
        match: 'all',
        rules: [
          { field: 'favorite', op: 'is', value: true },
          { field: 'genre', op: 'is', value: 42 },
          { field: 'year', op: 'gte', value: 1950 },
          { field: 'year', op: 'lte', value: 1959 },
          { field: 'quality', op: 'not', value: 'lossy' }
        ]
      }
    });
    expect(draft({ decade: 2020 })).toMatchObject({
      smart: { rules: [{ field: 'year', op: 'gte', value: 2020 }] }
    });
  });

  it('flags every sort without an equivalent smart order', () => {
    const orders = [
      ['artist', 'artist_album', null],
      ['title', 'title', null],
      ['duration', 'shortest', 'longest'],
      ['last', null, 'last_played'],
      ['year', null, 'year'],
      ['added', null, 'added'],
      ['rating', null, 'rating'],
      ['plays', null, 'plays'],
      ['album', null, null],
      ['genre', null, null],
      ['quality', null, null]
    ] as const;
    for (const [sort, asc, desc] of orders) {
      for (const order of ['asc', 'desc'] as const) {
        const mapped = order === 'asc' ? asc : desc;
        expect(draft({ genre: 1 }, { sort, order })).toMatchObject({
          fallback: mapped === null,
          smart: { order: mapped ?? 'artist_album' }
        });
      }
    }
  });
});
