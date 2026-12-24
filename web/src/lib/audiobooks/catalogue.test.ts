import { QueryObserver } from '@tanstack/svelte-query';
import { afterEach, expect, it, vi } from 'vitest';
import { keys, queryClient } from '../api/queries';
import { refreshLibrary, resync } from '../api/track-refresh';
import { bookDetail, bookmarks, booksKey, catalogue } from './api';

const { goto, toast } = vi.hoisted(() => ({ goto: vi.fn(), toast: vi.fn() }));
vi.mock('$app/navigation', () => ({ goto }));
vi.mock('../components/toast.svelte', () => ({ toast }));

const key = [...booksKey, 'catalogue'];
const page = (id: number, total = 2) => Response.json({ items: [{ id }], total });
const denied = (status: number) =>
  Response.json(
    { error: { code: status === 401 ? 'unauthorized' : 'forbidden_library' } },
    { status }
  );

afterEach(() => {
  queryClient.clear();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

it('does not request even the first page after cancellation', async () => {
  const fetch = vi.fn();
  vi.stubGlobal('fetch', fetch);
  await expect(catalogue(AbortSignal.abort())).rejects.toMatchObject({ name: 'AbortError' });
  expect(fetch).not.toHaveBeenCalled();
});

it('discards a delayed first page even when fetch ignores cancellation', async () => {
  const controller = new AbortController();
  const response = Promise.withResolvers<Response>();
  const fetch = vi.fn().mockReturnValueOnce(response.promise);
  vi.stubGlobal('fetch', fetch);
  const books = catalogue(controller.signal);
  controller.abort();
  response.resolve(page(1));
  await expect(books).rejects.toBe(controller.signal.reason);
  expect(fetch).toHaveBeenCalledExactlyOnceWith(
    '/api/audiobooks?sort=added&limit=200&offset=0',
    expect.objectContaining({ method: 'GET', signal: controller.signal })
  );
});

it('interrupts a pending fetch on the second page without requesting a third', async () => {
  const controller = new AbortController();
  const started = Promise.withResolvers<AbortSignal>();
  const fetch = vi
    .fn()
    .mockResolvedValueOnce(page(1, 3))
    .mockImplementationOnce(
      (_url: string, { signal }: { signal: AbortSignal }) =>
        new Promise((_resolve, reject) => {
          started.resolve(signal);
          signal.addEventListener('abort', () => reject(signal.reason));
        })
    );
  vi.stubGlobal('fetch', fetch);
  const books = catalogue(controller.signal);
  expect(await started.promise).toBe(controller.signal);
  controller.abort();
  await expect(books).rejects.toBe(controller.signal.reason);
  expect(fetch).toHaveBeenCalledTimes(2);
  expect(fetch.mock.calls[1][0]).toContain('offset=1');
});

it('rejects a cancelled load even while decoding the last page', async () => {
  const controller = new AbortController();
  const started = Promise.withResolvers<void>();
  const body = Promise.withResolvers<unknown>();
  const response = page(1, 1);
  vi.spyOn(response, 'json').mockImplementation(() => {
    started.resolve();
    return body.promise;
  });
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(response));
  const result = catalogue(controller.signal);
  await started.promise;
  controller.abort();
  body.resolve({ items: [{ id: 1 }], total: 1 });
  await expect(result).rejects.toBe(controller.signal.reason);
});

it('does not notify after cancellation while decoding a forbidden response', async () => {
  vi.stubGlobal('location', { pathname: '/audiobooks', search: '' });
  const controller = new AbortController();
  const response = denied(403);
  const copy = response.clone();
  vi.spyOn(response, 'clone').mockReturnValue(copy);
  const reading = Promise.withResolvers<void>();
  const body = Promise.withResolvers<unknown>();
  vi.spyOn(copy, 'json').mockImplementation(() => {
    reading.resolve();
    return body.promise;
  });
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(response));
  const result = catalogue(controller.signal);
  await reading.promise;
  controller.abort();
  body.resolve({ error: { code: 'forbidden_library' } });
  await expect(result).rejects.toBe(controller.signal.reason);
  expect(toast).not.toHaveBeenCalled();
});

it('cancels the shared query only after the last view leaves', async () => {
  const started = Promise.withResolvers<AbortSignal>();
  const fetch = vi.fn(
    (_url: string, { signal }: { signal: AbortSignal }) =>
      new Promise<Response>((_resolve, reject) => {
        started.resolve(signal);
        signal.addEventListener('abort', () => reject(signal.reason));
      })
  );
  vi.stubGlobal('fetch', fetch);
  const observe = () =>
    new QueryObserver(queryClient, {
      queryKey: key,
      queryFn: ({ signal }) => catalogue(signal)
    }).subscribe(() => {});
  const leaveBooks = observe();
  const leaveAuthors = observe();
  const signal = await started.promise;
  leaveBooks();
  expect(signal.aborted).toBe(false);
  leaveAuthors();
  expect(signal.aborted).toBe(true);
  expect(fetch).toHaveBeenCalledOnce();
  expect(queryClient.getQueryData(key)).toBeUndefined();
});

