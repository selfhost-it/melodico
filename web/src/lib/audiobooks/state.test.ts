import { expect, it } from 'vitest';
import { filters, sorts, readState, writeState } from './state';

it('keeps sort, filter and explicit view in the address', () => {
  for (const sort of sorts)
    for (const filter of filters)
      for (const view of ['grid', 'list'] as const) {
        const value = { sort, filter, view };
        expect(readState(new URLSearchParams(writeState(value)))).toEqual(value);
      }
  expect(writeState({ sort: 'title', filter: 'series', view: 'grid' })).toBe(
    '?sort=title&filter=series&view=grid'
  );
});

it('leaves the view to preferences for absent or invalid options', () => {
  for (const url of ['', '?sort=recent&view=table&filter=other']) {
    const value = readState(new URLSearchParams(url));
    expect(value).toEqual({ sort: 'played', filter: 'all', view: undefined });
    expect(writeState(value)).toBe('');
  }
});
