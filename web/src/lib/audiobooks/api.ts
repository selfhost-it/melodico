import { goto } from '$app/navigation';
import { react, toApiError } from '../api/errors';
import { keys, queryClient } from '../api/queries';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { bookmarkTime } from './format';
import type { AudiobookProgress, Audiobook, AudiobookDetail, AudiobookBookmark } from './types';

export const booksKey = keys.audiobooks;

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

// Independent per page, including tabs. A closing page can have two PUTs in flight.
let clientId: number | undefined;
let sequence = 0;

export async function saveProgress(
  id: number,
  position: number,
  keepalive: boolean,
  signal?: AbortSignal
) {
  if (clientId === undefined) {
    const [high, low] = crypto.getRandomValues(new Uint32Array(2));
    clientId = (high & 0x1fffff) * 2 ** 32 + low;
  }
  const progress = await request<AudiobookProgress>(
    `audiobooks/${id}/progress`,
    'PUT',
    { position_ms: position, order: { client_id: clientId, sequence: ++sequence } },
    // A reload can follow a pause before pagehide sees another dirty position.
    true,
    signal
  );
  signal?.throwIfAborted();
  if (!keepalive) {
    const update = (book: Audiobook): Audiobook =>
      book.id === id
        ? { ...book, progress, status: progress.finished ? 'finished' : 'in_progress' }
        : book;
    queryClient.setQueryData<Audiobook[]>([...booksKey, 'catalogue'], (data) => data?.map(update));
    queryClient.setQueryData<AudiobookDetail>([...booksKey, id], (data) =>
      data ? { ...data, book: update(data.book) } : undefined
    );
    void queryClient.invalidateQueries({ queryKey: [...booksKey, 'resume'] });
  }
  return progress;
}

export async function markProgress(id: number, at: number | null, signal: AbortSignal) {
  if (at === null)
    await request<void>(`audiobooks/${id}/progress`, 'DELETE', undefined, true, signal);
  else await saveProgress(id, at, false, signal);
}

export const refreshBooks = () => queryClient.invalidateQueries({ queryKey: booksKey });

export const getBook = (id: number, signal?: AbortSignal) =>
  request<AudiobookDetail>(`audiobooks/${id}`, 'GET', undefined, false, signal);
export const listBooks = (queryString: string) =>
  request<{ items: Audiobook[]; total: number }>(`audiobooks?${queryString}`);

/** All pages for the library totals, series and related titles. */
export async function catalogue(signal: AbortSignal) {
  const books: Audiobook[] = [];
  while (!signal.aborted) {
    const { items, total } = await request<{ items: Audiobook[]; total: number }>(
      `audiobooks?sort=added&limit=200&offset=${books.length}`
    );
    books.push(...items);
    if (!items.length || books.length >= total) break;
  }
  return books;
}

const marksKey = ['library', 'bookmarks'];
const marksPath = (id: number) => `audiobooks/${id}/bookmarks`;
export const bookmarks = (id: number) => ({
  queryKey: [...marksKey, id],
  queryFn: () => request<AudiobookBookmark[]>(marksPath(id))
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
