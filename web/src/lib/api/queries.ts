import { QueryClient, type InfiniteData, type Query, type QueryKey } from '@tanstack/svelte-query';
import { ApiError } from './errors';
import type { components } from './schema';

const users = ['users'] as const;
const jobs = ['jobs'] as const;

/**
 * The root of the query keys of each resource. A query starts with its root, for example
 * `[...keys.albums, { sort }]` or `[...keys.albums, id]`: invalidating the root refreshes them all.
 */
export const keys = {
  albums: ['albums'],
  audiobooks: ['library', 'audiobooks'],
  // The Albums page: every page of up to 8,000 albums, out of the root of the albums.
  albumList: ['album-list'],
  artists: ['artists'],
  tracks: ['tracks'],
  /** The tracks page, loaded 500 at a time: `userdata.changed` patches it (`patchTrackLists`). */
  trackList: ['track-list'],
  genres: ['genres'],
  /** The Home page: its statistics and the mixes of today. */
  home: ['home'],
  folders: ['folders'],
  library: ['library'],
  health: ['health'],
  search: ['search'],
  playlists: ['playlists'],
  settings: ['settings'],
  jobs,
  issues: [...jobs, 'issues'],
  me: ['me'],
  sessions: ['sessions'],
  appKeys: ['app-keys'],
  prefs: ['prefs'],
  server: ['server'],
  /** The Users page of the admins, with the devices of each user below it. */
  users,
  userList: [...users, 'list'],
  /** The Radio page: the catalog, the favorites and the personal stations. */
  radio: ['radio']
} as const satisfies Record<string, QueryKey>;

/**
 * TanStack otherwise reuses a pending first read and clears the invalidation on success. Of the
 * books, unless `queryKey` names another resource.
 */
export function cancelInitialBooks(client: QueryClient, queryKey: QueryKey = keys.audiobooks) {
  void client.cancelQueries({ queryKey, predicate: (query) => query.state.data === undefined });
}

const library = [
  keys.issues,
  keys.albums,
  keys.albumList,
  keys.artists,
  keys.tracks,
  keys.trackList,
  keys.genres,
  keys.home,
  keys.folders,
  keys.library,
  keys.search,
  // A track that went missing or came back shows in the playlists that hold it.
  keys.playlists
];

/** The queries each event of GET /api/events makes stale (docs/architecture.md, "Events"). */
export const invalidations: Record<string, readonly QueryKey[]> = {
  'library.changed': library,
  // A rating, favorite or disabled track shows in the lists and pages of albums, artists and tracks,
  // and in the tracks of the playlists. The album list is patched instead (patchAlbumList).
  'userdata.changed': [
    keys.audiobooks,
    keys.albums,
    keys.artists,
    keys.tracks,
    keys.search,
    keys.playlists
  ],
  'playlist.changed': [keys.playlists, keys.home],
  // The server info says which features are on, Deezer among them.
  'settings.changed': [
    keys.issues,
    keys.settings,
    keys.server,
    [...keys.library, 'lyrics'],
    [...keys.jobs, 'lyrics-batch'],
    [...keys.jobs, 'scan']
  ],
  'job.finished': [keys.jobs],
  // Refresh online status on user cards when playback changes.
  'nowplaying.changed': [keys.userList]
};

/** A change of the user data of a track, or of an album or an artist, as `userdata.changed` tells it. */
export type UserDataChange = {
  kind?: string;
  id?: number;
  rating?: number | null;
  favorite?: boolean;
  disabled?: boolean;
};

const fields = ['rating', 'favorite', 'disabled'] as const;
type Track = { id: number } & Pick<UserDataChange, (typeof fields)[number]>;
type TrackPages = InfiniteData<{ items: Track[] }>;

// A fetch (including fetchNextPage) resolves with its own snapshot of all the pages.
// Reapply only changes received during that fetch, including changes to incoming rows.
const pending = new WeakMap<Query, Map<number, Track>>();

/**
 * Writes a change of the user data of a track into the loaded pages of `keys.trackList`. A reload
 * would fetch every page loaded so far, one after the other: 200 with 100,000 tracks. The row keeps its
 * place until the list loads again, even where it no longer matches the filter or the sort.
 */
export function patchTrackLists(client: QueryClient, change: UserDataChange): void {
  const { kind, id } = change;
  if (kind !== 'track' || id === undefined) return;
  for (const query of client.getQueryCache().findAll({ queryKey: keys.trackList })) {
    if (query.state.fetchStatus !== 'idle') {
      const changes = pending.get(query) ?? new Map<number, Track>();
      changes.set(id, { ...changes.get(id), ...change, id });
      pending.set(query, changes);
    }
    patchTrack(client, query.queryKey, { ...change, id });
  }
}

