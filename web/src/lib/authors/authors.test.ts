import { expect, it } from 'vitest';
import { fakeBook } from '../audiobooks/fake-book';
import type { Audiobook } from '../audiobooks/types';
import {
  bookOrder,
  featured,
  genreCounts,
  listened,
  matches,
  nextAction,
  nextBook,
  sortAuthors,
  sortName,
  toAuthors
} from './authors';

const entries = [
  { id: 1, name: 'Daniel Brook', tag_name: 'Daniel Brook', image: 'portrait' },
  { id: 2, name: 'Zoë Élan', tag_name: 'Zoë Élan', image: null },
  { id: 3, name: 'Solo', tag_name: 'Solo', image: null }
];

function book(id: number, changes: Partial<Audiobook> = {}): Audiobook {
  return {
    ...fakeBook().book,
    id,
    title: `Volume ${id}`,
    author_ids: [1],
    status: 'not_started',
    progress: null,
    ...changes
  };
}

const reading = { ...fakeBook().book, author_ids: [1] };
const finished = book(4, { status: 'finished' });

it('sorts by the last word unless the name already has a comma or a custom key', () => {
  expect(sortName('Daniel Brook')).toBe('Brook, Daniel');
  expect(sortName('Ana Maria Lee')).toBe('Lee, Ana Maria');
  expect(sortName('North, Ada')).toBe('North, Ada');
  expect(sortName('Solo')).toBe('Solo');
  expect(sortName('Ada de Silva', 'de Silva, Ada')).toBe('de Silva, Ada');
});

it('groups shared credits once, orders genres by frequency and counts authors per genre', () => {
  const shared = book(1, { genre: 'Mystery', author_ids: [2, 1, 1], added_at: 20 });
  const series = book(2, { genre: 'Mystery', series: 'Sky' });
  const list = toAuthors(entries, [
    shared,
    series,
    { ...reading, genre: 'Fantasy' },
    finished,
    book(5, { author_ids: [] })
  ]);
  expect(list).toHaveLength(2);
  expect(list[0]).toMatchObject({
    ...entries[0],
    sortName: 'Brook, Daniel',
    letter: 'B',
    first: series,
    durationMs: 80000,
    listenedMs: 32345,
    addedAt: 20,
    genres: ['Mystery', 'Fantasy']
  });
  expect(list[0].books).toHaveLength(4);
  expect(list[1].books).toEqual([shared]);
  expect(list[1].letter).toBe('E');
  expect(genreCounts(list)).toEqual([
    ['Mystery', 2],
    ['Fantasy', 1]
  ]);
});

it('counts progress, the full finished duration or zero', () => {
  expect(listened(reading)).toBe(12345);
  expect(listened(finished)).toBe(20000);
  expect(listened(book(1))).toBe(0);
});

it('orders volumes ahead of individual books, with missing indices and years last', () => {
  const books = [
    book(1, { title: 'Z' }),
    book(2, { year: 1990 }),
    book(3, { series: 'Sky' }),
    book(4, { series: 'Sky', series_index: 2.5 }),
    book(5, { series: 'Sky', series_index: 2 }),
    book(6, { series: 'Cloud' }),
    book(7, { title: 'A' })
  ];
  expect([...books].sort(bookOrder).map((b) => b.id)).toEqual([6, 5, 4, 3, 2, 7, 1]);
  expect(nextBook(books)).toBe(books[5]);
  expect(nextBook(books.slice(0, 5))).toBe(books[4]);
  expect(nextBook([finished, { ...finished, id: 5, year: 1990 }]).id).toBe(5);
});

it('keeps the player selection before the most recent unfinished book', () => {
  const latest = { ...reading, id: 2, progress: { ...reading.progress!, updated_at: 2 } };
  const books = [finished, book(1), reading, latest];
  expect(nextBook(books, reading.id)).toBe(reading);
  expect(nextBook(books, 99)).toBe(latest);
  expect(nextBook(books)).toBe(latest);
  expect(nextAction(reading, true, true)).toBe('pause');
  expect(nextAction(book(1), true, false)).toBe('resume');
  expect(nextAction(reading, false, false)).toBe('resume');
  expect(nextAction(book(1), false, true)).toBe('start');
  expect(nextAction(finished, false, false)).toBe('again');
});

it('breaks listening and addition ties by surname and ranks up to three positive totals', () => {
  const [brook] = toAuthors(entries, [book(1)]);
  const ada = { ...brook, name: 'Ada Brook', sortName: 'Brook, Ada', listenedMs: 2 };
  const north = { ...brook, name: 'Bea North', sortName: 'North, Bea', listenedMs: 2, addedAt: 2 };
  const list = [north, brook, ada];
  expect(sortAuthors(list, 'name')).toEqual([ada, brook, north]);
  expect(sortAuthors(list, 'heard')).toEqual([ada, north, brook]);
  expect(sortAuthors(list, 'added')).toEqual([north, ada, brook]);
  expect(featured(list)).toEqual([ada, north]);
  const top = { ...brook, listenedMs: 3 };
  expect(featured([...list, top, { ...brook, listenedMs: 1 }])).toEqual([top, ada, north]);
});

it('matches both names after a rename and any book title regardless of case and accents', () => {
  const [author] = toAuthors(entries, [book(1, { author_ids: [2], title: 'Il caffè' })]);
  const renamed = { ...author, name: 'Z. Élan' };
  expect(matches(renamed, '  zoe ELAN  ')).toBe(true);
  expect(matches(renamed, 'z. elan')).toBe(true);
  expect(matches(author, 'caffe')).toBe(true);
  expect(matches(author, '')).toBe(true);
  expect(matches(author, 'north')).toBe(false);
});

it('uses the saved sort name for the alphabet and list order', () => {
  const list = toAuthors(
    [{ ...entries[0], sort_name: 'West, Daniel' }, entries[2]],
    [book(1), book(2, { author_ids: [3] })]
  );
  expect(list[0].letter).toBe('W');
  expect(sortAuthors(list, 'name').map((a) => a.id)).toEqual([3, 1]);
});
