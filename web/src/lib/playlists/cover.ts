import { calendarDays, formatDayTime } from '../i18n/format';
import { getLocale, type Locale } from '../paraglide/runtime';
import { m } from '../paraglide/messages';
import type { components } from '../api/schema';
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

export type CoverImage = components['schemas']['PlaylistCoverImage'];
export type Panel = components['schemas']['PlaylistCovers'];
export type Choice = { mode: 'collage' } | { mode: 'image'; image_id: number };

export async function coverPanel(api: Api, id: number, signal?: AbortSignal): Promise<Panel> {
  return (await api.GET('/api/playlists/{id}/covers', { signal, params: { path: { id } } })).data!;
}

export async function uploadCover(api: Api, id: number, file: File): Promise<CoverImage> {
  const answer = await api.POST('/api/playlists/{id}/covers/upload', {
    params: { path: { id }, query: { name: file.name } },
    body: file as never,
    bodySerializer: (body: unknown) => body as Blob,
    headers: { 'Content-Type': file.type }
  });
  return answer.data!;
}

export async function chooseCover(api: Api, id: number, choice: Choice): Promise<void> {
  await api.PUT('/api/playlists/{id}/cover', { params: { path: { id } }, body: choice });
}

export async function deleteCover(api: Api, id: number, image: number): Promise<void> {
  await api.DELETE('/api/playlists/{id}/covers/{image}', { params: { path: { id, image } } });
}

/** The prompt of a generated cover of the playlist `id`, for the user to change (docs/ai.md). */
export async function coverPrompt(
  api: Api,
  id: number,
  lang: 'it' | 'en'
): Promise<{ prompt: string; refined: boolean }> {
  return (
    await api.POST('/api/playlists/{id}/cover/prompt', {
      params: { path: { id }, query: { lang } }
    })
  ).data!;
}

/** Save a newly generated cover for later selection. */
export async function generateCover(
  api: Api,
  id: number,
  description: string
): Promise<CoverImage> {
  return (
    await api.POST('/api/playlists/{id}/covers/generate', {
      params: { path: { id } },
      body: { description: description.trim() }
    })
  ).data!;
}

export function coverImageUrl(id: number, image: CoverImage, size: 256 | 512): string {
  return `/api/images/playlist/${id}/covers/${image.id}?size=${size}&v=${image.hash}`;
}

export function coverWhen(date: Date, now = new Date(), locale: Locale = getLocale()): string {
  if (now.getTime() - date.getTime() < 60000) return m.cover_when_now({}, { locale });
  const days = calendarDays(date, now);
  if (days === 0) return formatDayTime(date, now, locale);
  if (days === -1)
    return new Intl.RelativeTimeFormat(locale, { numeric: 'auto' }).format(-1, 'day');
  return new Intl.DateTimeFormat(locale, {
    day: 'numeric',
    month: 'short',
    year: date.getFullYear() === now.getFullYear() ? undefined : 'numeric'
  }).format(date);
}