it.each([200, 401, 403])(
  'isolates a late %i for the previous account from a complete reload',
  async (status) => {
    vi.stubGlobal('location', { pathname: '/authors', search: '' });
    const slow = Promise.withResolvers<Response>();
    const started = Promise.withResolvers<AbortSignal>();
    const fetch = vi
      .fn()
      .mockResolvedValueOnce(page(1, 3))
      .mockImplementationOnce((_url: string, { signal }: { signal: AbortSignal }) => {
        started.resolve(signal);
        return slow.promise;
      })
      .mockResolvedValueOnce(page(7))
      .mockResolvedValueOnce(page(8));
    vi.stubGlobal('fetch', fetch);

    let load!: ReturnType<typeof catalogue>;
    const reload = () =>
      queryClient.fetchQuery({
        queryKey: key,
        queryFn: ({ signal }) => {
          load = catalogue(signal);
          return load;
        }
      });
    const previous = reload();
    const signal = await started.promise;
    const pending = load;
    expect(queryClient.getQueryData(key)).toBeUndefined();
    queryClient.clear();
    await expect(previous).rejects.toThrow();
    expect(signal.aborted).toBe(true);
    await expect(reload()).resolves.toEqual([{ id: 7 }, { id: 8 }]);

    slow.resolve(status === 200 ? page(2, 3) : denied(status));
    await expect(pending).rejects.toBe(signal.reason);
    expect(queryClient.getQueryData(key)).toEqual([{ id: 7 }, { id: 8 }]);
    expect(fetch).toHaveBeenCalledTimes(4);
    expect(goto).not.toHaveBeenCalled();
    expect(toast).not.toHaveBeenCalled();
  }
);

it.each([401, 403])('still reacts to an actual %i', async (status) => {
  vi.stubGlobal('location', { pathname: '/audiobooks', search: '' });
  vi.stubGlobal('fetch', vi.fn().mockResolvedValueOnce(denied(status)));
  await expect(catalogue(new AbortController().signal)).rejects.toMatchObject({ status });
  if (status === 401) expect(goto).toHaveBeenCalledWith('/login?next=%2Faudiobooks');
  else expect(toast).toHaveBeenCalledOnce();
});

it('rejects an empty page before the advertised end', async () => {
  const fetch = vi
    .fn()
    .mockResolvedValueOnce(page(1))
    .mockResolvedValueOnce(Response.json({ items: [], total: 2 }));
  vi.stubGlobal('fetch', fetch);
  await expect(catalogue(new AbortController().signal)).rejects.toThrow('Inconsistent');
  expect(fetch).toHaveBeenCalledTimes(2);
});

it.each([
  { total: 202, ids: [200, 201], filter: '' },
  { total: 202, ids: [201, 202], filter: '&related_to=1' },
  { total: 201, ids: [200], filter: '&author_id=3' }
])(
  'restarts from zero after a moving page boundary ($filter, $total)',
  async ({ total, ids, filter }) => {
    const initial = Array.from({ length: 200 }, (_, i) => ({ id: i + 1 }));
    const current = [{ id: 202 }, ...initial, { id: 201 }].slice(0, total);
    const fetch = vi
      .fn()
      .mockResolvedValueOnce(Response.json({ items: initial, total: 201 }))
      .mockResolvedValueOnce(Response.json({ items: ids.map((id) => ({ id })), total }))
      .mockResolvedValueOnce(Response.json({ items: current.slice(0, 200), total }))
      .mockResolvedValueOnce(Response.json({ items: current.slice(200), total }));
    vi.stubGlobal('fetch', fetch);

    await expect(catalogue(new AbortController().signal, filter)).resolves.toEqual(current);
    expect(fetch.mock.calls.map(([url]) => url)).toEqual(
      [0, 200, 0, 200].map(
        (offset) => '/api/audiobooks?sort=added&limit=200&offset=' + offset + filter
      )
    );
  }
);

it('stops after one restart if duplicate IDs persist', async () => {
  const fetch = vi.fn(async () => page(1));
  vi.stubGlobal('fetch', fetch);
  await expect(catalogue(new AbortController().signal)).rejects.toThrow('Inconsistent');
  expect(fetch).toHaveBeenCalledTimes(4);
});

