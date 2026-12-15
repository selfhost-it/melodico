import type { QueryClient } from '@tanstack/svelte-query';
import {
  endScan,
  invalidations,
  keys,
  patchAlbumList,
  patchTrackLists,
  type UserDataChange
} from './queries';

/** The state of the event stream: it feeds the "Server online" indicator. */
export const connection = $state({ online: false });

/** `job.progress`: a running job, such as the scan in the sidebar. */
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
 * since the last scan that ended well, and the latest title on air (`radio.title`).
 */
export const live = $state({
  jobs: {} as Record<string, JobProgress>,
  ended: {} as Record<string, JobEnd>,
  unmounted: false,
  radio: null as RadioTitle | null
});

/** Who hears of a track disabled or enabled again (`userdata.changed`): the queue of the player. */
export const userData: { disabled?: (id: number, disabled: boolean) => void } = {};

/** Applies the data of an event to `live`, and tells `userData` of a disabled track. */
export function applyEvent(name: string, data: unknown): void {
  const job = data as { kind?: string; state?: string };
  const change = data as { kind?: string; id?: number; disabled?: boolean };
  if (name === 'userdata.changed' && change.kind === 'track' && change.id !== undefined) {
    if (typeof change.disabled === 'boolean') userData.disabled?.(change.id, change.disabled);
  }
  if (name === 'job.progress' && job.kind) live.jobs[job.kind] = data as JobProgress;
  if (name === 'job.finished' && job.kind) {
    delete live.jobs[job.kind];
    live.ended[job.kind] = data as JobEnd;
    if (job.kind === 'scan' && job.state === 'done') live.unmounted = false;
  }
  if (name === 'library.unmounted') live.unmounted = true;
  if (name === 'radio.title') live.radio = data as RadioTitle;
}

const liveEvents = [
  'job.progress',
  'job.finished',
  'library.unmounted',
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
  let connected = false;
  let stopped = false;

  function connect() {
    const current = open('/api/events');
    source = current;
    current.onopen = () => {
      connection.online = true;
      delay = FIRST_DELAY;
      // The jobs may have ended while the stream was down: the reloaded queries tell how they are.
      if (connected) {
        live.jobs = {};
        void client.invalidateQueries();
      }
      connected = true;
    };
    // The browser would retry on its own at a fixed pace: close and retry with backoff instead.
    current.onerror = () => {
      current.close();
      connection.online = false;
      if (stopped) return;
      timer = setTimeout(() => {
        lost();
        connect();
      }, delay);
      delay = Math.min(delay * 2, LAST_DELAY);
    };
    for (const [name, queryKeys] of Object.entries(invalidations)) {
      current.addEventListener(name, () => {
        for (const queryKey of queryKeys) void client.invalidateQueries({ queryKey });
      });
    }
    // The rights of the user changed: the sidebar (`keys.me`) and any page may show something else.
    current.addEventListener('rights.changed', () => void client.invalidateQueries());
    for (const name of liveEvents) {
      current.addEventListener(name, (event) => {
        try {
          const data = JSON.parse((event as MessageEvent<string>).data);
          applyEvent(name, data);
          if (name === 'userdata.changed') {
            patchTrackLists(client, data as UserDataChange);
            patchAlbumList(client, data);
          }
          // The scanner sends no library.changed: the end of a scan, even a failed or cancelled one
          // that wrote part of its work, may have changed the library.
          if (name === 'job.finished' && (data as { kind?: string }).kind === 'scan') {
            endScan(client, data);
            for (const queryKey of invalidations['library.changed']) {
              void client.invalidateQueries({ queryKey });
            }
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
    source?.close();
    connection.online = false;
  };
}
