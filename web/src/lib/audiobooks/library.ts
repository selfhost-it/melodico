import { getLocale } from '../paraglide/runtime';
import type { Filter, Sort } from './state';
import type { Audiobook } from './types';

export function titleKey(title: string) {
  return title.trim().replace(/^(?:(?:il|lo|la|le|gli|i)\s+|l['’]\s*)/i, '');
}

export function summary(books: Audiobook[]) {
  return {
    books: books.length,
    chapters: books.reduce((sum, b) => sum + b.chapter_count, 0),
    duration: books.reduce((sum, b) => sum + b.duration_ms, 0),
    authors: new Set(books.flatMap((b) => b.authors)).size
  };
}

export function counts(books: Audiobook[]) {
  const result = { all: books.length, in_progress: 0, not_started: 0, finished: 0, series: 0 };
  for (const book of books) {
    result[book.status]++;
    if (book.series) result.series++;
  }
  return result;
}

function matches(b: Audiobook, filter: Filter) {
  return filter === 'all' || filter === b.status || (filter === 'series' && !!b.series);
}

export function selection(
  books: Audiobook[],
  query: string,
  filter: Filter,
  sort: Sort,
  current?: number
) {
  const normalize = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  const q = normalize(query.trim());
  const found = books.filter(
    (b) =>
      matches(b, filter) &&
      (!q || normalize([b.title, ...b.authors, ...b.narrators, b.series].join(' ')).includes(q))
  );
  const { compare } = new Intl.Collator(getLocale());
  const title = (a: Audiobook, b: Audiobook) => compare(titleKey(a.title), titleKey(b.title));
  const priority = (b: Audiobook) => (b.id === current ? 2 : b.status === 'in_progress' ? 1 : 0);
  return found.sort((a, b) => {
    if (filter === 'series') {
      const n = compare(a.series!, b.series!) || (a.series_index ?? 0) - (b.series_index ?? 0);
      if (n) return n;
    }
    switch (sort) {
      case 'added':
        return b.added_at - a.added_at;
      case 'played':
        return (
          priority(b) - priority(a) ||
          (b.progress?.updated_at ?? 0) - (a.progress?.updated_at ?? 0) ||
          b.added_at - a.added_at
        );
      case 'duration':
        return b.duration_ms - a.duration_ms || title(a, b);
      case 'author':
        return compare(a.authors[0] ?? '', b.authors[0] ?? '') || title(a, b);
      case 'title':
        return title(a, b);
    }
  });
}

export function seriesOf(book: Audiobook, books: Audiobook[]) {
  if (!book.series) return [];
  const { compare } = new Intl.Collator(getLocale());
  return books
    .filter((other) => other.series === book.series)
    .sort(
      (a, b) =>
        (a.series_index ?? Infinity) - (b.series_index ?? Infinity) || compare(a.title, b.title)
    );
}

export function moreByAuthor(book: Audiobook, books: Audiobook[]) {
  const author = book.author_ids[0];
  if (!author) return [];
  return books.filter(
    (other) =>
      other.id !== book.id &&
      other.author_ids.includes(author) &&
      (!book.series || other.series !== book.series)
  );
}
