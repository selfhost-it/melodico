import { ApiError, api, keys, queryClient } from '../api';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { freeName } from './meta';
import type { SmartRules } from '../smart/rules';
import type { Playlist, PlaylistSummary } from './queries';

// The changes of the playlists from the web app (docs/playlists.md). Each one reloads the playlists
// once the server took it; playlist.changed tells the other views.

/** A refused change: a toast, unless the API client showed the one of a 403 already. */
export function failed(e: unknown): void {
  if (!(e instanceof ApiError && e.status === 403)) toast(m.action_failed());
}

const reload = () => queryClient.invalidateQueries({ queryKey: keys.playlists });

/** A new manual playlist `name` with `tracks` in that order; resolves its id. */
export async function createPlaylist(name: string, tracks: number[] = []): Promise<number> {
  const { data } = await api.POST('/api/playlists', { body: { name } });
  const id = data!.id;
  if (tracks.length) {
    await api.POST('/api/playlists/{id}/tracks', { params: { path: { id } }, body: { tracks } });
  }
  await reload();
  return id;
}

/** The names of the playlists of the user, as the list last loaded them. */
export function myNames(): string[] {
  const list = queryClient.getQueryData<PlaylistSummary[]>(keys.playlists) ?? [];
  return list.filter((p) => p.mine).map((p) => p.name);
}

/** "Nuova playlist": an empty playlist, named so that no other of the user has its name. */
export async function newPlaylist(): Promise<void> {
  const name = freeName(m.playlist_new(), myNames());
  try {
    await createPlaylist(name);
    toast(m.playlist_created({ name }));
  } catch (e) {
    failed(e);
  }
}

const at = (id: number) => ({ params: { path: { id } } });

/** Sends a change of the playlist; true once the server took it and the views reload. */
export async function change(send: () => Promise<unknown>): Promise<boolean> {
  try {
    await send();
    await reload();
    return true;
  } catch (e) {
    failed(e);
    return false;
  }
}

/** `tracks`, in that order, at `position` or at the end. */
export const addTracks = (id: number, tracks: number[], position?: number) =>
  api.POST('/api/playlists/{id}/tracks', { ...at(id), body: { tracks, position } });

export const removeAt = (id: number, position: number) =>
  api.DELETE('/api/playlists/{id}/tracks/{position}', { params: { path: { id, position } } });

export const moveTrack = (id: number, from: number, to: number) =>
  api.POST('/api/playlists/{id}/move', { ...at(id), body: { from, to } });

export const editPlaylist = (
  id: number,
  body: { name?: string; description?: string; shared?: boolean; smart?: SmartRules }
) => api.PATCH('/api/playlists/{id}', { ...at(id), body });

export const deletePlaylist = (id: number) => api.DELETE('/api/playlists/{id}', at(id));

/** "Salva una copia": a playlist of the user like `id`; resolves the copy. */
export async function copyPlaylist(id: number): Promise<Playlist | undefined> {
  try {
    const { data } = await api.POST('/api/playlists/{id}/copy', at(id));
    await reload();
    return data;
  } catch (e) {
    failed(e);
    return undefined;
  }
}