function patchTrack(client: QueryClient, key: QueryKey, change: Track) {
  const { id } = change;
  const changed = fields.filter((field) => field in change);
  client.setQueryData<TrackPages>(key, (data) => {
    if (!data) return;
    for (const [p, page] of data.pages.entries()) {
      const i = page.items.findIndex((t) => t.id === id);
      if (i < 0) continue;
      const track = page.items[i];
      // The write and its SSE echo may both arrive. Skip a second notification.
      if (changed.every((field) => track[field] === change[field])) return;
      const patch = Object.fromEntries(changed.map((field) => [field, change[field]]));
      const items = page.items.slice();
      items[i] = { ...track, ...patch };
      const pages = data.pages.slice();
      pages[p] = { ...page, items };
      return { ...data, pages };
    }
  });
}

type AlbumPages = InfiniteData<{
  total?: number;
  next?: string | null;
  items: { id: number; favorite: boolean }[];
}>;

// A final page can beat both the event and the HTTP confirmation. In that case
// the read is idle but its cursor may have crossed a newly moved favorite.
function needsAlbumRefresh(data?: AlbumPages) {
  const pages = data?.pages;
  if (!pages?.length) return false;
  if (pages.at(-1)?.next) return true;
  if (pages.length === 1) return false;
  const ids = new Set<number>();
  for (const page of pages) {
    for (const item of page.items) {
      if (ids.has(item.id)) return true;
      ids.add(item.id);
    }
  }
  return pages.some((page) => page.total !== undefined && page.total !== ids.size);
}

/**
 * Sets the favorite of an album in the loaded album lists. Reloading them would fetch again every
 * page of up to 8,000 albums for one heart. Other changes leave the lists alone.
 */
export function patchAlbumList(
  client: QueryClient,
  change: { kind?: string; id?: number; favorite?: unknown }
): void {
  const { kind, id, favorite } = change;
  if (kind !== 'album' || typeof favorite !== 'boolean') return;
  // A fetch can overwrite a patch with its older snapshot. A grouped cursor can
  // also miss or duplicate an album moved across it. Restart only unfinished or inconsistent reads.
  const interrupted = client
    .getQueryCache()
    .findAll({ queryKey: keys.albumList })
    .filter(
      (q) =>
        q.state.fetchStatus !== 'idle' ||
        (q.queryKey[3] && needsAlbumRefresh(q.state.data as AlbumPages | undefined))
    );
  for (const q of interrupted) void client.cancelQueries({ queryKey: q.queryKey, exact: true });
  client.setQueriesData<AlbumPages>({ queryKey: keys.albumList }, (data) =>
    data
      ? {
          ...data,
          pages: data.pages.map((p) =>
            p.items.some((a) => a.id === id)
              ? { ...p, items: p.items.map((a) => (a.id === id ? { ...a, favorite } : a)) }
              : p
          )
        }
      : data
  );
  for (const q of interrupted) void client.invalidateQueries({ queryKey: q.queryKey, exact: true });
}

/**
 * A play of the user was recorded, which no event tells: the album list sorted by plays loads again
 * the next time it shows, as the Albums page keeps it for 5 minutes. The other lists of
 * plays are not kept.
 */
export function playsChanged(client: QueryClient): void {
  void client.invalidateQueries({
    queryKey: keys.albumList,
    predicate: (query) => query.queryKey[1] === 'plays',
    refetchType: 'none'
  });
}

type ScanState = components['schemas']['ScanState'];

/**
 * Ends the running scan in the cache of `GET /api/library/scan` (`job.finished`), until the query
 * reloads: its progress is older than that of the events, and showed for a moment.
 */
export function endScan(
  client: QueryClient,
  end: { state?: string; error?: string | null },
  now = Date.now()
): void {
  const queryKey = [...keys.jobs, 'scan'];
  // A first read started before the event may still report this job as running.
  cancelInitialBooks(client, queryKey);
  client.setQueryData<ScanState>(queryKey, (data) => {
    const run = data?.running;
    if (!run) return data;
    const ended = {
      state: end.state ?? 'done',
      error: end.error,
      finished_at: Math.floor(now / 1000)
    };
    return { ...data, running: null, last: { ...run, ...ended } };
  });
  // The write made the query fresh again: it still reloads, for the counters of the end.
  void client.invalidateQueries({ queryKey });
}

/** The query cache of the app. An error of the client (4xx) is not tried again. */
export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: (failures, error) => !(error instanceof ApiError && error.status < 500) && failures < 2
    }
  }
});

queryClient.getQueryCache().subscribe((event) => {
  const { query } = event;
  if (query.queryKey[0] !== keys.trackList[0]) return;
  if (event.type === 'removed') {
    // A fetch callback can outlive cache eviction. Release the payload only when unobserved.
    pending.delete(query);
    if (query.getObserversCount() === 0) query.reset();
  } else if (event.type === 'updated' && query.state.fetchStatus === 'idle') {
    const changes = pending.get(query);
    if (!changes) return;
    pending.delete(query);
    if (event.action.type === 'success' && !event.action.manual) {
      for (const change of changes.values()) patchTrack(queryClient, query.queryKey, change);
    }
  }
});
