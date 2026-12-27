import type { components } from '../api/schema';
import { numberFormat } from '../i18n/format';
import { m } from '../paraglide/messages';
import { getLocale, type Locale } from '../paraglide/runtime';

export type Album = components['schemas']['AlbumPage'];

/** The cover of `album` at `size` pixels (docs/images.md); none when the scan found none. */
export function coverUrl(album: Album, size: 64 | 128 | 256 | 512 | 1024): string | undefined {
  if (!album.cover_hash) return undefined;
  return `/api/images/album/${album.id}?size=${size}&v=${album.cover_hash}`;
}

/** "Media dei brani": one decimal, "4,2" in Italian; a dash when no track is rated. */
export function formatAverage(
  value: number | null | undefined,
  locale: Locale = getLocale()
): string {
  if (value == null) return '–';
  return new Intl.NumberFormat(locale, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1
  }).format(value);
}

/**
 * The format of an album in the language: the server writes "FLAC 16/44.1", or "mixed" when
 * its tracks differ; "FLAC 16/44,1" and "Misto" in Italian.
 */
export function formatOf(format: string, locale: Locale = getLocale()): string {
  if (format === 'mixed') return m.album_format_mixed({}, { locale });
  const point = numberFormat(locale, {})
    .formatToParts(1.5)
    .find((p) => p.type === 'decimal')?.value;
  return format.replace(/(\d)\.(\d)/g, `$1${point ?? '.'}$2`);
}
