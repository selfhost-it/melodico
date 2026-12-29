import { QueryClient, QueryObserver } from '@tanstack/svelte-query';
import { describe, expect, it, vi } from 'vitest';
import { endScan, keys, playsChanged } from './queries';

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
