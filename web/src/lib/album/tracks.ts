import { tick } from 'svelte';
import type { components } from '../api/schema';
import { formatBytes, formatNumber } from '../i18n/format';
import { getLocale, type Locale } from '../paraglide/runtime';
import { fitColumns } from '../virtual/fit';

type Track = components['schemas']['Track'];
type Quality = components['schemas']['Quality'];
export type Column = components['schemas']['Column'];

/** The columns of the album page that the user can hide, with their width. */
export const ALBUM_COLUMNS = {
  rating: '176px',
  plays: '72px',
  last_played: '120px',
  duration: '64px',
  quality: '124px'
} satisfies Partial<Record<Column, string>>;
export type AlbumColumn = keyof typeof ALBUM_COLUMNS;

/** On a narrow screen, the lower the rank the longer a column shows. */
const RANKS: Record<AlbumColumn, number> = {
  rating: 1,
  duration: 2,
  plays: 3,
  last_played: 4,
  quality: 5
};

/**
 * The `columns` that fit a table `width` pixels wide, beside the number, the title, the favorite and
 * the menu; `stacked` when "Il tuo voto" does not fit there and shows under the title instead.
 * Before the table has a width, every column.
 */
export function albumLayout(
  columns: AlbumColumn[],
  width: number
): { columns: AlbumColumn[]; stacked: boolean } {
  if (!width) return { columns, stacked: false };
  // The padding and the gap of the grid (--space-3), the number, the title at least and the actions;
  // the title is as wide as the stars, which can go under it.
  const gap = 12;
  const fits = fitColumns(
    [
      { need: 56 + gap },
      { need: (columns.includes('rating') ? 160 : 140) + gap },
      { need: 96 },
      ...columns.map((c) => ({ need: parseInt(ALBUM_COLUMNS[c], 10) + gap, rank: RANKS[c] }))
    ],
    width - 2 * gap
  );
  const shown = columns.filter((_, i) => fits[i + 3]);
  return { columns: shown, stacked: columns.includes('rating') && !shown.includes('rating') };
}

/** Moving the rating between its own column and the title replaces the focused star. */
export async function preserveRatingFocus(table: HTMLElement) {
  const active = document.activeElement;
  if (!active || !table?.contains(active)) return;
  const row = active.closest('li');
  if (!row) return;
  const stars = () => [...row.querySelectorAll<HTMLButtonElement>('.rating button')];
  const index = stars().findIndex((star) => star === active);
  if (index < 0) return;
  await tick();
  if (document.activeElement === document.body) stars()[index]?.focus();
}

/** `tracks_columns` when the user never chose (docs/auth.md); "Ripristina predefinite" goes back to it. */
export const DEFAULT_COLUMNS: Column[] = ['album', 'rating', 'plays', 'duration', 'quality'];

/** The choice of every track list, `shown`, with `column` shown or not; each column once. */
export function toggleColumn(shown: Column[], column: Column, on: boolean): Column[] {
  const others = shown.filter((c) => c !== column);
  return on ? [...others, column] : others;
}

/** The orders of the tracks of an album: the album's, by title, by last play. */
export type Sort = 'album' | 'title-asc' | 'title-desc' | 'last-recent' | 'last-oldest';

/** The order a click on the header of `column` gives: its first direction, then the other. */
export function nextSort(sort: Sort, column: 'title' | 'last'): Sort {
  if (column === 'title') return sort === 'title-asc' ? 'title-desc' : 'title-asc';
  return sort === 'last-recent' ? 'last-oldest' : 'last-recent';
}

/**
 * `tracks`, in album order, sorted by `sort`; a tie keeps the album order. A track never played is
 * the furthest one.
 */
export function sortTracks<T extends Track>(
  tracks: T[],
  sort: Sort,
  locale: Locale = getLocale()
): T[] {
  const collator = new Intl.Collator(locale, { sensitivity: 'base', numeric: true });
  const last = (t: T) => t.last_played_at ?? 0;
  const compare: Record<Sort, ((a: T, b: T) => number) | undefined> = {
    album: undefined,
    'title-asc': (a, b) => collator.compare(a.title, b.title),
    'title-desc': (a, b) => collator.compare(b.title, a.title),
    'last-recent': (a, b) => last(b) - last(a),
    'last-oldest': (a, b) => last(a) - last(b)
  };
  const by = compare[sort];
  return by ? tracks.toSorted(by) : tracks;
}

/** The column "Qualità": the codec, depth and rate or bitrate, then bitrate and size, and all of it. */
export function qualityOf(
  quality: Quality,
  bytes: number,
  locale: Locale = getLocale()
): { codec: string; depth: string; detail: string; title: string } {
  const codec = quality.codec.toUpperCase();
  const khz =
    quality.sample_rate != null
      ? new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(
          quality.sample_rate / 1000
        )
      : undefined;
  const kbps =
    quality.bitrate != null ? `${formatNumber(quality.bitrate, locale)} kbps` : undefined;
  const depth =
    quality.lossless && quality.bit_depth != null && khz ? `${quality.bit_depth}/${khz}` : '';
  const detail = [kbps, formatBytes(bytes, locale)].filter(Boolean).join(' · ');
  const title = [
    codec,
    quality.lossless && quality.bit_depth != null ? `${quality.bit_depth} bit` : undefined,
    khz && `${khz} kHz`,
    kbps
  ]
    .filter(Boolean)
    .join(' · ');
  // A lossy file has no depth: its bit rate shows once, in the detail.
  return { codec, depth, detail, title };
}
