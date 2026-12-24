import { expect, it, vi } from 'vitest';
import * as runtime from '../paraglide/runtime';
import { fakeBook } from '../audiobooks/fake-book';
import type { Audiobook } from '../audiobooks/types';
import { palette } from '../components/cover';
import {
  authorStats,
  heroColors,
  heroMeta,
  narrators,
  otherBooks,
  seriesGroups,
  similarAuthors
} from './author';
import { toAuthors } from './authors';

function book(title: string, changes: Partial<Audiobook> = {}): Audiobook {
  return { ...fakeBook().book, status: 'not_started', progress: null, title, ...changes };
}

it('groups by series, with fractional indices before missing indices, then year and title', () => {
  const finished = book('End', { series: 'Winter', status: 'finished' });
  const a = book('A', { series: 'Fall', year: 2000 });
  const b = { ...a, title: 'B' };
  const c = book('C', { series: 'Fall', year: 1990 });
  const half = book('Half', { series: 'Fall', series_index: 2.5 });
  const first = book('First', { series: 'Fall', series_index: 1, status: 'finished' });
  const books = [finished, b, book('Solo'), half, c, a, first];
  expect(seriesGroups(books)).toEqual([
    { name: 'Fall', books: [first, half, c, a, b], done: 1, count: 5 },
    { name: 'Winter', books: [finished], done: 1, count: 1 }
  ]);
  expect(heroMeta(books)).toEqual({ books: 7, series: 2, durationMs: 140000 });
});

it('lists standalone books newest first, then by title, with unknown dates last', () => {
  const a = book('A', { year: 1999 });
  const b = book('B', { year: 1999 });
  const newer = book('C', { year: 2000 });
  const unknown = book('Unknown');
  const books = [b, unknown, a, newer];
  expect(otherBooks([...books, book('Other', { series: 'Fall' })])).toEqual([newer, a, b, unknown]);
  expect(heroMeta(books)).toEqual({ books: 4, series: 0, durationMs: 80000 });
});

it('counts whole finished books, partial progress and time left', () => {
  const active = fakeBook().book;
  expect(authorStats([active, book('New'), book('Done', { status: 'finished' })])).toEqual({
    finished: 1,
    total: 3,
    listenedMs: 32345,
    leftMs: 27655
  });
  expect(authorStats([{ ...active, duration_ms: 500 }]).leftMs).toBe(0);
});

it('counts a narrator once per book and recognizes either author name', () => {
  const names = ['A. North', 'Áda North'];
  expect(narrators([book('None')], names)).toEqual([]);
  expect(narrators([book('One', { narrators: ['ADA north'] })], names)).toBe('self');
  expect(narrators([book('Two', { narrators: ['A. North'] })], names)).toBe('self');
  const read = book('Three', { narrators: ['Mia'] });
  expect(narrators([read], names)).toEqual(['Mia']);
  expect(narrators([read, book('Four', { narrators: ['Ada', 'Ada', 'mia'] })], names)).toEqual([
    'Mia',
    'Ada'
  ]);
});

it.each(['it', 'en'] as const)('ranks matches and chooses the same first title in %s', (locale) => {
  const language = vi.spyOn(runtime, 'getLocale').mockReturnValue(locale);
  const entries = ['Ada North', 'A. West', 'B. East', 'C. South', 'D. Hill'].map((name, id) => ({
    id,
    name,
    tag_name: name
  }));
  const all = toAuthors(entries, [
    book('One', { genre: 'Mystery', author_ids: [0, 1, 2, 3] }),
    book('Two', { genre: 'Fantasy', author_ids: [0, 3] }),
    book('Three', { genre: 'Travel', author_ids: [1, 4], series: 'Inverno' })
  ]);
  try {
    const matches = [1, 2, 3].map((id) => ({
      id,
      name: entries[id].name,
      count: id === 3 ? 2 : 1,
      titles: [...all[id].books].reverse()
    }));
    const ordered = similarAuthors(matches);
    expect(ordered.map(({ author, count }) => [author.id, count])).toEqual([
      [3, 2],
      [2, 1],
      [1, 1]
    ]);
    for (const { author } of ordered) {
      expect(author.first).toEqual(all[author.id].first);
    }
    expect(ordered[2].author.first.title).toBe('Three');
  } finally {
    language.mockRestore();
  }
});

it('reuses the first palette when there is only one book', () => {
  const [bg, c1] = palette('One');
  expect(heroColors([book('One')])).toEqual({ bg, c1, c2: bg });
  expect(heroColors([book('One'), book('Two')]).c2).toBe(palette('Two')[0]);
});
