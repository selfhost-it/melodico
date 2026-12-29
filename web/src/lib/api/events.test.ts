import { QueryClient, QueryObserver, type InfiniteData } from '@tanstack/svelte-query';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  connection,
  connectEvents,
  FIRST_DELAY,
  LAST_DELAY,
  live,
  userData
} from './events.svelte';
import { keys } from './queries';
import { FakeSource } from './fake-event-source';

let sources: FakeSource[];
let client: QueryClient;
let stop: () => void;

function open(url: string): EventSource {
  const source = new FakeSource(url);
  sources.push(source);
  return source as unknown as EventSource;
}

const last = () => sources[sources.length - 1];
const stale = (key: readonly unknown[]) => client.getQueryState(key)?.isInvalidated;

beforeEach(() => {
  vi.useFakeTimers();
  sources = [];
  client = new QueryClient();
  for (const key of [[...keys.albums, 1], [...keys.tracks, { sort: 'title' }], keys.playlists]) {
    client.setQueryData(key, 'data');
  }
  stop = connectEvents(client, open);
});

afterEach(() => {
  stop();
  client.clear();
  vi.useRealTimers();
});

describe('connectEvents', () => {
  it('refreshes lyrics availability and automatic lookup when an admin changes settings', () => {
    const lyrics = [...keys.library, 'lyrics', 1];
    for (const key of [lyrics, keys.settings, keys.server]) client.setQueryData(key, 'old');
    last().emit('settings.changed', { sections: ['lyrics'] });
    for (const key of [lyrics, keys.settings, keys.server]) expect(stale(key)).toBe(true);
    expect(stale([...keys.albums, 1])).toBe(false);
  });

  it('connects to /api/events and tells when the server is online', () => {
    expect(last().url).toBe('/api/events');
    expect(connection.online).toBe(false);
    last().onopen?.();
    expect(connection.online).toBe(true);
  });

  it('makes the library queries stale on library.changed, and no other', () => {
    client.setQueryData(keys.radio, 'data');
    last().onopen?.();
    last().emit('playlist.changed');
    expect(stale(keys.playlists)).toBe(true);
    client.setQueryData(keys.playlists, 'data');
    last().emit('library.changed');
    expect(stale([...keys.albums, 1])).toBe(true);
    // Tracks that go missing or come back change the open playlists too.
    expect(stale(keys.playlists)).toBe(true);
    vi.runOnlyPendingTimers();
    expect(stale([...keys.tracks, { sort: 'title' }])).toBe(true);
    expect(stale(keys.radio)).toBe(false);
  });

  it('reloads an open view on library.changed', async () => {
    const load = vi.fn(async () => 'albums');
    const view = new QueryObserver(client, { queryKey: [...keys.albums, 'list'], queryFn: load });
    const unsubscribe = view.subscribe(() => {});
    await vi.waitFor(() => expect(view.getCurrentResult().data).toBe('albums'));
    expect(load).toHaveBeenCalledTimes(1);
    last().emit('library.changed');
    await vi.waitFor(() => expect(load).toHaveBeenCalledTimes(2));
    unsubscribe();
  });

  it('reloads everything, the signed-in user among it, on rights.changed', () => {
    last().onopen?.();
    client.setQueryData(keys.me, { id: 1, libraries: ['music'] });
    last().emit('rights.changed');
    expect(stale(keys.me)).toBe(true);
    expect(client.getQueryData(keys.playlists)).toBeUndefined();
  });

  it('connects again with backoff, then reloads everything', async () => {
    last().onopen?.();
    const delays: number[] = [];
    for (let i = 0; i < 7; i++) {
      const source = last();
      source.onerror?.();
      expect(source.closed).toBe(true);
      expect(connection.online).toBe(false);
      const before = sources.length;
      let waited = 0;
      while (sources.length === before) {
        vi.advanceTimersByTime(FIRST_DELAY / 2);
        waited += FIRST_DELAY / 2;
      }
      delays.push(waited);
    }
    expect(delays).toEqual([1000, 2000, 4000, 8000, 16000, LAST_DELAY, LAST_DELAY]);
    expect(stale(keys.playlists)).toBe(false);
    last().onopen?.();
    expect(connection.online).toBe(true);
    await vi.advanceTimersByTimeAsync(0);
    expect(stale(keys.playlists)).toBe(true);
    // Once connected, the next failure waits the first delay again.
    last().onerror?.();
    const before = sources.length;
    vi.advanceTimersByTime(FIRST_DELAY);
    expect(sources.length).toBe(before + 1);
  });

  it('keeps the progress of a job until it finishes, and stale job queries then', () => {
    last().onopen?.();
    const progress = { id: 7, kind: 'scan', percent: 42, counters: { albums_added: 3 } };
    last().emit('job.progress', progress);
    expect(live.jobs.scan).toEqual(progress);
    client.setQueryData([...keys.jobs, 'scan'], 'data');
    last().emit('job.finished', { id: 7, kind: 'scan', state: 'cancelled' });
    expect(live.jobs.scan).toBeUndefined();
    expect(stale([...keys.jobs, 'scan'])).toBe(true);
  });

  it('makes the library queries stale when a scan ends, and not when another job does', () => {
    last().onopen?.();
    const list = [...keys.albumList, 'title', null];
    client.setQueryData(list, 'data');
    last().emit('job.finished', { id: 5, kind: 'backup', state: 'done' });
    expect(stale(list)).toBe(false);
    expect(stale(keys.playlists)).toBe(false);
    last().emit('job.finished', { id: 6, kind: 'scan', state: 'cancelled' });
    expect(stale(list)).toBe(true);
    expect(stale([...keys.albums, 1])).toBe(true);
    expect(stale(keys.playlists)).toBe(true);
  });

  it('keeps how a job ended, and reloads the radio after a new catalog', () => {
    last().onopen?.();
    const overview = [...keys.radio, 'overview'];
    client.setQueryData(overview, 'data');
    const failed = { id: 10, kind: 'radio_catalog', state: 'failed', error: 'unreachable' };
    last().emit('job.finished', failed);
    expect(live.ended.radio_catalog).toEqual(failed);
    expect(stale(overview)).toBe(false);
    last().emit('job.finished', { id: 11, kind: 'radio_catalog', state: 'done' });
    expect(live.ended.radio_catalog.state).toBe('done');
    expect(stale(overview)).toBe(true);
  });

  it('tells about an unmounted music folder until a full scan ends well', () => {
    last().onopen?.();
    last().emit('library.unmounted', { reason: 'empty', missing: 0, known: 12 });
    expect(live.unmounted).toBe(true);
    // A scan of some folders does not see whether the others are back.
    last().emit('job.finished', { id: 9, kind: 'scan', state: 'done' });
    expect(live.unmounted).toBe(true);
    last().emit('library.mounted');
    expect(live.unmounted).toBe(false);
  });

  it('forgets the running jobs and the unmounted folder when it connects again', () => {
    last().onopen?.();
    last().emit('job.progress', { id: 7, kind: 'scan', percent: 10 });
    last().emit('library.unmounted', { reason: 'empty', missing: 0, known: 12 });
    last().onerror?.();
    vi.advanceTimersByTime(FIRST_DELAY);
    expect(live.unmounted).toBe(true);
    last().onopen?.();
    expect(live.jobs).toEqual({});
    expect(live.unmounted).toBe(false);
  });

  it('tells each loss of the stream before it connects again, so the caller can check the session', () => {
    stop();
    const lost = vi.fn();
    stop = connectEvents(client, open, lost);
    last().onopen?.();
    last().onerror?.();
    // A page that leaves loses its stream too: by the retry, it is gone.
    expect(lost).not.toHaveBeenCalled();
    vi.advanceTimersByTime(FIRST_DELAY);
    expect(lost).toHaveBeenCalledTimes(1);
    last().onerror?.();
    vi.advanceTimersByTime(2 * FIRST_DELAY);
    expect(lost).toHaveBeenCalledTimes(2);
  });

  it('tells no loss once stopped', () => {
    stop();
    const lost = vi.fn();
    stop = connectEvents(client, open, lost);
    last().onerror?.();
    stop();
    vi.advanceTimersByTime(LAST_DELAY);
    expect(lost).not.toHaveBeenCalled();
  });

  it('drops scheduled track reloads and ignores events from a stopped session', () => {
    const key = [...keys.trackList, { sort: 'title' }];
    const data = { pages: [{ items: [{ id: 1 }] }], pageParams: [undefined] };
    client.setQueryData(key, data);
    last().emit('library.changed');
    stop();
    last().emit('userdata.changed', { kind: 'track', id: 1, rating: 5 });
    last().emit('rights.changed');
    vi.runOnlyPendingTimers();
    expect(client.getQueryData(key)).toBe(data);
    expect(stale(key)).toBe(false);
  });

  it('stops: closes the stream and does not connect again', () => {
    last().onopen?.();
    stop();
    expect(last().closed).toBe(true);
    expect(connection.online).toBe(false);
    last().onerror?.();
    vi.advanceTimersByTime(LAST_DELAY * 2);
    expect(sources).toHaveLength(1);
  });
});

