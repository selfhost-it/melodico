import { beforeEach, describe, expect, it, vi } from 'vitest';
import { applyEvent, userData } from '../api/events.svelte';
import { ApiError } from '../api/errors';
import { invalidations } from '../api/queries';
import { change, watchChanges, disableAll, rate, setFavorite, shown } from './userdata.svelte';

const { cancel, invalidate, patch, put, remove, toast } = vi.hoisted(() => ({
  cancel: vi.fn(),
  invalidate: vi.fn(),
  patch: vi.fn(),
  put: vi.fn(),
  remove: vi.fn(),
  toast: vi.fn()
}));
vi.mock('../api', () => ({
  api: { PUT: put, DELETE: remove },
  queryClient: {
    invalidateQueries: invalidate,
    cancelQueries: cancel,
    getQueryState: ([root]: readonly string[]) =>
      root === 'me'
        ? { status: 'success', data: { libraries: ['music', 'audiobooks'] } }
        : undefined,
    getQueryCache: () => ({
      findAll: () => [{ queryKey: ['track-list'], state: { fetchStatus: 'idle' } }]
    }),
    setQueryData: patch,
    setQueriesData: patch
  }
}));
vi.mock('../components/toast.svelte', () => ({ toast }));

/** A send that ends when the test says so. */
function later() {
  let settle: { ok: () => void; fail: (e: unknown) => void } = { ok: () => {}, fail: () => {} };
  const promise = new Promise<void>((ok, fail) => (settle = { ok, fail }));
  return { send: () => promise, settle };
}

beforeEach(() => {
  cancel.mockReset();
  invalidate.mockReset().mockResolvedValue(undefined);
  patch.mockReset();
  put.mockReset().mockResolvedValue({});
  toast.mockReset();
});

describe('change', () => {
  it('discards the pending value and previous reply across sessions', async () => {
    const { send, settle } = later();
    const stop = watchChanges();
    const done = change('track', 1, 'favorite', true, send);
    stop();
    expect(shown('track', 1, 'favorite', false)).toBe(false);
    settle.ok();
    expect(await done).toBe(false);
    expect(patch).not.toHaveBeenCalled();
    expect(invalidate).not.toHaveBeenCalled();
  });

  it('preserves the next event after a local echo when the PUT finishes later', async () => {
    const stop = watchChanges();
    const { send, settle } = later();
    const done = change('track', 1, 'rating', 2, send);
    applyEvent('userdata.changed', { kind: 'track', id: 1, rating: 2 });
    applyEvent('userdata.changed', { kind: 'track', id: 1, rating: 5 });
    expect(shown('track', 1, 'rating', 3)).toBe(5);
    settle.ok();
    expect(await done).toBe(true);
    expect(patch).not.toHaveBeenCalled();
    stop();
  });

  it('keeps a second tab’s newer album heart after a late success', async () => {
    const stop = watchChanges();
    const { send, settle } = later();
    const done = change('album', 3, 'favorite', true, send);
    applyEvent('userdata.changed', { kind: 'album', id: 3, favorite: true });
    applyEvent('userdata.changed', { kind: 'album', id: 3, favorite: false });
    expect(shown('album', 3, 'favorite', true)).toBe(false);
    settle.ok();
    expect(await done).toBe(false);
    expect(patch).not.toHaveBeenCalled();
    stop();
  });

  it('leaves a track snapshot visible and never patches a delayed reply across a gap', async () => {
    const stop = watchChanges();
    const { send, settle } = later();
    const done = change('track', 1, 'rating', 2, send);
    userData.resync?.();
    expect(shown('track', 1, 'rating', 5)).toBe(5);
    settle.ok();
    expect(await done).toBe(true);
    expect(patch).not.toHaveBeenCalled();
    stop();
  });

  it('shows the change at once and leaves it to the reloaded data once saved', async () => {
    const { send, settle } = later();
    const done = change('track', 1, 'favorite', true, send);
    expect(shown('track', 1, 'favorite', false)).toBe(true);
    settle.ok();
    expect(await done).toBe(true);
    // The playlists show the favorites, ratings and disabled tracks of their tracks too.
    expect(invalidate).toHaveBeenCalledWith({ queryKey: ['playlists'] });
    // The tracks page takes the change in place, and does not reload its pages.
    expect(patch).toHaveBeenCalledWith(['track-list'], expect.any(Function));
    expect(invalidate).not.toHaveBeenCalledWith({ queryKey: ['track-list'] });
    expect(shown('track', 1, 'favorite', false)).toBe(false);
    expect(toast).not.toHaveBeenCalled();
  });

  it('sets the favorite of an album in the album list instead of reloading it', async () => {
    expect(await change('album', 7, 'favorite', true, () => Promise.resolve())).toBe(true);
    expect(patch).toHaveBeenCalledWith({ queryKey: ['album-list'] }, expect.any(Function));
    expect(invalidate).not.toHaveBeenCalledWith({ queryKey: ['album-list'] });
  });

  it('goes back and says so when the server refuses', async () => {
    const done = change('album', 2, 'rating', 4, () => Promise.reject(new Error('down')));
    expect(shown('album', 2, 'rating', 3)).toBe(4);
    expect(await done).toBe(false);
    expect(shown('album', 2, 'rating', 3)).toBe(3);
    expect(patch).not.toHaveBeenCalled();
    expect(toast).toHaveBeenCalledWith('Modifica non salvata. Riprova.');
  });

  it('leaves the toast of a 403 to the client', async () => {
    const refused = new ApiError(403, 'listener_readonly', 'no');
    expect(await change('track', 3, 'disabled', true, () => Promise.reject(refused))).toBe(false);
    expect(toast).not.toHaveBeenCalled();
  });

  it('keeps a newer change when an older one fails', async () => {
    const first = later();
    const second = later();
    const one = change('track', 4, 'rating', 2, first.send);
    const two = change('track', 4, 'rating', 5, second.send);
    first.settle.fail(new Error('down'));
    await one;
    expect(shown('track', 4, 'rating', null)).toBe(5);
    second.settle.ok();
    await two;
    expect(shown('track', 4, 'rating', null)).toBe(null);
  });

  it('shows the server value when two changes both fail', async () => {
    const first = later();
    const second = later();
    const one = change('track', 5, 'favorite', true, first.send);
    const two = change('track', 5, 'favorite', false, second.send);
    first.settle.fail(new Error('down'));
    await one;
    second.settle.fail(new Error('down'));
    await two;
    expect(shown('track', 5, 'favorite', false)).toBe(false);
  });

  it('leaves a later failure to the reloaded data of an earlier success', async () => {
    const first = later();
    const second = later();
    const one = change('track', 6, 'rating', 4, first.send);
    const two = change('track', 6, 'rating', 5, second.send);
    first.settle.ok();
    await one;
    second.settle.fail(new Error('down'));
    await two;
    // The server holds 4: the reloaded data says so, nothing pending hides it or a later change.
    expect(shown('track', 6, 'rating', 4)).toBe(4);
    expect(shown('track', 6, 'rating', 3)).toBe(3);
  });
});

