import { QueryObserver } from '@tanstack/svelte-query';
import { afterEach, expect, it, vi } from 'vitest';
import { queryClient } from '../api/queries';
import { bookSelection, booksKey, listBooks, refreshBooks, saveProgress } from './api';
import { fakeBook } from './fake-book';
import { moreByAuthor, seriesOf } from './library';
import { authorStats } from '../authors/author';
import { matches, nextBook, sortAuthors, toAuthors } from '../authors/authors';

const full = [...booksKey, 'catalogue'];
const entries = [1, 2].map((id) => ({ id, name: 'Same Name', tag_name: 'Writer ' + id }));
const base = fakeBook().book;
const first = { ...base, id: 1, author_ids: [1, 2, 1], title: 'Ritòrno', series: 'Winter' };
const books = [
  first,
  { ...base, id: 2, author_ids: [2, 1], title: 'Il vento' },
  { ...base, id: 3, author_ids: [], series: 'Winter' },
  { ...base, id: 4, author_ids: [2] },
  { ...base, id: 5, author_ids: [] }
];
const byAuthor = bookSelection({ author: 1 });
const shelf = bookSelection({ related: first.id });

afterEach(() => {
  vi.unstubAllGlobals();
  queryClient.clear();
});

it('reuses a fresh catalogue while keeping coauthor and series selections separate', async () => {
  const fetch = vi.fn();
  vi.stubGlobal('fetch', fetch);
  queryClient.setQueryData(full, books);
  const related = await queryClient.fetchQuery(shelf);
  expect(related.map((b) => b.id)).toEqual([1, 2, 3]);
  expect(seriesOf(first, related)).toEqual(seriesOf(first, books));
  expect(moreByAuthor(first, related)).toEqual(moreByAuthor(first, books));
  expect(fetch).not.toHaveBeenCalled();
  fetch.mockResolvedValueOnce(Response.json({ items: books.slice(0, 2), total: 2 }));
  const selected = await queryClient.fetchQuery(byAuthor);
  expect(selected).toEqual(books.slice(0, 2));
  const [one] = toAuthors([entries[0]], selected);
  const all = toAuthors(entries, books);
  expect(one).toEqual(all[0]);
  expect(authorStats(one.books)).toEqual(authorStats(all[0].books));
  expect(matches(one, 'ritorno')).toBe(true);
  for (const sort of ['name', 'added', 'heard'] as const) {
    expect(sortAuthors([one, all[1]], sort)).toEqual(sortAuthors(all, sort));
  }
  expect(fetch).toHaveBeenCalledOnce();
  expect(queryClient.getQueryData(full)).toEqual(books);
});

it.each(['cold', 'invalidated', 'expired'])(
  'uses bounded pages with a %s catalogue',
  async (state) => {
    if (state === 'invalidated') {
      queryClient.setQueryData(full, books);
      await queryClient.invalidateQueries({ queryKey: booksKey });
    }
    if (state === 'expired')
      queryClient.setQueryData(full, books, { updatedAt: Date.now() - 30001 });
    const fetch = vi
      .fn()
      .mockResolvedValueOnce(Response.json({ items: [first], total: 2 }))
      .mockResolvedValueOnce(Response.json({ items: [books[1]], total: 2 }))
      .mockResolvedValueOnce(Response.json({ items: books.slice(0, 3), total: 3 }));
    vi.stubGlobal('fetch', fetch);
    expect(await queryClient.fetchQuery(byAuthor)).toEqual(books.slice(0, 2));
    expect(await queryClient.fetchQuery(shelf)).toEqual(books.slice(0, 3));
    expect(fetch.mock.calls.map(([url]) => url)).toEqual([
      '/api/audiobooks?sort=added&limit=200&offset=0&author_id=1',
      '/api/audiobooks?sort=added&limit=200&offset=1&author_id=1',
      '/api/audiobooks?sort=added&limit=200&offset=0&related_to=1'
    ]);
    expect(queryClient.getQueryData(full)).toEqual(state === 'cold' ? undefined : books);
  }
);

it('patches all loaded selections without extending freshness or clearing an invalidation', async () => {
  queryClient.setQueryData(full, books, { updatedAt: 1 });
  queryClient.setQueryData(byAuthor.queryKey, books.slice(0, 2));
  queryClient.setQueryData(shelf.queryKey, books.slice(0, 3));
  await queryClient.invalidateQueries({ queryKey: shelf.queryKey });
  vi.stubGlobal(
    'fetch',
    vi.fn().mockResolvedValueOnce(Response.json({ ...base.progress, position_ms: 1789 }))
  );
  await saveProgress(1, 1789, false);
  // The server ignores an automatic save after another device: the cards stay as they are.
  vi.stubGlobal('fetch', async () => new Response(null, { status: 204 }));
  expect(await saveProgress(1, 500, false)).toBeUndefined();
  for (const key of [full, byAuthor.queryKey]) {
    expect(queryClient.getQueryData<typeof books>(key)?.[0].progress?.position_ms).toBe(1789);
  }
  expect(queryClient.getQueryState(full)?.dataUpdatedAt).toBe(1);
  expect(queryClient.getQueryState(shelf.queryKey)?.isInvalidated).toBe(true);
});

