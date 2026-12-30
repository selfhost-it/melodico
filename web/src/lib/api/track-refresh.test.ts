import { onlineManager, QueryClient, QueryObserver, type QueryKey } from '@tanstack/svelte-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { connectEvents } from './events.svelte';
import { FakeSource } from './fake-event-source';
import { keys } from './queries';
import { cancelTrackRefresh, refreshLibrary, resync } from './track-refresh';

const client = new QueryClient();
const list = [...keys.trackList, { sort: 'title' }];
const counts = (query: object) => [...keys.tracks, 'count', query];
const stop: (() => void)[] = [];

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  cancelTrackRefresh(client);
  for (const unsubscribe of stop.splice(0)) unsubscribe();
  client.clear();
  vi.useRealTimers();
});

function observe(queryKey: QueryKey, read = async () => 'new') {
  const load = vi.fn(read);
  client.setQueryData(queryKey, 'old');
  const view = new QueryObserver(client, { queryKey, queryFn: load, staleTime: Infinity });
  stop.push(view.subscribe(() => {}));
  return load;
}

/** Observes a query whose first read is still on its way; the next ones give 22 at once. */
function observeFirst(queryKey: QueryKey) {
  const signals: AbortSignal[] = [];
  const first = Promise.withResolvers<number>();
  const view = new QueryObserver(client, {
    queryKey,
    queryFn: ({ signal }) => {
      signals.push(signal);
      return signals.length === 1 ? first.promise : Promise.resolve(22);
    }
  });
  stop.push(view.subscribe(() => {}));
  return { signals, first };
}

it('coalesces an edit, its echo and another change, targeting affected counts', async () => {
  const tracks = observe(list);
  const favorite = observe(counts({ favorites: true, genre: 7 }));
  const rated = observe(counts({ min_rating: 1 }));
  const disabled = observe(counts({ disabled: true }));
  const all = observe(counts({}));
  const change = { kind: 'track', id: 2, rating: null };
  void refreshLibrary(client, change);
  void refreshLibrary(client, change);
  void refreshLibrary(client, { kind: 'track', id: 4, favorite: true });
  void refreshLibrary(client, { kind: 'album', id: 2, favorite: true });
  await vi.advanceTimersByTimeAsync(100);
  expect(favorite).toHaveBeenCalledTimes(1);
  expect(rated).toHaveBeenCalledTimes(1);
  expect(disabled).not.toHaveBeenCalled();
  expect(all).not.toHaveBeenCalled();
  expect(tracks).not.toHaveBeenCalled();
});

it('gives a scan or library change precedence, refreshing the active list once', async () => {
  const tracks = observe(list);
  const all = observe(counts({}));
  void refreshLibrary(client, { kind: 'track', id: 4, favorite: true });
  void refreshLibrary(client);
  void refreshLibrary(client);
  await vi.advanceTimersByTimeAsync(100);
  expect(tracks).toHaveBeenCalledTimes(1);
  expect(all).toHaveBeenCalledTimes(1);
});

it.each([
  { source: 'first page', queryKey: list },
  { source: 'sync issues', queryKey: [...keys.issues, 'open'] },
  { source: 'library summary', queryKey: [...keys.library, 'summary'] },
  { source: 'health summary', queryKey: [...keys.health, 'summary'] },
  { source: 'missing tracks', queryKey: [...keys.health, 'missing', 'cursor'] },
  { source: 'waveform', queryKey: [...keys.library, 'waveform', 9] },
  { source: 'lyrics', queryKey: [...keys.library, 'lyrics', 9] },
  { source: 'genre list', queryKey: keys.genres },
  { source: 'playlist', queryKey: [...keys.playlists, 7] },
  { source: 'list of bookmarks', queryKey: [...keys.library, 'bookmarks', 1] }
])('cancels a pending $source on a library change', async ({ queryKey }) => {
  const { signals, first } = observeFirst(queryKey);
  void refreshLibrary(client);
  await vi.advanceTimersByTimeAsync(100);
  first.resolve(10);
  await vi.advanceTimersByTimeAsync(0);
  expect(client.getQueryData(queryKey)).toBe(22);
  expect(signals).toHaveLength(2);
  expect(signals[0].aborted).toBe(true);
});

it('restarts pending lyrics and server reads on a settings change without repeating an import', async () => {
  const source = new FakeSource('/api/events');
  stop.push(connectEvents(client, () => source as unknown as EventSource));
  const lyrics = [...keys.library, 'lyrics', 9];
  const reads = [lyrics, keys.server, [...keys.issues, 'counts']].map((key) => ({
    key,
    ...observeFirst(key)
  }));
  const pending = Promise.withResolvers<string>();
  const post = client.fetchQuery({
    queryKey: [...lyrics, 'import'],
    queryFn: () => pending.promise
  });
  source.emit('settings.changed', { sections: ['lyrics'] });
  await vi.advanceTimersByTimeAsync(0);
  for (const { first } of reads) first.resolve(10);
  pending.resolve('saved');
  await vi.advanceTimersByTimeAsync(0);
  await expect(post).resolves.toBe('saved');
  for (const { key, signals } of reads) {
    expect(client.getQueryData(key)).toBe(22);
    expect(signals).toHaveLength(2);
    expect(signals[0].aborted).toBe(true);
  }
});

