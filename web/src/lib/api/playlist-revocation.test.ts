import { QueryClient, QueryObserver } from '@tanstack/svelte-query';
import { expect, it, vi } from 'vitest';
import { connectEvents } from './events.svelte';
import { FakeSource } from './fake-event-source';
import { keys } from './queries';

it('discards a first playlist response still in flight when sharing is revoked', async () => {
  const client = new QueryClient();
  const events = new FakeSource('/api/events');
  const stop = connectEvents(client, () => events as unknown as EventSource);
  const old = Promise.withResolvers<string>();
  const load = vi.fn().mockReturnValueOnce(old.promise).mockResolvedValue(null);
  const key = [...keys.playlists, 42];
  const view = new QueryObserver(client, {
    queryKey: key,
    queryFn: ({ signal }) => load(signal)
  });
  const unsubscribe = view.subscribe(() => {});
  try {
    events.emit('playlist.changed');
    old.resolve('old private title');
    expect(load.mock.calls[0][0].aborted).toBe(true);
    await vi.waitFor(() => expect(client.getQueryData(key)).toBeNull());
    expect(load).toHaveBeenCalledTimes(2);
  } finally {
    unsubscribe();
    stop();
    client.clear();
  }
});
