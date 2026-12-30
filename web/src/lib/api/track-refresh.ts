import type { Query, QueryClient, QueryKey } from '@tanstack/svelte-query';
import type { components } from './schema';
import type { TracksQuery } from '../tracks/filters';
import { cancelInitialBooks, invalidations, keys, type UserDataChange } from './queries';

type Batch = {
  timer: ReturnType<typeof setTimeout>;
  done: ReturnType<typeof Promise.withResolvers<void>>;
  library: boolean;
  counts: Set<keyof TracksQuery>;
};

// A fixed window bounds the wait even when a scan or bulk edit keeps sending events.
const batches = new WeakMap<QueryClient, Batch>();
const windowMs = 40;

function matches({ queryKey: key }: Query, batch: Batch): boolean {
  if (key[0] === keys.trackList[0]) return batch.library;
  if (key[0] !== keys.tracks[0]) return false;
  if (key[1] !== 'count' || batch.library) return true;
  const filters = key[2] as TracksQuery;
  for (const field of batch.counts) if (filters[field] !== undefined) return true;
  return false;
}

/** Without a trusted change, reconcile the full cursor chain and counts. */
export function scheduleTracks(client: QueryClient, change?: UserDataChange): Promise<void> {
  let batch = batches.get(client);
  if (!batch) {
    const done = Promise.withResolvers<void>();
    const timer = setTimeout(() => {
      const current = batches.get(client)!;
      batches.delete(client);
      const filters = { predicate: (query: Query) => matches(query, current) };
      // Invalidation alone reuses a pending first page, which may predate the change.
      void client.cancelQueries(filters);
      done.resolve(client.invalidateQueries(filters));
    }, windowMs);
    batch = { done, timer, counts: new Set(), library: false };
    batches.set(client, batch);
  }
  if (!change) batch.library = true;
  else if (change.kind === 'track') {
    if ('rating' in change) batch.counts.add('min_rating');
    if ('favorite' in change) batch.counts.add('favorites');
    if ('disabled' in change) batch.counts.add('disabled');
  }
  return batch.done.promise;
}

// Only stream recovery and explicit rights changes suspend reads. An ordinary
// profile refresh does not schedule a library refresh when it finishes.
const checking = new WeakMap<QueryClient, symbol>();

function issueData({ queryKey: key }: Query) {
  return key[0] === keys.issues[0] && key[1] === keys.issues[1];
}

// Counters and details can be older than a change if their first read is still pending.
// A job also refreshes counters, unless we are still checking this account's access.
export function invalidateEvent(client: QueryClient, queryKey: QueryKey) {
  if (queryKey !== keys.jobs && queryKey !== keys.issues)
    return client.invalidateQueries({ queryKey });
  if (checking.has(client))
    return client.invalidateQueries({ queryKey, predicate: (query) => !issueData(query) });
  cancelInitialBooks(client, keys.issues);
  return client.invalidateQueries({ queryKey });
}

export function bookReadsAllowed(client: QueryClient) {
  const me = client.getQueryState<components['schemas']['Me']>(keys.me);
  return (
    !checking.has(client) &&
    (!me || (me.status === 'success' && !!me.data?.libraries.includes('audiobooks')))
  );
}

// Only admins with music access may read the reports. Drop an initial request that
// predates a change, even if a scan replaced tracks without changing their count.
export function refreshHealth(client: QueryClient) {
  if (checking.has(client)) return;
  cancelInitialBooks(client, keys.health);
  return client.invalidateQueries({ queryKey: keys.health });
}

// Only restart a first local read. The nested import key belongs to a pending POST.
export function cancelInitialLyrics(client: QueryClient) {
  void client.cancelQueries({
    queryKey: [...keys.library, 'lyrics'],
    predicate: (query) =>
      query.queryKey.length === keys.library.length + 2 && query.state.data === undefined
  });
}

/** One refresh for nearby events and the echo of a local edit. Other resources keep their policy. */
export function refreshLibrary(client: QueryClient, change?: UserDataChange) {
  if (!change) {
    void refreshHealth(client);
    // All uses these totals after a status switch. Invalidation alone can reuse
    // a first read that started before the library changed.
    void client.cancelQueries({ queryKey: [...keys.library, 'summary'], exact: true });
    void client.cancelQueries({ queryKey: keys.genres, exact: true });
    cancelInitialBooks(client, keys.playlists);
    // A scan may replace the audio while the first calculation is still running.
    cancelInitialBooks(client, [...keys.library, 'waveform']);
    cancelInitialLyrics(client);
  }
  // A second event can arrive before /me. Resync will reconcile all book views on grant.
  const readBooks = bookReadsAllowed(client);
  if (readBooks) {
    cancelInitialBooks(client);
    // A change of user data does not load the bookmarks again: a read cancelled then would be lost.
    if (!change) cancelInitialBooks(client, [...keys.library, 'bookmarks']);
  }
  const roots = invalidations[change ? 'userdata.changed' : 'library.changed'];
  return Promise.all(
    roots.map((queryKey) => {
      if (queryKey === keys.trackList) return;
      if (queryKey === keys.tracks) return scheduleTracks(client, change);
      if (!readBooks && queryKey === keys.audiobooks) return;
      if (!readBooks && queryKey === keys.library)
        return client.invalidateQueries({ queryKey, predicate: (query) => !bookData(query) });
      return invalidateEvent(client, queryKey);
    })
  );
}

