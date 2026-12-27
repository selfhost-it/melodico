import { goto } from '$app/navigation';
import type { Query } from '@tanstack/svelte-query';
import { react, toApiError } from '../api/errors';
import { bookReadsAllowed } from '../api/track-refresh';
import { cancelInitialBooks, keys, queryClient } from '../api/queries';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { pageId } from '../player/gesture';
import { bookmarkTime } from './format';
import type {
  Audiobook,
  AudiobookBookmark,
  AudiobookDetail,
  AudiobookFilePosition,
  AudiobookProgress
} from './types';

export const booksKey = keys.audiobooks;
const catalogueKey = [...booksKey, 'catalogue'];

// Read the current check status at refetch time, including on focus or after a local save.
// Keep the observer mounted with its data while /me is pending.
export const booksEnabled = (enabled: boolean) => () => enabled && bookReadsAllowed(queryClient);

/** Same-origin session, including PUTs that need to outlive the page. */
export async function request<T>(
  path: string,
  method = 'GET',
  body?: unknown,
  keepalive = false,
  signal?: AbortSignal
): Promise<T> {
  const response = await fetch('/api/' + path, {
    method,
    signal,
    credentials: 'same-origin',
    keepalive,
    headers: body ? { 'Content-Type': 'application/json' } : undefined,
    body: JSON.stringify(body)
  });
  if (method === 'GET') signal?.throwIfAborted();
  if (!response.ok) {
    const error = await toApiError(response);
    signal?.throwIfAborted();
    react(error, location.pathname + location.search, {
      // The login URL includes the return path.
      // eslint-disable-next-line svelte/no-navigation-without-resolve
      signIn: (url) => void goto(url),
      notify: toast
    });
    throw error;
  }
  return response.status === 204 ? (undefined as T) : response.json();
}

// A read started before the PUT can replace the patch, even on a first load with no data.
// Keep only the latest confirmed position per book for the duration of that read.
// A replacement fetch can cancel its predecessor without an idle state in between.
const pending = new WeakMap<Promise<unknown>, Map<number, () => void>>();

function patchProgress(query: Query, id: number, patch: () => void) {
  const read = query.promise;
  if (read && query.state.fetchStatus !== 'idle') {
    const changes = pending.get(read) ?? new Map<number, () => void>();
    changes.set(id, patch);
    pending.set(read, changes);
  }
  if (!query.state.isInvalidated) patch();
}

queryClient.getQueryCache().subscribe((event) => {
  if (event.type !== 'updated' || event.action.type !== 'success' || event.action.manual) return;
  const read = event.query.promise;
  if (!read) return;
  const changes = pending.get(read);
  if (!changes) return;
  pending.delete(read);
  for (const patch of changes.values()) patch();
});

// A closing page can have two PUTs in flight.
let sequence = 0;

/** `automatic`: the page saves on its own, the user chose nothing. `file`: the point in the one that plays. */
export type SaveDetails = { automatic?: boolean; file?: AudiobookFilePosition };

/** Nothing comes back for a save the server ignores: the user went on with the book on another device. */
export async function saveProgress(
  id: number,
  position: number,
  skipCache: boolean,
  signal?: AbortSignal,
  { automatic = false, file }: SaveDetails = {}
) {
  const progress = await request<AudiobookProgress | undefined>(
    `audiobooks/${id}/progress`,
    'PUT',
    {
      position_ms: position,
      file,
      order: { client_id: pageId(), sequence: ++sequence, automatic }
    },
    // A reload can follow a pause before pagehide sees another dirty position.
    true,
    signal
  );
  signal?.throwIfAborted();
  if (progress && !skipCache) {
    const update = (book: Audiobook): Audiobook =>
      book.id === id
        ? { ...book, progress, status: progress.finished ? 'finished' : 'in_progress' }
        : book;
    // A position update does not refresh the rest of the catalogue, or a stale selection.
    const cache = queryClient.getQueryCache();
    for (const query of cache.findAll({ queryKey: catalogueKey })) {
      patchProgress(query, id, () => {
        queryClient.setQueryData<Audiobook[]>(
          query.queryKey,
          (data) => (data?.some((book) => book.id === id) ? data.map(update) : undefined),
          { updatedAt: query.state.dataUpdatedAt }
        );
      });
    }
    const detail = cache.find({ queryKey: [...booksKey, id] });
    if (detail)
      patchProgress(detail, id, () => {
        queryClient.setQueryData<AudiobookDetail>(
          detail.queryKey,
          (data) => (data ? { ...data, book: update(data.book) } : undefined),
          { updatedAt: detail.state.dataUpdatedAt }
        );
      });
    const queryKey = [...booksKey, 'resume'];
    cancelInitialBooks(queryClient, queryKey);
    void queryClient.invalidateQueries({ queryKey });
  }
  return progress;
}

export async function markProgress(id: number, at: number | null, signal: AbortSignal) {
  if (at === null)
    await request<void>(`audiobooks/${id}/progress`, 'DELETE', undefined, true, signal);
  else await saveProgress(id, at, false, signal);
}