it('writes a change of a track into the loaded pages of the tracks page, without a reload', () => {
  type Pages = InfiniteData<{ items: { id: number; favorite: boolean; rating: number | null }[] }>;
  const key = [...keys.trackList, { sort: 'title' }];
  const item = (id: number) => ({ id, favorite: false, rating: 2 });
  const first = { items: [item(1), item(2)] };
  client.setQueryData<Pages>(key, {
    pages: [first, { items: [item(3)] }],
    pageParams: [null, 'c']
  });
  last().emit('userdata.changed', { kind: 'track', id: 3, favorite: true });
  last().emit('userdata.changed', { kind: 'track', id: 3, rating: null });
  last().emit('userdata.changed', { kind: 'album', id: 1, rating: 5 });
  const data = client.getQueryData<Pages>(key)!;
  expect(data.pages[1].items).toEqual([{ id: 3, favorite: true, rating: null }]);
  // The other pages stay as they were: the rows on them render nothing new.
  expect(data.pages[0]).toBe(first);
  expect(stale(key)).toBe(false);
});

it('keeps the full result and recovery period when a partial scan finishes', () => {
  const key = [...keys.jobs, 'scan'];
  const last_full = { id: 8, partial: false, state: 'failed' };
  const running = { id: 9, partial: true, state: 'running' };
  client.setQueryData(key, { running, last_full, missing_days: 17 });
  last().emit('job.finished', { id: 9, kind: 'scan', state: 'done' });
  expect(client.getQueryData(key)).toMatchObject({ running: null, last_full, missing_days: 17 });
});

