import type { QueryClient } from '@tanstack/svelte-query';
import {
  cancelInitialBooks,
  endScan,
  invalidations,
  keys,
  patchAlbumList,
  patchTrackLists,
  type UserDataChange
} from './queries';
import {
  cancelInitialLyrics,
  cancelTrackRefresh,
  invalidateEvent,
  refreshHealth,
  refreshLibrary,
  resync
} from './track-refresh';

/** The state of the event stream: it feeds the "Server online" indicator. */
export const connection = $state({ online: false, healthResyncs: 0 });

/** `job.progress`: a running job, such as the scan in Settings. */
export type JobProgress = {
  id: number;
  kind: string;
  percent: number;
  message?: string | null;
  counters?: Record<string, number> | null;
};

/** `job.finished`: how a job ended, with the error of a failed one. */
export type JobEnd = { id: number; kind: string; state: string; error?: string | null };

/** `radio.title`: the title on air of the station the user listens to. */
export type RadioTitle = { station_id: string; title: string };

/**
 * What the events tell beyond stale queries: the latest progress of each running job by kind, until
 * its `job.finished`, how the last job of each kind ended since the page loaded (`job.finished`),
 * whether a scan stopped on a music folder that looks unmounted (`library.unmounted`, admins only)
 * since the last full scan that ended well (`library.mounted`), and the latest title on air
 * (`radio.title`).
 */
export const live = $state({
  jobs: {} as Record<string, JobProgress>,
  ended: {} as Record<string, JobEnd>,
  unmounted: false,
  radio: null as RadioTitle | null
});

/** Pending edits receive track and album events. The player queue follows the disabled flag. */
export const userData: {
  resync?: () => void;
  edit?: (change: UserDataChange & { id: number; kind: 'album' | 'track' }) => void;
  disabled?: (id: number, disabled: boolean) => void;
} = {};

/** Applies the data of an event to `live`, and tells `userData` of track and album changes. */
export function applyEvent(name: string, data: unknown): void {
  const job = data as { kind?: string };
  const change = data as UserDataChange;
  if (name === 'userdata.changed' && change.id !== undefined) {
    if (change.kind === 'track' || change.kind === 'album')
      userData.edit?.({ ...change, id: change.id, kind: change.kind });
    if (change.kind === 'track' && typeof change.disabled === 'boolean')
      userData.disabled?.(change.id, change.disabled);
  }
  if (name === 'job.progress' && job.kind) live.jobs[job.kind] = data as JobProgress;
  if (name === 'job.finished' && job.kind) {
    delete live.jobs[job.kind];
    live.ended[job.kind] = data as JobEnd;
  }
  if (name === 'library.unmounted') live.unmounted = true;
  if (name === 'library.mounted') live.unmounted = false;
  if (name === 'radio.title') live.radio = data as RadioTitle;
}

const liveEvents = [
  'job.progress',
  'job.finished',
  'library.unmounted',
  'library.mounted',
  'userdata.changed',
  'radio.title'
];

/** The wait before connecting again: it doubles after each failure, up to the last. */
export const FIRST_DELAY = 1000;
export const LAST_DELAY = 30_000;

export type OpenSource = (url: string) => EventSource;

/**
 * Listens to GET /api/events: each event invalidates its queries (`invalidations`), so the open views
 * load their data again. A lost connection is opened again with backoff; once back, every query is
 * invalidated, as the events of the time offline are lost. Each loss calls `lost`: an EventSource
 * never tells a 401, so the caller asks the server whether the session has ended. It does so when
 * the stream would connect again: a page that is leaving (reload, navigation) loses its stream too, and
 * is gone by then. Returns the function that stops it.
 */
export function connectEvents(
  client: QueryClient,
  open: OpenSource = (url) => new EventSource(url),
  lost: () => void = () => {}
): () => void {
  let source: EventSource | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let delay = FIRST_DELAY;
  let retrying = false;
  let stopped = false;

  function recover(rightsChanged: boolean) {
    userData.resync?.();
    resync(client, rightsChanged, () => {
      // Discard catalog cursors only after the access check, just before reading again.
      connection.healthResyncs++;
    });
  }

  function connect() {
    const current = open('/api/events');
    source = current;
    current.onopen = () => {
      if (current !== source || stopped) return;
      connection.online = true;
      delay = FIRST_DELAY;
      // The jobs may have ended while the stream was down, and the folder may be back: the reloaded
      // queries tell how they are.
      if (retrying) {
        retrying = false;
        live.jobs = {};
        live.unmounted = false;
        recover(false);
      }
    };
    // The browser would retry on its own at a fixed pace: close and retry with backoff instead.
    current.onerror = () => {
      if (current !== source || stopped) return;
      // Even the first connection can fail before opening and miss events.
      retrying = true;
      source = undefined;
      current.close();
      connection.online = false;
      timer = setTimeout(() => {
        lost();
        connect();
      }, delay);
      delay = Math.min(delay * 2, LAST_DELAY);
    };
    for (const [name, queryKeys] of Object.entries(invalidations)) {
      if (name === 'userdata.changed') continue;
      current.addEventListener(name, () => {
        if (stopped || current !== source) return;
        if (name === 'library.changed') {
          void refreshLibrary(client);
          return;
        }
        if (name === 'settings.changed') {
          // A new retention period changes cleanup dates for tracks already missing.
          void refreshHealth(client);
          // Both the playback policy and the track's availability may have changed.
          cancelInitialBooks(client, keys.server);
          cancelInitialLyrics(client);
        }
        // Invalidate a fresh status even when a first read predates the event.
        if (name === 'job.finished' || name === 'settings.changed')
          cancelInitialBooks(client, [...keys.jobs, 'lyrics-batch']);
        // A first read may predate a sharing revocation or a reorder.
        if (name === 'playlist.changed') cancelInitialBooks(client, keys.playlists);
        for (const queryKey of queryKeys) void invalidateEvent(client, queryKey);
      });
    }
    // The rights of the user changed: the sidebar (`keys.me`) and any page may show something else.
    current.addEventListener('rights.changed', () => {
      if (!stopped && current === source) recover(true);
    });
    for (const name of liveEvents) {
      current.addEventListener(name, (event) => {
        if (stopped || current !== source) return;
        try {
          const data = JSON.parse((event as MessageEvent<string>).data);
          applyEvent(name, data);
          if (name === 'userdata.changed') {
            patchTrackLists(client, data as UserDataChange);
            patchAlbumList(client, data);
            void refreshLibrary(client, data);
          }
          // The scanner sends no library.changed: the end of a scan, even a failed or cancelled one
          // that wrote part of its work, may have changed the library.
          if (name === 'job.finished' && (data as { kind?: string }).kind === 'scan') {
            endScan(client, data);
            void refreshLibrary(client);
          }
          if (name === 'job.finished' && (data as JobEnd).kind === 'lyrics_batch') {
            cancelInitialLyrics(client);
            void client.invalidateQueries({ queryKey: [...keys.library, 'lyrics'] });
            cancelInitialBooks(client, [...keys.health, 'lyrics']);
            void client.invalidateQueries({ queryKey: [...keys.health, 'lyrics'] });
          }
          // A new radio catalog; a failed update leaves the old one.
          const end = data as JobEnd;
          if (name === 'job.finished' && end.kind === 'radio_catalog' && end.state === 'done') {
            void client.invalidateQueries({ queryKey: keys.radio });
          }
        } catch {
          // An event without JSON data changes nothing.
        }
      });
    }
  }

  connect();
  return () => {
    stopped = true;
    clearTimeout(timer);
    cancelTrackRefresh(client);
    source?.close();
    connection.online = false;
  };
}