it.each([401, 403])('reacts only to the current detail after a delayed %i', async (status) => {
  vi.stubGlobal('location', { pathname: '/audiobooks/1', search: '' });
  const old = Promise.withResolvers<Response>();
  const fetch = vi.fn().mockReturnValueOnce(old.promise).mockResolvedValueOnce(denied(403));
  vi.stubGlobal('fetch', fetch);
  const detail = new QueryObserver(queryClient, bookDetail(1));
  const stop = detail.subscribe(() => {});
  try {
    const refreshed = refreshLibrary(queryClient);
    old.resolve(denied(status));
    await refreshed;
    expect(fetch).toHaveBeenCalledTimes(2);
    expect(detail.getCurrentResult().error).toMatchObject({ status: 403 });
    expect(goto).not.toHaveBeenCalled();
    expect(toast).toHaveBeenCalledOnce();
    expect(fetch.mock.calls[0][1].signal.aborted).toBe(true);
    expect(fetch.mock.calls[1][1].signal.aborted).toBe(false);
  } finally {
    stop();
  }
});

it('cancels the bookmark request when a detail leaves', async () => {
  const slow = Promise.withResolvers<Response>();
  const fetch = vi.fn().mockReturnValueOnce(slow.promise);
  vi.stubGlobal('fetch', fetch);
  vi.stubGlobal('location', { pathname: '/audiobooks/1', search: '' });
  const marks = bookmarks(1);
  let pending!: ReturnType<typeof marks.queryFn>;
  const stop = new QueryObserver(queryClient, {
    queryKey: marks.queryKey,
    queryFn: ({ signal }) => {
      pending = marks.queryFn({ signal });
      return pending;
    }
  }).subscribe(() => {});
  stop();
  slow.resolve(denied(403));
  await expect(pending).rejects.toMatchObject({ name: 'AbortError' });
  expect(fetch.mock.calls[0][1].signal?.aborted).toBe(true);
  expect(toast).not.toHaveBeenCalled();
});

it('holds automatic detail reads on focus and local invalidation during a rights check', async () => {
  const who = Promise.withResolvers<{ id: number; libraries: string[] }>();
  queryClient.setQueryData(keys.me, { id: 1, libraries: ['audiobooks'] });
  const me = new QueryObserver(queryClient, {
    queryKey: keys.me,
    queryFn: () => who.promise,
    staleTime: Infinity
  });
  const stopMe = me.subscribe(() => {});
  const options = bookDetail(1);
  const old = { book: { id: 1, title: 'old' } };
  const latest = { book: { id: 1, title: 'new' } };
  queryClient.setQueryData(options.queryKey, old);
  const fetch = vi.fn().mockResolvedValueOnce(Response.json(latest));
  vi.stubGlobal('fetch', fetch);
  resync(queryClient, true);
  const view = new QueryObserver(queryClient, options);
  const stop = view.subscribe(() => {});
  try {
    queryClient.getQueryCache().onFocus();
    await queryClient.invalidateQueries({ queryKey: booksKey });
    expect(fetch).not.toHaveBeenCalled();
    expect(view.getCurrentResult().data).toEqual(old);
    // An ordinary account refresh can supersede the rights check.
    const replacement = queryClient.invalidateQueries({ queryKey: keys.me });
    await refreshLibrary(queryClient);
    expect(fetch).not.toHaveBeenCalled();
    who.resolve({ id: 1, libraries: ['audiobooks'] });
    await replacement;
    await vi.waitFor(() => expect(view.getCurrentResult().data).toEqual(latest));
    expect(fetch).toHaveBeenCalledOnce();
  } finally {
    stop();
    stopMe();
  }
});

it.each([true, false])(
  'keeps book reads live during an ordinary profile refresh (cached: %s)',
  async (cached) => {
    const user = { id: 1, libraries: ['audiobooks'] };
    const who = Promise.withResolvers<typeof user>();
    queryClient.setQueryData(keys.me, user);
    const me = new QueryObserver(queryClient, {
      queryKey: keys.me,
      queryFn: () => who.promise,
      staleTime: Infinity
    });
    const stopMe = me.subscribe(() => {});
    const options = bookDetail(1);
    if (cached) queryClient.setQueryData(options.queryKey, { book: { id: 1, title: 'old' } });
    const latest = { book: { id: 1, title: 'new' } };
    const fetch = vi.fn(async () => Response.json(latest));
    vi.stubGlobal('fetch', fetch);
    const checked = queryClient.invalidateQueries({ queryKey: keys.me });
    const view = new QueryObserver(queryClient, { ...options, staleTime: Infinity });
    const stop = view.subscribe(() => {});
    try {
      await refreshLibrary(queryClient);
      who.resolve(user);
      await checked;
      expect(view.getCurrentResult().data).toEqual(latest);
    } finally {
      stop();
      stopMe();
    }
  }
);
