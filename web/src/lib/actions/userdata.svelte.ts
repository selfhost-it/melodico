import { api, queryClient } from '../api';
import { ApiError } from '../api/errors';
import { invalidations, patchAlbumList, patchTrackLists } from '../api/queries';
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
const pending: Record<string, unknown> = $state({});
/** The latest change of each key: an older answer leaves a newer change alone. */
const latest: Record<string, number> = {};
let changes = 0;

const keyOf = (kind: Kind, id: number, field: Field) => `${kind}:${id}:${field}`;

/** The value to show: the pending change of the user, else `server`. */
export function shown<T>(kind: Kind, id: number, field: Field, server: T): T {
  const key = keyOf(kind, id, field);
  return key in pending ? (pending[key] as T) : server;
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
  latest[key] = mine;
  pending[key] = value;
  try {
    await request();
  } catch (e) {
    if (latest[key] === mine) delete pending[key];
    if (!(e instanceof ApiError && e.status === 403)) toast(m.action_failed());
    return null;
  }
  if (latest[key] === mine) {
    patchTrackLists(queryClient, { kind, id, [field]: value });
    patchAlbumList(queryClient, { kind, id, [field]: value });
  }
  return mine;
}

/** Reloads the data, then leaves each change saved to it, unless a newer one came since. */
async function settle(saved: [key: string, mine: number][]) {
  await Promise.all(
    invalidations['userdata.changed'].map((queryKey) => queryClient.invalidateQueries({ queryKey }))
  );
  for (const [key, mine] of saved) if (latest[key] === mine) delete pending[key];
}

/** Shows `value` at once and sends it (see `send`). True when the server took it. */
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
  await settle([[key, mine]]);
  return true;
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
  await settle(saved);
  toast(m.tracks_disabled_count({ count: saved.length }));
}
