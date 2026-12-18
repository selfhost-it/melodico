import type { Audiobook } from './types';

export type Filter = Audiobook['status'] | 'all' | 'series';
export type Sort = 'recent' | 'title' | 'author' | 'duration';

export function matches(b: Audiobook, filter: Filter) {
  return filter === 'all' || filter === b.status || (filter === 'series' && !!b.series);
}

export function selection(books: Audiobook[], query: string, filter: Filter, sort: Sort) {
  const normalize = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  const q = normalize(query.trim());
  const found = books.filter(
    (b) =>
      matches(b, filter) &&
      (!q || normalize([b.title, ...b.authors, ...b.narrators, b.series].join(' ')).includes(q))
  );
  const title = (a: Audiobook, b: Audiobook) => a.title.localeCompare(b.title);
  return found.sort((a, b) => {
    if (filter === 'series') {
      const n = a.series!.localeCompare(b.series!) || (a.series_index ?? 0) - (b.series_index ?? 0);
      if (n) return n;
    }
    switch (sort) {
      case 'recent':
        return b.added_at - a.added_at;
      case 'duration':
        return b.duration_ms - a.duration_ms || title(a, b);
      case 'author':
        return a.authors.join().localeCompare(b.authors.join()) || title(a, b);
      case 'title':
        return title(a, b);
    }
  });
}

export function current(books: Audiobook[], resume?: Audiobook) {
  // The server breaks ties between progress writes within one second, as on Home.
  if (resume) return resume;
  const active = books.filter((b) => b.status === 'in_progress');
  return (
    active.sort((a, b) => (b.progress?.updated_at ?? 0) - (a.progress?.updated_at ?? 0))[0] ??
    books.find((b) => b.status === 'not_started') ??
    books[0]
  );
}

export function otherNarrations(book: Audiobook, books: Audiobook[], narrator: string) {
  return books.filter(
    (other) =>
      other.id !== book.id &&
      other.narrators.includes(narrator) &&
      !other.authors.some((author) => book.authors.includes(author))
  );
}