it('matches a reopened book against its rescanned series and first credit', async () => {
  const fetch = vi.fn();
  vi.stubGlobal('fetch', fetch);
  queryClient.setQueryData(full, books);
  await queryClient.fetchQuery(shelf);
  await queryClient.invalidateQueries({ queryKey: booksKey });
  const changed = { ...first, series: 'Summer', author_ids: [2, 1] };
  const current = [changed, ...books.slice(1), { ...base, id: 6, series: 'Summer' }];
  queryClient.setQueryData(full, current);
  // The disabled detail query still holds the old card when the shelf mounts again.
  const related = await queryClient.fetchQuery(shelf);
  expect(seriesOf(changed, related)).toEqual(seriesOf(changed, current));
  expect(moreByAuthor(changed, related)).toEqual(moreByAuthor(changed, current));
  expect(fetch).not.toHaveBeenCalled();
});

it('asks for related books if the recent catalogue lacks the source', async () => {
  queryClient.setQueryData(full, books.slice(1));
  const result = books.slice(0, 3);
  const fetch = vi.fn().mockResolvedValueOnce(Response.json({ items: result, total: 3 }));
  vi.stubGlobal('fetch', fetch);
  await expect(queryClient.fetchQuery(shelf)).resolves.toEqual(result);
  expect(fetch.mock.calls[0][0]).toContain('&related_to=1');
});

it('replaces an initial Home read that predates a pause without delaying the save', async () => {
  const old = Promise.withResolvers<Response>();
  const fresh = Promise.withResolvers<Response>();
  const fetch = vi
    .fn()
    .mockReturnValueOnce(old.promise)
    .mockResolvedValueOnce(Response.json({ ...base.progress, position_ms: 1789 }))
    .mockReturnValueOnce(fresh.promise);
  vi.stubGlobal('fetch', fetch);
  const view = new QueryObserver(queryClient, {
    queryKey: [...booksKey, 'resume', 'home'],
    queryFn: async ({ signal }) => (await listBooks('sort=home&limit=7', signal)).items
  });
  const unsubscribe = view.subscribe(() => {});
  try {
    await saveProgress(1, 1789, false);
    old.resolve(Response.json({ items: [books[1]], total: 1 }));
    fresh.resolve(Response.json({ items: [first], total: 1 }));
    await vi.waitFor(() => expect(view.getCurrentResult().data).toEqual([first]));
    expect(fetch.mock.calls.map(([, options]) => options.method)).toEqual(['GET', 'PUT', 'GET']);
    expect(fetch.mock.calls[0][1].signal.aborted).toBe(true);
    expect(fetch.mock.calls[1][1].keepalive).toBe(true);
  } finally {
    unsubscribe();
  }
});

it('resumes the book started on another device after the catalogue loaded', async () => {
  const initial = books.slice(0, 2).map((book) => ({
    ...book,
    status: 'not_started' as const,
    progress: null
  }));
  queryClient.setQueryData(full, initial);
  expect(nextBook(initial).id).toBe(1);
  const items = [initial[0], books[1]];
  const fetch = vi.fn().mockResolvedValueOnce(Response.json({ items, total: 2 }));
  vi.stubGlobal('fetch', fetch);

  const actual = await queryClient.fetchQuery(byAuthor);
  expect(nextBook(actual).id).toBe(2);
  expect(authorStats(actual)).toEqual(authorStats(items));
  expect(fetch.mock.calls.map(([url]) => url)).toEqual([
    '/api/audiobooks?sort=added&limit=200&offset=0&author_id=1'
  ]);
});

it('prefers a newer complete catalogue over a recent related read on return', async () => {
  const items = books.slice(0, 3);
  const fetch = vi.fn().mockResolvedValueOnce(Response.json({ items, total: items.length }));
  vi.stubGlobal('fetch', fetch);
  const initial = await queryClient.fetchQuery(shelf);
  expect(initial[2].status).toBe('in_progress');
  // Navigating back without opening the catalogue still reuses the scoped GET.
  await queryClient.fetchQuery(shelf);
  const updated = {
    ...items[2],
    status: 'finished',
    progress: { ...base.progress, finished: true }
  };
  queryClient.setQueryData(full, [first, books[1], updated, ...books.slice(3)]);
  const latest = await queryClient.fetchQuery(shelf);
  expect(latest[2]).toEqual(updated);
  expect(fetch).toHaveBeenCalledOnce();
});

it('does not give a shelf derived from the catalogue a new freshness window', async () => {
  vi.useFakeTimers();
  try {
    const items = books.slice(0, 3);
    const fetch = vi.fn().mockResolvedValueOnce(Response.json({ items, total: items.length }));
    vi.stubGlobal('fetch', fetch);
    queryClient.setQueryData(full, books);
    vi.advanceTimersByTime(29000);
    await queryClient.fetchQuery(shelf);
    expect(fetch).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1001);
    await queryClient.fetchQuery(shelf);
    await queryClient.fetchQuery(shelf);
    expect(fetch.mock.calls.map(([url]) => url)).toEqual([
      '/api/audiobooks?sort=added&limit=200&offset=0&related_to=1'
    ]);
  } finally {
    vi.useRealTimers();
  }
});

