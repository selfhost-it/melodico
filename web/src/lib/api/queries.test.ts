import { QueryClient, QueryObserver } from '@tanstack/svelte-query';
import { describe, expect, it, vi } from 'vitest';
import { endScan, keys, patchAlbumList, playsChanged } from './queries';

describe('a play recorded', () => {
  it('makes the album list sorted by plays stale, and only that one', () => {
    const client = new QueryClient();
    const plays = [...keys.albumList, 'plays', null];
    const title = [...keys.albumList, 'title', null];
    client.setQueryData(plays, { pages: [] });
    client.setQueryData(title, { pages: [] });
    playsChanged(client);
    expect(client.getQueryState(plays)?.isInvalidated).toBe(true);
    expect(client.getQueryState(title)?.isInvalidated).toBe(false);
  });
});

it('replaces an initial scan read that started before the job finished', async () => {
  const client = new QueryClient();
  const old = Promise.withResolvers<object>();
  const load = vi
    .fn()
    .mockReturnValueOnce(old.promise)
    .mockResolvedValue({ last_full: { id: 8 } });
  const view = new QueryObserver(client, {
    queryKey: [...keys.jobs, 'scan'],
    queryFn: ({ signal }) => load(signal)
  });
  const unsubscribe = view.subscribe(() => {});
  try {
    endScan(client, { state: 'failed' });
    old.resolve({ running: { id: 8 } });
    await vi.waitFor(() => expect(view.getCurrentResult().data).toEqual({ last_full: { id: 8 } }));
    expect(load.mock.calls[0][0].aborted).toBe(true);
  } finally {
    unsubscribe();
    client.clear();
  }
});

it('restarts an unfinished favorite cursor after a heart moved across it', async () => {
  const client = new QueryClient();
  const key = [...keys.albumList, 'added', 1, true];
  const initial = { pages: [{ items: [{ id: 1, favorite: false }], next: 'more' }] };
  const complete = {
    pages: [
      {
        items: [
          { id: 2, favorite: true },
          { id: 1, favorite: false }
        ]
      }
    ]
  };
  client.setQueryData(key, initial);
  const old = Promise.withResolvers<typeof initial>();
  const load = vi.fn().mockReturnValueOnce(old.promise).mockResolvedValue(complete);
  const view = new QueryObserver(client, { queryKey: key, queryFn: ({ signal }) => load(signal) });
  const stop = view.subscribe(() => {});
  try {
    patchAlbumList(client, { kind: 'album', id: 2, favorite: true });
    old.resolve(initial);
    await vi.waitFor(() => expect(view.getCurrentResult().data).toEqual(complete));
    expect(load.mock.calls[0][0].aborted).toBe(true);
    patchAlbumList(client, { kind: 'album', id: 2, favorite: false });
    expect(load).toHaveBeenCalledTimes(2);
  } finally {
    stop();
    client.clear();
  }
});

it.each([
  { ids: [1, 2, 1], total: 3, stale: true },
  { ids: [1, 2], total: 3, stale: true },
  { ids: [1, 2, 3], total: 3, stale: false }
])('checks complete grouped pages for cursor drift with $ids', ({ ids, total, stale }) => {
  const client = new QueryClient();
  const key = [...keys.albumList, 'added', null, true];
  const pages = ids.map((id) => ({ total, items: [{ id, favorite: false }] }));
  client.setQueryData(key, { pages });
  patchAlbumList(client, { kind: 'album', id: 1, favorite: true });
  expect(client.getQueryState(key)?.isInvalidated).toBe(stale);
  client.clear();
});
