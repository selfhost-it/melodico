import { QueryClient, type InfiniteData, type QueryKey } from '@tanstack/svelte-query';
import { ApiError } from './errors';
import type { components } from './schema';

const users = ['users'] as const;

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
  search: ['search'],
  playlists: ['playlists'],
  settings: ['settings'],
  jobs: ['jobs'],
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

const library = [
  keys.albums,
  keys.albumList,
  keys.artists,
  keys.tracks,
  keys.trackList,
  keys.genres,
  keys.home,
  keys.folders,
  keys.library,
  keys.search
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
  'settings.changed': [keys.settings, keys.server],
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

/**
 * Writes a change of the user data of a track into the loaded pages of `keys.trackList`. A reload
 * would fetch every page loaded so far, one after the other: 200 with 100,000 tracks. The row keeps its
 * place until the list loads again, even where it no longer matches the filter or the sort.
 */
export function patchTrackLists(client: QueryClient, change: UserDataChange): void {
  const { kind, id } = change;
  if (kind !== 'track' || id === undefined) return;
  const patch = Object.fromEntries(fields.filter((f) => f in change).map((f) => [f, change[f]]));
  client.setQueriesData<InfiniteData<{ items: { id: number }[] }>>(
    { queryKey: keys.trackList },
    (data) =>
      data && {
        ...data,
        pages: data.pages.map((page) =>
          page.items.some((t) => t.id === id)
            ? { ...page, items: page.items.map((t) => (t.id === id ? { ...t, ...patch } : t)) }
            : page
        )
      }
  );
}

type AlbumPages = InfiniteData<{ items: { id: number; favorite: boolean }[] }>;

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
  client.setQueryData<ScanState>([...keys.jobs, 'scan'], (data) => {
    const run = data?.running;
    if (!run) return data;
    const ended = {
      state: end.state ?? 'done',
      error: end.error,
      finished_at: Math.floor(now / 1000)
    };
    return { running: null, last: { ...run, ...ended } };
  });
  // The write made the query fresh again: it still reloads, for the counters of the end.
  void client.invalidateQueries({ queryKey: [...keys.jobs, 'scan'] });
}

/** The query cache of the app. An error of the client (4xx) is not tried again. */
export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: (failures, error) => !(error instanceof ApiError && error.status < 500) && failures < 2
    }
  }
});
