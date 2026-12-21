import { expect, it } from 'vitest';
import { counts, summary, titleKey, seriesOf, moreByAuthor, selection } from './library';
import type { Audiobook } from './types';

const base = {
  series: null,
  series_index: null,
  year: null,
  genre: null,
  description: null,
  cover_hash: null,
  favorite: false,
  rating: null,
  dominant_color: null,
  ambient_color: null,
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
    author_ids: [1],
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
    author_ids: [],
    narrators: ['Jo'],
    series: 'Sky',
    series_index: 1,
    added_at: 2,
    status: 'in_progress',
    progress: { ...progress, updated_at: 1 }
  },
  {
    ...base,
    id: 3,
    title: 'C',
    author_ids: [],
    authors: [],
    narrators: [],
    status: 'not_started',
    added_at: 3
  }
];
it('filters by status, searches authors and narrators and orders volumes', () => {
  expect(selection(books, 'lea', 'all', 'title')).toEqual([books[0]]);
  expect(selection(books, 'JO', 'in_progress', 'author')).toEqual([books[1]]);
  expect(selection(books, 'jo', 'not_started', 'title')).toEqual([]);
  expect(selection(books, '', 'series', 'title')).toEqual([books[1], books[0]]);
  expect(selection(books, '', 'all', 'added')[0]).toBe(books[2]);
});

it('orders numbered volumes before missing numbers and breaks ties by title', () => {
  const later = { ...books[0], id: 4, series_index: null, title: 'Z' };
  const earlier = { ...later, id: 5, title: 'E' };
  expect(seriesOf(books[0], [later, ...books, earlier])).toEqual([
    books[1],
    books[0],
    earlier,
    later
  ]);
  expect(seriesOf(books[2], books)).toEqual([]);
});

it('matches only the first author, including collaborations outside the current series', () => {
  const book = { ...books[0], authors: ['Léa', 'Kim'], author_ids: [1, 2] };
  const sameSeries = { ...books[1], authors: ['Léa'], author_ids: [1] };
  const other = { ...books[2], authors: ['Ada', 'LÉA'], author_ids: [3, 1] };
  const items = [book, sameSeries, other, { ...other, id: 4, authors: ['Kim'], author_ids: [2] }];
  expect(moreByAuthor(book, items)).toEqual([other]);
  expect(moreByAuthor({ ...book, series: null }, items)).toEqual([sameSeries, other]);
  expect(moreByAuthor(books[1], items)).toEqual([]);
});

it('ignores only complete leading Italian articles', () => {
  expect(
    [
      'Il nome della rosa',
      'L’amica geniale',
      "L' Isola",
      'Isola',
      'Gli',
      'Gli alberi',
      'The Road'
    ].map(titleKey)
  ).toEqual(['nome della rosa', 'amica geniale', 'Isola', 'Isola', 'Gli', 'alberi', 'The Road']);
});

it('orders the current book, progress and remaining books by listening and addition time', () => {
  const finished: Audiobook = {
    ...books[0],
    id: 4,
    status: 'finished',
    progress: { ...progress, updated_at: 9, finished: true }
  };
  const newer = { ...books[2], id: 5, added_at: 5 };
  const items = [finished, ...books, newer];
  expect(selection(items, '', 'all', 'played').map((b) => b.id)).toEqual([1, 2, 4, 5, 3]);
  expect(selection(items, '', 'all', 'played', 2).map((b) => b.id)).toEqual([2, 1, 4, 5, 3]);
  expect(selection(items, '', 'all', 'played', 5)[0]).toBe(newer);
});

it('counts all volumes, chapters, duration and distinct authors independently of selection', () => {
  const items = [...books, { ...books[2], id: 4, authors: ['Léa', 'Kim'], author_ids: [1, 2] }];
  expect(counts(items)).toEqual({ all: 4, in_progress: 2, finished: 0, not_started: 2, series: 2 });
  expect(summary(items)).toEqual({ books: 4, chapters: 8, duration: 48000, authors: 2 });
});

it('sorts by duration, title key and first author then title', () => {
  const a = { ...books[0], title: 'La barca', authors: ['Léa', 'Ada'], duration_ms: 23000 };
  const b = { ...books[1], title: 'Il albero', authors: ['Léa', 'Zoe'] };
  expect(selection([a, b], '', 'all', 'title')).toEqual([b, a]);
  expect(selection([a, b], '', 'all', 'author')).toEqual([b, a]);
  expect(selection([b, a], '', 'all', 'duration')).toEqual([a, b]);
});