it('ends the running scan in its query at once, before it reloads', () => {
  const key = [...keys.jobs, 'scan'];
  const run = { id: 9, partial: false, state: 'running', percent: 98, counters: {} };
  client.setQueryData(key, { running: run, last: null });
  last().emit('job.progress', { id: 9, kind: 'scan', percent: 100 });
  last().emit('job.finished', { id: 9, kind: 'scan', state: 'done', error: null });
  expect(live.jobs).toEqual({});
  expect(client.getQueryData(key)).toEqual({
    running: null,
    last: { ...run, state: 'done', error: null, finished_at: expect.any(Number) }
  });
  expect(stale(key)).toBe(true);
});

it('sets the favorite of an album in the album list without reloading it', () => {
  const key = [...keys.albumList, 'title', null];
  const page = (ids: number[]) => ({ items: ids.map((id) => ({ id, favorite: false })) });
  client.setQueryData(key, { pages: [page([1, 2]), page([3])], pageParams: [undefined, '2'] });
  const before = client.getQueryData<{ pages: unknown[] }>(key)!.pages;
  last().emit('userdata.changed', { kind: 'album', id: 3, favorite: true });
  last().emit('userdata.changed', { kind: 'track', id: 1, favorite: true });
  last().emit('userdata.changed', { kind: 'album', id: 2, rating: 4 });
  const after = client.getQueryData<{ pages: ReturnType<typeof page>[] }>(key)!.pages;
  expect(after.map((p) => p.items.map((a) => a.favorite))).toEqual([[false, false], [true]]);
  // Only the page of the album changes, and nothing reloads.
  expect(after[0]).toBe(before[0]);
  expect(stale(key)).toBe(false);
  expect(stale([...keys.albums, 1])).toBe(true);
});

it('tells the queue of a track disabled or enabled again', () => {
  const heard: [number, boolean][] = [];
  userData.disabled = (id, disabled) => heard.push([id, disabled]);
  last().emit('userdata.changed', { kind: 'track', id: 4, disabled: true });
  last().emit('userdata.changed', { kind: 'track', id: 4, rating: 3 });
  last().emit('userdata.changed', { kind: 'album', id: 5, disabled: false });
  last().emit('userdata.changed', { kind: 'track', id: 4, disabled: false });
  userData.disabled = undefined;
  expect(heard).toEqual([
    [4, true],
    [4, false]
  ]);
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
      last().onopen?.();
      last().emit(event, { kind: 'scan', state: 'done' });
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
      last().onopen?.();
      if (event === 'reconnect') {
        last().onerror?.();
        vi.advanceTimersByTime(FIRST_DELAY);
        last().onopen?.();
      } else last().emit(event);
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