it('lets a lyrics import finish after a scan but cancels it on a rights change', async () => {
  const queryKey = [...keys.library, 'lyrics', 9, 'import'];
  const response = Promise.withResolvers<string>();
  const load = () => client.fetchQuery({ queryKey, queryFn: () => response.promise });
  const first = load();
  void refreshLibrary(client);
  await vi.advanceTimersByTimeAsync(100);
  response.resolve('saved');
  await expect(first).resolves.toBe('saved');

  const pending = Promise.withResolvers<string>();
  const second = client.fetchQuery({
    queryKey: [...keys.library, 'lyrics', 10, 'import'],
    queryFn: () => pending.promise
  });
  resync(client, true);
  await expect(second).rejects.toThrow('CancelledError');
  expect(client.getQueryData(queryKey)).toBeUndefined();
});

it('lets a pending list of bookmarks load through a change of user data', async () => {
  const queryKey = [...keys.library, 'bookmarks', 1];
  const { signals, first } = observeFirst(queryKey);
  void refreshLibrary(client, { kind: 'track', id: 2, rating: 3 });
  await vi.advanceTimersByTimeAsync(100);
  first.resolve(10);
  await vi.advanceTimersByTimeAsync(0);
  expect(client.getQueryData(queryKey)).toBe(10);
  expect(signals).toHaveLength(1);
});

it('clears rows and cached counts at once on a rights change, including inactive filters', async () => {
  const tracks = observe(list);
  client.setQueryData(counts({ genre: 7 }), 42);
  const lyrics = [...keys.library, 'lyrics', 9];
  client.setQueryData(lyrics, 'old');
  void refreshLibrary(client);
  resync(client, true);
  expect(client.getQueryData(list)).toBeUndefined();
  expect(client.getQueryData(counts({ genre: 7 }))).toBeUndefined();
  expect(client.getQueryData(lyrics)).toBeUndefined();
  await vi.advanceTimersByTimeAsync(100);
  expect(tracks).toHaveBeenCalledTimes(1);
});

it('waits for access after a stream gap and clears a list on a missed revocation', async () => {
  const who = Promise.withResolvers<{ id: number; libraries: string[] }>();
  client.setQueryData(keys.me, { id: 1, libraries: ['music'] });
  const me = new QueryObserver(client, {
    queryKey: keys.me,
    queryFn: () => who.promise,
    staleTime: Infinity
  });
  stop.push(me.subscribe(() => {}));
  const tracks = observe(list);
  resync(client, false);
  await vi.advanceTimersByTimeAsync(100);
  expect(tracks).not.toHaveBeenCalled();
  who.resolve({ id: 1, libraries: ['radio'] });
  await vi.advanceTimersByTimeAsync(100);
  expect(tracks).not.toHaveBeenCalled();
  expect(client.getQueryData(list)).toBeUndefined();
});

it.each([
  { id: 1, libraries: ['music'], keep: true },
  { id: 1, libraries: ['radio'], keep: false },
  { id: 2, libraries: ['music'], keep: false }
])(
  'keeps only the same music account’s open playlist through a rights check ($id, $libraries)',
  async ({ id, libraries, keep }) => {
    const who = Promise.withResolvers<{ id: number; libraries: string[] }>();
    client.setQueryData(keys.me, { id: 1, libraries: ['music'] });
    const me = new QueryObserver(client, {
      queryKey: keys.me,
      queryFn: () => who.promise,
      staleTime: Infinity
    });
    stop.push(me.subscribe(() => {}));
    const detail = [...keys.playlists, 7];
    const panel = [...detail, 'covers'];
    const other = [...keys.playlists, 8];
    client.setQueryData(other, 'inactive');
    const fresh = Promise.withResolvers<string>();
    const reload = [detail, panel].map((key) => observe(key, () => fresh.promise));
    observe(keys.playlists);
    resync(client, true);
    expect(client.getQueryData(keys.playlists)).toBeUndefined();
    expect(client.getQueryData(other)).toBeUndefined();
    for (const key of [detail, panel]) expect(client.getQueryData(key)).toBe('old');
    for (const load of reload) expect(load).not.toHaveBeenCalled();
    who.resolve({ id, libraries });
    await vi.advanceTimersByTimeAsync(0);
    for (const key of [detail, panel])
      expect(client.getQueryData(key)).toBe(keep ? 'old' : undefined);
    for (const load of reload)
      expect(load).toHaveBeenCalledTimes(libraries.includes('music') ? 1 : 0);
    fresh.resolve('new');
    await vi.advanceTimersByTimeAsync(0);
  }
);

