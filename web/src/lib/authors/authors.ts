import type { components } from '../api/schema';
import type { Audiobook } from '../audiobooks/types';
import { getLocale } from '../paraglide/runtime';
import { letterOf } from '../virtual/letters';
import type { AuthorsState } from './state';

type Entry = components['schemas']['AudiobookAuthor'];
export type Author = Entry & {
  sortName: string;
  letter: string;
  books: Audiobook[];
  genres: string[];
  durationMs: number;
  listenedMs: number;
  addedAt: number;
  first: Audiobook;
};

export function sortName(name: string, override?: string | null): string {
  if (override) return override;
  if (name.includes(',')) return name;
  const words = name.trim().split(/\s+/);
  return words.length === 1 ? name : `${words.pop()}, ${words.join(' ')}`;
}

export function listened(book: Audiobook): number {
  if (book.status === 'finished') return book.duration_ms;
  return book.status === 'in_progress' ? (book.progress?.position_ms ?? 0) : 0;
}

/** Series first. Missing volume numbers and years go after known values. */
export function bookOrder(
  a: components['schemas']['AudiobookTitle'],
  b: components['schemas']['AudiobookTitle']
): number {
  if (a.series === null && b.series !== null) return 1;
  if (b.series === null && a.series !== null) return -1;
  return (
    (a.series ?? '').localeCompare(b.series ?? '', getLocale()) ||
    (a.series_index ?? Infinity) - (b.series_index ?? Infinity) ||
    (a.year ?? Infinity) - (b.year ?? Infinity) ||
    a.title.localeCompare(b.title, getLocale())
  );
}

function counts(names: string[]): [string, number][] {
  const result = new Map<string, number>();
  for (const name of names) result.set(name, (result.get(name) ?? 0) + 1);
  return [...result].sort(([a, x], [b, y]) => y - x || a.localeCompare(b, getLocale()));
}

export function toAuthors(entries: Entry[], books: Audiobook[]): Author[] {
  const byAuthor = new Map<number, Audiobook[]>();
  for (const book of books) {
    // Repeated credits, including case variants, still describe one book.
    for (const id of new Set(book.author_ids)) {
      const group = byAuthor.get(id);
      if (group) group.push(book);
      else byAuthor.set(id, [book]);
    }
  }

  const result: Author[] = [];
  for (const entry of entries) {
    const group = byAuthor.get(entry.id);
    if (!group) continue;
    group.sort(bookOrder);
    const key = sortName(entry.name, entry.sort_name);
    const genres = counts(group.flatMap((b) => (b.genre ? [b.genre] : [])));
    result.push({
      ...entry,
      sortName: key,
      letter: letterOf(key),
      books: group,
      first: group[0],
      genres: genres.map(([name]) => name),
      durationMs: group.reduce((sum, b) => sum + b.duration_ms, 0),
      listenedMs: group.reduce((sum, b) => sum + listened(b), 0),
      addedAt: group.reduce((latest, b) => Math.max(latest, b.added_at), group[0].added_at)
    });
  }
  return result;
}

/** Keep the current book, then prefer the latest unfinished listen to a fresh start or replay. */
export function nextBook(books: Audiobook[], selectedId?: number): Audiobook {
  let active: Audiobook | undefined;
  let fresh: Audiobook | undefined;
  let first = books[0];
  for (const book of books) {
    if (book.id === selectedId) return book;
    if (bookOrder(book, first) < 0) first = book;
    if (book.status === 'not_started' && (!fresh || bookOrder(book, fresh) < 0)) fresh = book;
    if (
      book.status === 'in_progress' &&
      (!active || (book.progress?.updated_at ?? 0) > (active.progress?.updated_at ?? 0))
    ) {
      active = book;
    }
  }
  return active ?? fresh ?? first;
}

export function nextAction(book: Audiobook, selected: boolean, playing: boolean) {
  if (selected && playing) return 'pause';
  if (selected || book.status === 'in_progress') return 'resume';
  return book.status === 'finished' ? 'again' : 'start';
}

export function sortAuthors(list: Author[], sort: AuthorsState['sort']): Author[] {
  const byName = new Intl.Collator(getLocale(), { sensitivity: 'base' });
  return [...list].sort((a, b) => {
    if (sort === 'heard' && a.listenedMs !== b.listenedMs) return b.listenedMs - a.listenedMs;
    if (sort === 'added' && a.addedAt !== b.addedAt) return b.addedAt - a.addedAt;
    return byName.compare(a.sortName, b.sortName) || byName.compare(a.name, b.name);
  });
}

export function genreCounts(list: Author[]): [string, number][] {
  return counts(list.flatMap((author) => author.genres));
}

export function featured(list: Author[]): Author[] {
  return sortAuthors(
    list.filter((a) => a.listenedMs > 0),
    'heard'
  ).slice(0, 3);
}

export const normalize = (text: string) =>
  text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

export function matches(author: Author, query: string): boolean {
  const q = normalize(query.trim());
  return (
    !q ||
    normalize(author.name).includes(q) ||
    (author.tag_name !== author.name && normalize(author.tag_name).includes(q)) ||
    author.books.some((b) => normalize(b.title).includes(q))
  );
}