export function refreshBooks() {
  cancelInitialBooks(queryClient);
  return queryClient.invalidateQueries({ queryKey: booksKey });
}

export const getBook = (id: number, signal?: AbortSignal) =>
  request<AudiobookDetail>(`audiobooks/${id}`, 'GET', undefined, false, signal);
export const bookDetail = (id: number, enabled = true) => ({
  enabled: booksEnabled(enabled),
  queryKey: [...booksKey, id],
  queryFn: ({ signal }: { signal: AbortSignal }) => getBook(id, signal)
});
export const listBooks = (queryString: string, signal?: AbortSignal) =>
  request<{ items: Audiobook[]; total: number }>(
    `audiobooks?${queryString}`,
    'GET',
    undefined,
    false,
    signal
  );

/** Return only a complete catalogue, even if a response races cancellation. */
export async function catalogue(signal: AbortSignal, filter = '') {
  signal.throwIfAborted();
  // Pages use separate read transactions. A scan can move the boundary without changing the total.
  for (let attempt = 0; attempt < 2; attempt++) {
    const books: Audiobook[] = [];
    const ids = new Set<number>();
    let expected: number | undefined;
    for (;;) {
      const { items, total } = await listBooks(
        `sort=added&limit=200&offset=${books.length}${filter}`,
        signal
      );
      signal.throwIfAborted();
      expected ??= total;
      if (expected !== total) break;
      for (const book of items) ids.add(book.id);
      books.push(...items);
      if (ids.size !== books.length) break;
      if (books.length === total) return books;
      if (!items.length || books.length > total) throw new Error('Inconsistent audiobook page');
    }
  }
  throw new Error('Inconsistent audiobook page');
}

const shelfLifetime = 30_000;
type Selection = { author: number } | { related: number };

/** Progress writes on another device send no event. Refresh the author's play choice on entry. */
export function bookSelection(scope: Selection, enabled = true) {
  const filter = 'author' in scope ? `author_id=${scope.author}` : `related_to=${scope.related}`;
  return {
    queryKey: [...catalogueKey, filter],
    enabled: booksEnabled(enabled),
    staleTime: ({ state }: { state: { dataUpdatedAt: number } }) => {
      if ('author' in scope) return 0;
      const full = queryClient.getQueryState(catalogueKey);
      // Re-select on return if the catalogue is newer or supplied this shelf.
      // Only a scoped read after the catalogue expired gets its own window.
      if (full?.data && full.dataUpdatedAt + shelfLifetime > state.dataUpdatedAt) return 0;
      return shelfLifetime;
    },
    queryFn: ({ signal }: { signal: AbortSignal }) => {
      signal.throwIfAborted();
      if ('author' in scope) return catalogue(signal, '&' + filter);
      const cached = queryClient.getQueryState<Audiobook[]>(catalogueKey);
      if (
        cached?.data &&
        !cached.isInvalidated &&
        Date.now() - cached.dataUpdatedAt < shelfLifetime
      ) {
        // A rescanned catalogue may be newer than the detail being refreshed on navigation.
        const source = cached.data.find((book) => book.id === scope.related);
        if (source) {
          const series = source.series;
          const author = source.author_ids[0];
          return cached.data.filter(
            (b) => (series && b.series === series) || (author && b.author_ids.includes(author))
          );
        }
      }
      return catalogue(signal, '&' + filter);
    }
  };
}

const marksKey = ['library', 'bookmarks'];
const marksPath = (id: number) => `audiobooks/${id}/bookmarks`;
export const bookmarks = (id: number) => ({
  queryKey: [...marksKey, id],
  enabled: booksEnabled(true),
  queryFn: ({ signal }: { signal: AbortSignal }) =>
    request<AudiobookBookmark[]>(marksPath(id), 'GET', undefined, false, signal)
});

export async function addBookmark(detail: AudiobookDetail, position: number) {
  try {
    const mark = await request<AudiobookBookmark>(marksPath(detail.book.id), 'POST', {
      position_ms: position
    });
    toast(m.book_saved(bookmarkTime(detail, mark)));
    void queryClient.invalidateQueries({ queryKey: marksKey });
    return mark;
  } catch {
    toast(m.error_generic());
  }
}

export async function deleteBookmark(id: number, mark: number) {
  try {
    await request<void>(marksPath(id) + '/' + mark, 'DELETE');
    void queryClient.invalidateQueries({ queryKey: marksKey });
  } catch {
    toast(m.error_generic());
  }
}

export async function editBookmark(detail: AudiobookDetail, mark: number, note: string) {
  try {
    const saved = await request<AudiobookBookmark>(
      marksPath(detail.book.id) + '/' + mark,
      'PATCH',
      {
        note: note.trim() || null
      }
    );
    toast(m.book_saved(bookmarkTime(detail, saved)));
    void queryClient.invalidateQueries({ queryKey: marksKey });
    return saved;
  } catch {
    toast(m.error_generic());
  }
}