it.each([true, false])(
  'finishes a check started offline when the network returns (music: %s)',
  async (music) => {
    client.mount();
    onlineManager.setOnline(false);
    try {
      const who = Promise.withResolvers<{ id: number; libraries: string[] }>();
      client.setQueryData(keys.me, { id: 1, libraries: ['music'] });
      const me = new QueryObserver(client, {
        queryKey: keys.me,
        queryFn: () => who.promise,
        staleTime: Infinity
      });
      stop.push(me.subscribe(() => {}));
      const tracks = observe(list);
      resync(client, false);
      await vi.advanceTimersByTimeAsync(0);
      expect(client.getQueryState(keys.me)?.fetchStatus).toBe('paused');
      expect(client.getQueryData(list)).toBe('old');
      onlineManager.setOnline(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(tracks).not.toHaveBeenCalled();
      who.resolve({ id: 1, libraries: music ? ['music'] : [] });
      await vi.advanceTimersByTimeAsync(0);
      expect(tracks).toHaveBeenCalledTimes(music ? 1 : 0);
      expect(client.getQueryData(list)).toBe(music ? 'new' : undefined);
    } finally {
      client.unmount();
      onlineManager.setOnline(true);
    }
  }
);

it.each([true, false])(
  'keeps book views intact without reading through an access check (granted: %s)',
  async (granted) => {
    const who = Promise.withResolvers<{ id: number; libraries: string[] }>();
    client.setQueryData(keys.me, { id: 1, libraries: ['music', 'audiobooks'] });
    const me = new QueryObserver(client, {
      queryKey: keys.me,
      queryFn: () => who.promise,
      staleTime: Infinity
    });
    stop.push(me.subscribe(() => {}));
    const pending = Promise.withResolvers<number[]>();
    const load = vi.fn().mockReturnValueOnce(pending.promise).mockResolvedValue([2]);
    const homeKey = [...keys.audiobooks, 'resume', 'home'];
    const home = new QueryObserver(client, {
      queryKey: homeKey,
      queryFn: ({ signal }) => load(signal)
    });
    stop.push(home.subscribe(() => {}));
    const detail = [...keys.audiobooks, 1];
    const book = observe(detail);
    const marks = observe([...keys.library, 'bookmarks', 1]);
    const author = observe([...keys.audiobooks, 'authors', 1]);
    resync(client, true);
    void refreshLibrary(client, { kind: 'track', id: 4, rating: 3 });
    void refreshLibrary(client);
    await vi.advanceTimersByTimeAsync(100);
    expect(load).toHaveBeenCalledTimes(1);
    expect(client.getQueryData(detail)).toBe('old');
    for (const read of [book, marks, author]) expect(read).not.toHaveBeenCalled();
    who.resolve({ id: 1, libraries: granted ? ['audiobooks'] : ['music'] });
    pending.resolve([1]);
    await vi.advanceTimersByTimeAsync(0);
    expect(load).toHaveBeenCalledTimes(granted ? 2 : 1);
    expect(client.getQueryData(homeKey)).toEqual(granted ? [2] : undefined);
    expect(client.getQueryData(detail)).toBe(granted ? 'new' : undefined);
    for (const read of [book, marks, author]) expect(read).toHaveBeenCalledTimes(granted ? 1 : 0);
  }
);

it.each([
  { rights: true, role: 'user', libraries: ['music'], allowed: false },
  { rights: false, role: 'admin', libraries: [], allowed: false },
  { rights: false, role: 'admin', libraries: ['music'], allowed: true }
])(
  'hides paths and checks access before reloading health ($role, $libraries)',
  async ({ rights, role, libraries, allowed }) => {
    const who = Promise.withResolvers<object>();
    client.setQueryData(keys.me, { id: 1, role: 'admin', libraries: ['music'] });
    const me = new QueryObserver(client, {
      queryKey: keys.me,
      queryFn: () => who.promise,
      staleTime: Infinity
    });
    stop.push(me.subscribe(() => {}));
    const key = [...keys.health, 'missing'];
    const read = observe(key);
    const counts = [...keys.issues, 'counts'];
    const readIssues = observe(counts);
    const old = [...key, 'cursor'];
    client.setQueryData(old, 'previous page');
    resync(client, rights);
    void refreshLibrary(client);
    await vi.advanceTimersByTimeAsync(100);
    expect(read).not.toHaveBeenCalled();
    expect(client.getQueryData(key)).toBeUndefined();
    expect(client.getQueryData(old)).toBeUndefined();
    expect(readIssues).not.toHaveBeenCalled();
    expect(client.getQueryData(counts)).toBeUndefined();
    who.resolve({ id: 1, role, libraries });
    await vi.advanceTimersByTimeAsync(0);
    expect(read).toHaveBeenCalledTimes(allowed ? 1 : 0);
    expect(client.getQueryData(key)).toBe(allowed ? 'new' : undefined);
    expect(readIssues).toHaveBeenCalledTimes(role === 'admin' ? 1 : 0);
  }
);