it.each(['initial', 'refetch'])(
  'keeps confirmed progress when a late %s author read arrives',
  async (mode) => {
    const items = books
      .slice(0, 2)
      .map((book) => ({ ...book, status: 'not_started' as const, progress: null }));
    queryClient.setQueryData(full, items);
    if (mode === 'refetch') queryClient.setQueryData(byAuthor.queryKey, items);
    const old = Promise.withResolvers<Response>();
    const pause = { ...base.progress, position_ms: 9800 };
    const end = { ...base.progress, position_ms: 20000, finished: true };
    const fetch = vi
      .fn()
      .mockReturnValueOnce(old.promise)
      .mockResolvedValueOnce(Response.json(pause))
      .mockResolvedValueOnce(Response.json(end));
    vi.stubGlobal('fetch', fetch);
    const read = queryClient.fetchQuery(byAuthor);
    await saveProgress(1, 9800, false);
    await saveProgress(1, 20000, false);
    const expected = queryClient.getQueryData<typeof books>(full)!;
    expect(expected[0].status).toBe('finished');
    if (mode === 'refetch') expect(queryClient.getQueryData(byAuthor.queryKey)).toEqual(expected);
    old.resolve(Response.json({ items, total: 2 }));
    await read;
    const actual = queryClient.getQueryData<typeof books>(byAuthor.queryKey)!;
    expect(actual).toEqual(expected);
    expect(authorStats(actual)).toMatchObject({ finished: 1, listenedMs: 20000 });
    expect(fetch.mock.calls.map(([, options]) => options.method)).toEqual(['GET', 'PUT', 'PUT']);
  }
);

it('applies a pause to a pending detail but never to the next session', async () => {
  const detail = { ...fakeBook(), book: first };
  const existing = { queryKey: [...booksKey, 1], queryFn: () => old.promise };
  const old = Promise.withResolvers<typeof detail>();
  const fetch = vi
    .fn()
    .mockResolvedValueOnce(Response.json({ ...base.progress, position_ms: 9080 }));
  vi.stubGlobal('fetch', fetch);
  const read = queryClient.fetchQuery(existing);
  await saveProgress(1, 9080, false);
  old.resolve(detail);
  await read;
  expect(
    queryClient.getQueryData<typeof detail>(existing.queryKey)?.book.progress?.position_ms
  ).toBe(9080);
  queryClient.clear();
  await queryClient.fetchQuery(existing);
  expect(queryClient.getQueryData(existing.queryKey)).toEqual(detail);
});

it('drops pending progress when a read is cancelled before a replacement', async () => {
  const old = Promise.withResolvers<Response>();
  const fetch = vi
    .fn()
    .mockReturnValueOnce(old.promise)
    .mockResolvedValueOnce(Response.json({ ...base.progress, position_ms: 9080 }))
    .mockResolvedValueOnce(Response.json({ items: [first], total: 1 }));
  vi.stubGlobal('fetch', fetch);
  const read = queryClient.fetchQuery(byAuthor).catch(() => undefined);
  await saveProgress(1, 9080, false);
  await queryClient.cancelQueries({ queryKey: byAuthor.queryKey });
  await queryClient.fetchQuery(byAuthor);
  old.resolve(Response.json({ items: [], total: 0 }));
  await read;
  expect(queryClient.getQueryData(byAuthor.queryKey)).toEqual([first]);
});

it.each(['reset', 'resumed'])(
  'does not replay a patch on a replacement author read after another device %s the book',
  async (event) => {
    const prior = Promise.withResolvers<Response>();
    const items = [
      event === 'reset'
        ? { ...first, status: 'not_started', progress: null }
        : { ...first, progress: { ...first.progress, updated_at: 7 } }
    ];
    const fetch = vi
      .fn()
      .mockReturnValueOnce(prior.promise)
      .mockResolvedValueOnce(Response.json({ ...first.progress, updated_at: 3, finished: true }))
      .mockResolvedValueOnce(Response.json({ items, total: 1 }));
    vi.stubGlobal('fetch', fetch);
    queryClient.setQueryData(byAuthor.queryKey, [first]);
    const view = new QueryObserver(queryClient, byAuthor);
    const stop = view.subscribe(() => {});
    try {
      await saveProgress(1, 20_000, false);
      expect(view.getCurrentResult().data?.[0].status).toBe('finished');
      await refreshBooks();
      expect(fetch.mock.calls[0][1].signal.aborted).toBe(true);
      prior.resolve(Response.json({ items: [first], total: 1 }));
      expect(view.getCurrentResult().data).toEqual(items);
      expect(fetch).toHaveBeenCalledTimes(3);
    } finally {
      stop();
    }
  }
);
