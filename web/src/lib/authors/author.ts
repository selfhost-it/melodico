import type { components } from '../api/schema';
import type { Audiobook } from '../audiobooks/types';
import { palette } from '../components/cover';
import { getLocale } from '../paraglide/runtime';
import { bookOrder, listened, normalize, sortName } from './authors';

export function seriesGroups(books: Audiobook[]) {
  const groups = new Map<string, Audiobook[]>();
  for (const book of books) {
    if (!book.series) continue;
    const series = groups.get(book.series);
    if (series) series.push(book);
    else groups.set(book.series, [book]);
  }
  return [...groups]
    .sort(([a], [b]) => a.localeCompare(b, getLocale()))
    .map(([name, volumes]) => ({
      name,
      books: volumes.sort(bookOrder),
      done: volumes.filter((b) => b.status === 'finished').length,
      count: volumes.length
    }));
}

export function otherBooks(books: Audiobook[]) {
  return books
    .filter((b) => !b.series)
    .sort(
      (a, b) =>
        (b.year ?? -Infinity) - (a.year ?? -Infinity) || a.title.localeCompare(b.title, getLocale())
    );
}

export function heroMeta(books: Audiobook[]) {
  return {
    books: books.length,
    series: new Set(books.map((b) => b.series).filter(Boolean)).size,
    durationMs: books.reduce((total, b) => total + b.duration_ms, 0)
  };
}

export function authorStats(books: Audiobook[]) {
  const listenedMs = books.reduce((sum, book) => sum + listened(book), 0);
  return {
    finished: books.filter((b) => b.status === 'finished').length,
    total: books.length,
    listenedMs,
    leftMs: Math.max(0, heroMeta(books).durationMs - listenedMs)
  };
}

export function narrators(books: Audiobook[], names: string[]) {
  const readers = new Map<string, { name: string; count: number }>();
  for (const book of books) {
    const seen = new Set<string>();
    for (const name of book.narrators) {
      const key = normalize(name.trim());
      if (!key || seen.has(key)) continue;
      seen.add(key);
      const reader = readers.get(key);
      if (reader) reader.count++;
      else readers.set(key, { name: name.trim(), count: 1 });
    }
  }
  if (readers.size === 1 && names.some((name) => readers.has(normalize(name)))) return 'self';
  return [...readers.values()]
    .sort((a, b) => b.count - a.count || a.name.localeCompare(b.name, getLocale()))
    .map((reader) => reader.name);
}

export function heroColors(books: Audiobook[]) {
  const [bg, c1] = palette(books[0].title);
  const [c2] = palette((books[1] ?? books[0]).title);
  return { bg, c1, c2 };
}

export type Match = components['schemas']['AudiobookSimilarAuthor'];

/** Use the same locale and first title as the Authors page, including books in other genres. */
export function similarAuthors(matches: Match[]) {
  return matches
    .map(({ count, titles, ...entry }) => ({
      author: {
        ...entry,
        sortName: sortName(entry.name, entry.sort_name),
        first: [...titles].sort(bookOrder)[0]
      },
      count
    }))
    .sort(
      (a, b) => b.count - a.count || a.author.sortName.localeCompare(b.author.sortName, getLocale())
    );
}
