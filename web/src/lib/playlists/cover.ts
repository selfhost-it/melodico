import type { createApi } from '../api/client';

type Api = ReturnType<typeof createApi>;

/** The largest image "Carica" sends: the server takes at most 10 MiB (docs/playlists.md, "Covers"). */
export const coverUploadMax = 10 * 1024 * 1024;

/** The formats of an uploaded cover. */
export const coverTypes = ['image/jpeg', 'image/png', 'image/webp'];

/** The URL of the cover of a playlist, `size` pixels wide; undefined while it has none. */
export function playlistCoverUrl(
  playlist: { id: number; cover_hash?: string | null },
  size: 64 | 128 | 256 | 512 | 1024
): string | undefined {
  if (!playlist.cover_hash) return undefined;
  return `/api/images/playlist/${playlist.id}?size=${size}&v=${playlist.cover_hash}`;
}

/** Whether "Carica" may send `file`: a JPEG, PNG or WebP of at most 10 MiB. */
export function coverFileOk(file: Blob): boolean {
  return coverTypes.includes(file.type) && file.size <= coverUploadMax;
}

/** "Carica": the image `file` becomes the cover of the playlist `id`. */
export async function uploadCover(api: Api, id: number, file: Blob): Promise<void> {
  await api.PUT('/api/playlists/{id}/cover', {
    params: { path: { id } },
    body: file as never,
    bodySerializer: (body: unknown) => body as Blob,
    headers: { 'Content-Type': file.type }
  });
}

/** "Collage": the playlist `id` goes back to the collage of its albums. */
export async function restoreCollage(api: Api, id: number): Promise<void> {
  await api.DELETE('/api/playlists/{id}/cover', { params: { path: { id } } });
}

/** The prompt of a generated cover of the playlist `id`, for the user to change (docs/ai.md). */
export async function coverPrompt(
  api: Api,
  id: number
): Promise<{ prompt: string; refined: boolean }> {
  const answer = await api.POST('/api/playlists/{id}/cover/prompt', { params: { path: { id } } });
  return answer.data!;
}

/** "Genera copertina": the image model makes the cover of the playlist `id` from `prompt`. */
export async function generateCover(api: Api, id: number, prompt: string): Promise<void> {
  await api.POST('/api/playlists/{id}/cover/ai', {
    params: { path: { id } },
    body: { prompt: prompt.trim() }
  });
}

/** "Copertina precedente": the cover before the last change of the playlist `id` comes back. */
export async function previousCover(api: Api, id: number): Promise<void> {
  await api.POST('/api/playlists/{id}/cover/previous', { params: { path: { id } } });
}
