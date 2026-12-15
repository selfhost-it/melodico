import { describe, expect, it } from 'vitest';
import { indexName, readState, writeState } from './state';

describe('the state of the Albums page', () => {
  it('reads the address, with defaults for what is missing or unknown', () => {
    expect(readState(new URLSearchParams(''))).toEqual({ sort: 'added' });
    expect(readState(new URLSearchParams('sort=plays&genre=3&view=list'))).toEqual({
      sort: 'plays',
      genre: 3,
      view: 'list'
    });
    expect(readState(new URLSearchParams('sort=rank&genre=x&view=wall'))).toEqual({
      sort: 'added'
    });
    expect(readState(new URLSearchParams('genre=-2')).genre).toBeUndefined();
  });

  it('writes the address without the defaults, and reads it back the same', () => {
    expect(writeState({ sort: 'added' })).toBe('');
    const state = { sort: 'title', genre: 7, view: 'grid' } as const;
    expect(writeState(state)).toBe('?sort=title&genre=7&view=grid');
    expect(readState(new URLSearchParams(writeState(state)))).toEqual(state);
  });

  it('indexes by artist only when sorted by artist', () => {
    const album = { title: 'Blue', artist: 'Other' };
    expect(indexName('artist', album)).toBe('Other');
    expect(indexName('title', album)).toBe('Blue');
    expect(indexName('artist', { title: 'Blue', artist: null })).toBe('');
  });
});