export function cancelTrackRefresh(client: QueryClient) {
  const batch = batches.get(client);
  if (!batch) return;
  batches.delete(client);
  clearTimeout(batch.timer);
  batch.done.resolve();
}

/** Music queries used on Tracks, including the sidebar and selection playlists. */
function trackData({ queryKey: key }: Query) {
  return (
    key[0] === keys.trackList[0] ||
    key[0] === keys.tracks[0] ||
    key[0] === keys.genres[0] ||
    key[0] === keys.playlists[0] ||
    (key[0] === keys.library[0] &&
      (key[1] === 'summary' || key[1] === 'waveform' || key[1] === 'lyrics'))
  );
}

function bookData({ queryKey: key }: Query) {
  return key[0] === keys.library[0] && (key[1] === keys.audiobooks[1] || key[1] === 'bookmarks');
}

/** A gap requires the complete cursor chain. On an explicit rights change discard it at once. */
export function resync(client: QueryClient, rightsChanged: boolean, resumeHealth?: () => void) {
  cancelTrackRefresh(client);
  const check = Symbol();
  checking.set(client, check);
  const music = { predicate: trackData };
  const books = { predicate: bookData };
  const health = { predicate: (query: Query) => query.queryKey[0] === keys.health[0] };
  const issues = { predicate: issueData };
  const cache = client.getQueryCache();
  const clear = (filters: typeof music, keepDetail = false) => {
    for (const query of cache.findAll(filters)) {
      const [root, id] = query.queryKey;
      // Active playlist pages hide their detail and dialogs during the check.
      // Resetting either query here would discard an authorized edit.
      if (!query.getObserversCount()) cache.remove(query);
      else if (!keepDetail || root !== keys.playlists[0] || typeof id !== 'number') query.reset();
    }
  };
  void client.cancelQueries(music);
  void client.cancelQueries(books);
  // Even a reconnect could have missed an admin demotion. Hide paths until /me resolves.
  clear(health);
  clear(issues);
  if (rightsChanged) clear(music, true);
  const user = cache.find<components['schemas']['Me']>({ queryKey: keys.me });
  const previous = user?.state.data?.id;
  void client.invalidateQueries({
    predicate: (query) =>
      query !== user &&
      !trackData(query) &&
      !bookData(query) &&
      !health.predicate(query) &&
      !issueData(query)
  });
  // Check each library independently. A lost stream could have missed a revocation.
  const invalidated = client.invalidateQueries({ queryKey: keys.me });
  // Invalidation resolves immediately for a paused query. Its own promise
  // settles after the network returns, including on failure or cancellation.
  const checked = user?.promise ?? invalidated;
  void checked.then(reconcile, reconcile);
  function reconcile() {
    if (checking.get(client) !== check) return;
    // A profile refresh can silently replace the request that began this check.
    if (user?.promise && user.state.fetchStatus !== 'idle') {
      void user.promise.then(reconcile, reconcile);
      return;
    }
    checking.delete(client);
    if (user && user !== cache.find({ queryKey: keys.me })) return;
    const accountChanged = previous !== user?.state.data?.id;
    const libraries = user?.state.status === 'success' ? (user.state.data?.libraries ?? []) : [];
    const readBooks = libraries.includes('audiobooks');
    // Keep an open book and its edits until the check settles for this account.
    if (!readBooks || accountChanged) clear(books);
    if (readBooks) void client.invalidateQueries(books, { cancelRefetch: false });
    const readMusic = !user || libraries.includes('music');
    if (!accountChanged && user?.state.status === 'success' && user.state.data?.role === 'admin')
      void invalidateEvent(client, keys.issues);
    if (readMusic && user?.state.data?.role === 'admin') {
      resumeHealth?.();
      void refreshHealth(client);
    }
    if (!readMusic || accountChanged) clear(music);
    if (readMusic) void client.invalidateQueries(music, { cancelRefetch: false });
  }
}
