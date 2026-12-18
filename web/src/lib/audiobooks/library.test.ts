import { expect, it } from 'vitest';
import { current, otherNarrations, selection } from './library';
import type { Audiobook } from './types';

const base = {
  series: null,
  series_index: null,
  year: null,
  genre: null,
  description: null,
  cover_hash: null,
  format_summary: null,
  kind: 'files',
  duration_ms: 12000,
  chapter_count: 2,
  progress: null
} as const;
const progress = { position_ms: 1000, chapter_idx: 0, started_at: 1, finished: false };
const books: Audiobook[] = [
  {
    ...base,
    id: 1,
    title: 'A',
    authors: ['Léa'],
    narrators: [],
    series: 'Sky',
    series_index: 2,
    added_at: 1,
    status: 'in_progress',
    progress: { ...progress, updated_at: 3 }
  },
  {
    ...base,
    id: 2,
    title: 'B',
    authors: [],
    narrators: ['Jo'],
    series: 'Sky',
    series_index: 1,
    added_at: 2,
    status: 'in_progress',
    progress: { ...progress, updated_at: 1 }
  },
  { ...base, id: 3, title: 'C', authors: [], narrators: [], status: 'not_started', added_at: 3 }
];
it('resumes the most recently played book ahead of newer additions', () => {
  expect(current(books)).toBe(books[0]);
  expect(current(books.slice(2))).toBe(books[2]);
  expect(current([])).toBeUndefined();
});
it('filters by status, searches authors and narrators and orders volumes', () => {
  expect(selection(books, 'lea', 'all', 'title')).toEqual([books[0]]);
  expect(selection(books, 'JO', 'in_progress', 'author')).toEqual([books[1]]);
  expect(selection(books, 'jo', 'not_started', 'title')).toEqual([]);
  expect(selection(books, '', 'series', 'title')).toEqual([books[1], books[0]]);
  expect(selection(books, '', 'all', 'recent')[0]).toBe(books[2]);
});

it('follows the resume result for books played in the same second', () => {
  const latest = { ...books[1], progress: books[0].progress };
  expect(current([books[0], latest], latest)).toBe(latest);
});

it('keeps other authors in the same series on a narrator shelf', () => {
  const book = { ...books[0], narrators: ['Jo'] };
  const unrelated = { ...books[2], narrators: ['Jo', 'Bo'] };
  const coauthor = { ...unrelated, id: 4, authors: ['Kim', 'Léa'] };
  const others = [book, books[1], unrelated, coauthor, { ...books[2], id: 5 }];
  expect(otherNarrations(book, others, 'Jo')).toEqual([books[1], unrelated]);
  expect(otherNarrations({ ...book, series: null }, others, 'Jo')).toEqual([books[1], unrelated]);
});
