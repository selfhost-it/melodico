import { QueryClient, QueryObserver } from '@tanstack/svelte-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { connectEvents, FIRST_DELAY } from './events.svelte';
import { FakeSource } from './fake-event-source';
import { keys } from './queries';

const client = new QueryClient();
let stream: FakeSource;
let disconnect: () => void;

beforeEach(() => {
  vi.useFakeTimers();
  disconnect = connectEvents(client, (url) => {
    stream = new FakeSource(url);
    return stream as unknown as EventSource;
  });
});

afterEach(() => {
  disconnect();
  client.clear();
  vi.useRealTimers();
});

it.each([
  { event: 'job.finished', suffix: ['catalogue'] },
  { event: 'library.changed', suffix: ['catalogue', 'related_to=7'] },
  { event: 'userdata.changed', suffix: ['catalogue', 'author_id=1'] }
])(
  'replaces an initial book read on $event even when the total is unchanged',
  async ({ event, suffix }) => {
    const old = Promise.withResolvers<number[]>();
    const load = vi.fn().mockReturnValueOnce(old.promise).mockResolvedValue([2, 3]);
    const queryKey = [...keys.audiobooks, ...suffix];
    const view = new QueryObserver(client, {
      queryKey,
      queryFn: ({ signal }) => load(signal)
    });
    const unsubscribe = view.subscribe(() => {});
    try {
      stream.onopen?.();
      stream.emit(event, { kind: 'scan', state: 'done' });
      old.resolve([1, 3]);
      await vi.waitFor(() => expect(view.getCurrentResult().data).toEqual([2, 3]));
      expect(load).toHaveBeenCalledTimes(2);
      expect(load.mock.calls[0][0].aborted).toBe(true);
    } finally {
      unsubscribe();
    }
  }
);

it.each([
  { event: 'rights.changed', libraries: ['music'] },
  { event: 'rights.changed', libraries: ['audiobooks'] },
  { event: 'reconnect', libraries: ['music'] },
  { event: 'reconnect', libraries: ['audiobooks'] },
  { event: 'rights.changed', libraries: ['audiobooks', 'music'] },
  { event: 'rights.changed', libraries: [] }
])(
  'checks each library before repeating active reads after $event ($libraries)',
  async ({ event, libraries }) => {
    const who = Promise.withResolvers<{ id: number; libraries: string[] }>();
    client.setQueryData(keys.me, { id: 1, libraries: ['music', 'audiobooks'] });
    const me = new QueryObserver(client, {
      queryKey: keys.me,
      queryFn: () => who.promise,
      staleTime: Infinity
    });
    const old = Promise.withResolvers<number[]>();
    const load = vi.fn().mockReturnValueOnce(old.promise).mockResolvedValue([2]);
    const key = [...keys.audiobooks, 'resume', 'home'];
    const home = new QueryObserver(client, {
      queryKey: key,
      queryFn: ({ signal }) => load(signal)
    });
    client.setQueryData(keys.playlists, 'data');
    const music = vi.fn(async () => 'new');
    const tracks = new QueryObserver(client, {
      queryKey: keys.playlists,
      queryFn: music,
      staleTime: Infinity
    });
    const cached = [...keys.audiobooks, 'catalogue'];
    client.setQueryData(cached, [1]);
    const stop = [me, home, tracks].map((view) => view.subscribe(() => {}));
    try {
      stream.onopen?.();
      if (event === 'reconnect') {
        stream.onerror?.();
        vi.advanceTimersByTime(FIRST_DELAY);
        stream.onopen?.();
      } else stream.emit(event);
      old.resolve([1]);
      await vi.advanceTimersByTimeAsync(0);
      expect(load.mock.calls[0][0].aborted).toBe(true);
      expect(load).toHaveBeenCalledTimes(1);
      expect(music).not.toHaveBeenCalled();
      who.resolve({ id: 1, libraries });
      await vi.advanceTimersByTimeAsync(0);
      const allowed = libraries.includes('audiobooks');
      expect(load).toHaveBeenCalledTimes(allowed ? 2 : 1);
      expect(music).toHaveBeenCalledTimes(libraries.includes('music') ? 1 : 0);
      expect(client.getQueryData(key)).toEqual(allowed ? [2] : undefined);
      if (!allowed) expect(client.getQueryData(cached)).toBeUndefined();
    } finally {
      for (const unsubscribe of stop) unsubscribe();
    }
  }
);
