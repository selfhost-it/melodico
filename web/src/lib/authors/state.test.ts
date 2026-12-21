import { expect, it } from 'vitest';
import { readState, writeState } from './state';

it('omits the default surname order and grid and ignores unknown choices', () => {
  const defaults = { sort: 'name', genre: null, view: undefined } as const;
  expect(readState(new URLSearchParams())).toEqual(defaults);
  expect(readState(new URLSearchParams('sort=rank&genre=&view=wall'))).toEqual(defaults);
  expect(writeState(defaults)).toBe('');
  expect(writeState({ ...defaults, view: 'grid' })).toBe('');
});

it('round trips the filter, order and list view', () => {
  const state = { sort: 'heard', genre: 'Arts & Crafts', view: 'list' } as const;
  expect(writeState(state)).toBe('?sort=heard&genre=Arts+%26+Crafts&view=list');
  expect(readState(new URLSearchParams(writeState(state)))).toEqual(state);
  expect(readState(new URLSearchParams('sort=added')).sort).toBe('added');
});
