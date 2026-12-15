import { describe, expect, it } from 'vitest';
import { readState, writeState } from './state';

describe('the state of the Artists page', () => {
  it('reads the address, with defaults for what is missing or unknown', () => {
    // No view in the address: the page takes the one of the preferences.
    const defaults = { sort: 'name', genre: null, view: undefined };
    expect(readState(new URLSearchParams(''))).toEqual(defaults);
    expect(readState(new URLSearchParams('sort=rank&view=wall&genre='))).toEqual(defaults);
    expect(readState(new URLSearchParams('sort=plays&genre=Folk&view=list'))).toEqual({
      sort: 'plays',
      genre: 'Folk',
      view: 'list'
    });
    expect(readState(new URLSearchParams('view=grid')).view).toBe('grid');
  });

  it('writes the address without the defaults, and reads it back the same', () => {
    expect(writeState({ sort: 'name', genre: null })).toBe('');
    expect(writeState({ sort: 'name', genre: null, view: 'grid' })).toBe('?view=grid');
    const state = { sort: 'added', genre: 'Hip hop & R&B', view: 'list' } as const;
    expect(writeState(state)).toBe('?sort=added&genre=Hip+hop+%26+R%26B&view=list');
    expect(readState(new URLSearchParams(writeState(state)))).toEqual(state);
  });
});