describe('disableAll', () => {
  it('disables every track, then reloads once and says how many', async () => {
    put.mockImplementation(async (_: string, { params }: { params: { path: { id: number } } }) => {
      if (params.path.id === 12) throw new Error('down');
      return {};
    });
    const done = disableAll([10, 11, 12]);
    expect(shown('track', 11, 'disabled', false)).toBe(true);
    await done;
    expect(put).toHaveBeenCalledTimes(3);
    // One reload for all of them: one call per query key of the user data.
    expect(invalidate).toHaveBeenCalledTimes(invalidations['userdata.changed'].length);
    expect(shown('track', 11, 'disabled', false)).toBe(false);
    expect(shown('track', 12, 'disabled', false)).toBe(false);
    expect(toast).toHaveBeenCalledWith('Modifica non salvata. Riprova.');
    expect(toast).toHaveBeenCalledWith('2 brani disattivati');
  });
});

it('updates audiobook favorites independently and rolls back a refusal', async () => {
  const options = { params: { path: { id: 5 } } };
  const added = setFavorite('audiobook', 5, true);
  expect(shown('audiobook', 5, 'favorite', false)).toBe(true);
  expect(await added).toBe(true);
  expect(put).toHaveBeenCalledWith('/api/audiobooks/{id}/favorite', options);
  expect(cancel).toHaveBeenCalledBefore(invalidate);
  expect(invalidate).toHaveBeenCalledWith({ queryKey: ['library', 'audiobooks'] });
  expect(patch).not.toHaveBeenCalled();
  remove.mockRejectedValueOnce(new Error('offline'));
  const removed = setFavorite('audiobook', 5, false);
  expect(shown('audiobook', 5, 'favorite', true)).toBe(false);
  expect(await removed).toBe(false);
  expect(remove).toHaveBeenCalledWith('/api/audiobooks/{id}/favorite', options);
  expect(shown('audiobook', 5, 'favorite', true)).toBe(true);
});

it('sends book ratings separately and restores the stars when clearing fails', async () => {
  const params = { path: { id: 8 } };
  expect(await rate('audiobook', 8, 4)).toBe(true);
  expect(put).toHaveBeenCalledWith('/api/audiobooks/{id}/rating', { params, body: { rating: 4 } });
  put.mockRejectedValueOnce(new Error('down'));
  const clearing = rate('audiobook', 8, null);
  expect(shown('audiobook', 8, 'rating', 4)).toBe(null);
  expect(shown('album', 8, 'rating', 3)).toBe(3);
  expect(await clearing).toBe(false);
  expect(put).toHaveBeenLastCalledWith('/api/audiobooks/{id}/rating', {
    params,
    body: { rating: null }
  });
  expect(shown('audiobook', 8, 'rating', 4)).toBe(4);
});
