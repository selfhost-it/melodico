import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '../api/errors';
import { change, disableAll, shown } from './userdata.svelte';

const { invalidate, patch, put, toast } = vi.hoisted(() => ({
  invalidate: vi.fn(),
  patch: vi.fn(),
  put: vi.fn(),
  toast: vi.fn()
}));
vi.mock('../api', () => ({
  api: { PUT: put },
  queryClient: { invalidateQueries: invalidate, setQueriesData: patch }
}));
vi.mock('../components/toast.svelte', () => ({ toast }));

/** A send that ends when the test says so. */
function later() {
  let settle: { ok: () => void; fail: (e: unknown) => void } = { ok: () => {}, fail: () => {} };
  const promise = new Promise<void>((ok, fail) => (settle = { ok, fail }));
  return { send: () => promise, settle };
}

beforeEach(() => {
  invalidate.mockReset().mockResolvedValue(undefined);
  patch.mockReset();
  put.mockReset().mockResolvedValue({});
  toast.mockReset();
});

describe('change', () => {
  it('shows the change at once and leaves it to the reloaded data once saved', async () => {
    const { send, settle } = later();
    const done = change('track', 1, 'favorite', true, send);
    expect(shown('track', 1, 'favorite', false)).toBe(true);
    settle.ok();
    expect(await done).toBe(true);
    // The playlists show the favorites, ratings and disabled tracks of their tracks too.
    expect(invalidate).toHaveBeenCalledWith({ queryKey: ['playlists'] });
    // The tracks page takes the change in place, and does not reload its pages.
    expect(patch).toHaveBeenCalledWith({ queryKey: ['track-list'] }, expect.any(Function));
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
    expect(invalidate).toHaveBeenCalledTimes(5);
    expect(shown('track', 11, 'disabled', false)).toBe(false);
    expect(shown('track', 12, 'disabled', false)).toBe(false);
    expect(toast).toHaveBeenCalledWith('Modifica non salvata. Riprova.');
    expect(toast).toHaveBeenCalledWith('2 brani disattivati');
  });
});
