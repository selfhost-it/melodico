import { ApiError, api, queryClient } from '../api';
import type { components } from '../api/schema';
import { invalidations } from '../api/queries';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';

/** Step 4 of "Metadati da Deezer": what the import gets and what it did. */
export type ImportRequest = components['schemas']['DeezerImportRequest'];
export type Imported = components['schemas']['DeezerImported'];

/** The album, its artists and the lists show the new values at once; library.changed tells the others. */
function reload(): Promise<unknown> {
  return Promise.all(
    invalidations['library.changed'].map((queryKey) => queryClient.invalidateQueries({ queryKey }))
  );
}

/** A refused change: a toast, unless the API client showed the one of a 403 already. */
export function failed(e: unknown): void {
  if (!(e instanceof ApiError && e.status === 403)) toast(m.action_failed());
}

/** Imports the Deezer album of `body` into the album `albumId`. */
export async function importAlbum(albumId: number, body: ImportRequest): Promise<Imported> {
  const { data } = await api.POST('/api/albums/{id}/deezer/import', {
    params: { path: { id: albumId } },
    body
  });
  await reload();
  return data!;
}

/** "Annulla importazione Deezer": the album `albumId` shows the values of its files again. */
export async function restoreAlbum(albumId: number): Promise<void> {
  await api.POST('/api/albums/{id}/deezer/restore', { params: { path: { id: albumId } } });
  await reload();
}

/** "Metadati e copertina importati da Deezer: Kind of Blue". */
export function importedMessage(imported: Imported): string {
  const title = imported.title;
  return imported.cover ? m.deezer_imported_cover({ title }) : m.deezer_imported({ title });
}
