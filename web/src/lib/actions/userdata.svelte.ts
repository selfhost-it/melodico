import { api, queryClient } from '../api';
import { userData } from '../api/events.svelte';
import { ApiError } from '../api/errors';
import { keys, patchAlbumList, patchTrackLists, type UserDataChange } from '../api/queries';
import { refreshLibrary, scheduleTracks } from '../api/track-refresh';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';

/** What a user rates and marks as favorite. */
export type MusicKind = 'track' | 'album' | 'artist';
export type Kind = MusicKind | 'audiobook';
type Field = 'rating' | 'favorite' | 'disabled';

/**
 * The changes of the user on screen before the server confirms them, by `kind:id:field`. Each one
 * goes once the reloaded data carries it, or if the server refuses it: the screen then shows what
 * the server holds, never an older change that may have failed too.
 */
type Edit = { mine: number; value: unknown; echoed: boolean; reconcile?: boolean };
const pending: Record<string, Edit> = $state({});
let changes = 0;
let session = 0;

const keyOf = (kind: Kind, id: number, field: Field) => `${kind}:${id}:${field}`;

/** Once the stream confirms a write, later events take precedence over a delayed PUT response. */
export function watchChanges() {
  // Events lost in a stream gap can include both our echo and a newer write.
  // Stop masking the server snapshot while a delayed reply is outstanding.
  userData.resync = () => {
    for (const key of Object.keys(pending)) {
      if (key.startsWith('track:') || key.startsWith('album:')) pending[key].reconcile = true;
    }
  };
  userData.edit = (change) => {
    for (const field of ['rating', 'favorite', 'disabled'] as const) {
      if (!(field in change)) continue;
      const edit = pending[keyOf(change.kind, change.id, field)];
      if (edit && (edit.echoed || edit.value === change[field])) {
        edit.echoed = true;
        edit.value = change[field];
      }
    }
  };
  return () => {
    userData.edit = undefined;
    userData.resync = undefined;
    session++;
    for (const key of Object.keys(pending)) delete pending[key];
  };
}

/** The value to show: the pending change of the user, else `server`. */
export function shown<T>(kind: Kind, id: number, field: Field, server: T): T {
  const edit = pending[keyOf(kind, id, field)];
  return edit && !edit.reconcile ? (edit.value as T) : server;
}

/**
 * Shows `value` at once and sends it: the number of the change once the server took it, which the
 * loaded pages of the tracks page and of the album list then hold (`patchTrackLists`,
 * `patchAlbumList`). On a refusal the screen goes back and a toast says so (a 403 has its toast
 * already, api/index.ts).
 */
async function send(
  kind: Kind,
  id: number,
  field: Field,
  value: unknown,
  request: () => Promise<unknown>
) {
  const key = keyOf(kind, id, field);
  const mine = ++changes;
  const started = session;
  pending[key] = { mine, value, echoed: false };
  try {
    await request();
  } catch (e) {
    if (started !== session) return null;
    if (pending[key]?.mine === mine) delete pending[key];
    if (!(e instanceof ApiError && e.status === 403)) toast(m.action_failed());
    return null;
  }
  if (started !== session) return null;
  if (pending[key]?.mine === mine && !pending[key].echoed) {
    // The PUT may have committed on either side of the resync snapshot. Only a
    // read started after confirmation can order these writes without an echo.
    if (pending[key].reconcile) {
      if (kind === 'album') void queryClient.invalidateQueries({ queryKey: keys.albumList });
      else void scheduleTracks(queryClient);
    } else {
      patchTrackLists(queryClient, { kind, id, [field]: value });
      patchAlbumList(queryClient, { kind, id, [field]: value });
    }
  }
  return mine;
}

/** Reloads the data, then leaves each change saved to it, unless a newer one came since. */
async function settle(saved: [key: string, mine: number][], change: UserDataChange) {
  await refreshLibrary(queryClient, change);
  const current = saved.every(([key, mine]) => {
    const edit = pending[key];
    return edit?.mine === mine && !edit.reconcile && edit.value === change.favorite;
  });
  for (const [key, mine] of saved) if (pending[key]?.mine === mine) delete pending[key];
  return current;
}

/** Shows `value` at once and sends it (see `send`). A superseded album heart no longer needs a success notification. */
export async function change(
  kind: Kind,
  id: number,
  field: Field,
  value: unknown,
  request: () => Promise<unknown>
): Promise<boolean> {
  const key = keyOf(kind, id, field);
  const mine = await send(kind, id, field, value, request);
  if (mine === null) return false;
  const current = await settle([[key, mine]], { kind, id, [field]: value });
  return kind !== 'album' || field !== 'favorite' || current;
}

/** "Il tuo voto": 1 to 5, or null to remove it. */
export function rate(kind: Kind, id: number, rating: number | null): Promise<boolean> {
  return change(kind, id, 'rating', rating, () =>
    kind === 'audiobook'
      ? api.PUT('/api/audiobooks/{id}/rating', { params: { path: { id } }, body: { rating } })
      : api.PUT('/api/ratings/{kind}/{id}', { params: { path: { kind, id } }, body: { rating } })
  );
}

/** "Aggiungi ai preferiti" / "Togli dai preferiti". */
export function setFavorite(kind: Kind, id: number, favorite: boolean): Promise<boolean> {
  if (kind === 'audiobook') {
    const options = { params: { path: { id } } };
    return change(kind, id, 'favorite', favorite, () =>
      favorite
        ? api.PUT('/api/audiobooks/{id}/favorite', options)
        : api.DELETE('/api/audiobooks/{id}/favorite', options)
    );
  }
  const options = { params: { path: { kind, id } } };
  return change(kind, id, 'favorite', favorite, () =>
    favorite
      ? api.PUT('/api/favorites/{kind}/{id}', options)
      : api.DELETE('/api/favorites/{kind}/{id}', options)
  );
}

/** "Disattiva" / "Riattiva" a track, with the toast of the design once the server took it. */
export async function setDisabled(id: number, title: string, disabled: boolean): Promise<void> {
  const options = { params: { path: { id } } };
  const done = await change('track', id, 'disabled', disabled, () =>
    disabled
      ? api.PUT('/api/disabled-tracks/{id}', options)
      : api.DELETE('/api/disabled-tracks/{id}', options)
  );
  if (done) toast(disabled ? m.action_disabled({ title }) : m.action_enabled({ title }));
}

/**
 * "Disattiva" on the selected tracks: one request each, one reload and one toast for all.
 * shortcut: one request per track, the API has no batch; add one if large selections get slow.
 */
export async function disableAll(ids: readonly number[]): Promise<void> {
  const keys = ids.map((id) => keyOf('track', id, 'disabled'));
  const sent = await Promise.all(
    ids.map((id) =>
      send('track', id, 'disabled', true, () =>
        api.PUT('/api/disabled-tracks/{id}', { params: { path: { id } } })
      )
    )
  );
  const saved = keys.flatMap((key, i) =>
    sent[i] === null ? [] : [[key, sent[i]] as [string, number]]
  );
  if (!saved.length) return;
  await settle(saved, { kind: 'track', disabled: true });
  toast(m.tracks_disabled_count({ count: saved.length }));
}
