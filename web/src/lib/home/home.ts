import type { components } from '../api/schema';
import { artistName } from '../i18n/names';
import { m } from '../paraglide/messages';
import { getLocale, type Locale } from '../paraglide/runtime';

// The rules of the tiles of the Home page; its data in queries.ts.

export type Mix = components['schemas']['Mix'];

/** "Buongiorno" until noon, "Buon pomeriggio" until 18, then "Buonasera". */
export function greeting(hour: number): string {
  if (hour < 12) return m.home_morning();
  return hour < 18 ? m.home_afternoon() : m.home_evening();
}

/** The title, the line under it and the badge of a mix. */
export function mixText(mix: Mix): { title: string; hint: string; badge: string } {
  switch (mix.kind) {
    case 'five_stars':
      return {
        title: m.home_mix_five_stars(),
        hint: m.home_mix_five_stars_hint(),
        badge: m.home_mix_five_stars_kind()
      };
    case 'unplayed':
      return {
        title: m.home_mix_unplayed(),
        hint: m.home_mix_unplayed_hint(),
        badge: m.home_mix_unplayed_kind()
      };
    case 'artist_radio':
      return {
        title: m.home_mix_radio({ artist: artistName(mix.artist?.name) ?? '' }),
        hint: m.home_mix_radio_hint(),
        badge: m.home_mix_radio_kind()
      };
  }
}

/** The cover of album `id` whose cover is `hash`; none without a cover. */
export function albumCover(
  id: number,
  hash: string | null | undefined,
  size: 256 | 512
): string | undefined {
  return hash ? `/api/images/album/${id}?size=${size}&v=${hash}` : undefined;
}

/** The share of the heat map a cell takes, 0 (no listening) to 4 (the most), against the busiest hour. */
export function heatLevel(minutes: number, max: number): number {
  return minutes > 0 && max > 0 ? Math.max(1, Math.ceil((minutes / max) * 4)) : 0;
}

/** The names of the weekdays, Monday first: `narrow` for the rows of the map, `long` for the text. */
export function weekdays(style: 'narrow' | 'long', locale: Locale = getLocale()): string[] {
  const format = new Intl.DateTimeFormat(locale, { weekday: style });
  // 1 January 2024 was a Monday.
  return Array.from({ length: 7 }, (_, i) => format.format(new Date(2024, 0, 1 + i)));
}

/**
 * The text alternative of the heat map: for each day from Monday, its minutes and the hour with the
 * most of them (the earliest on a tie), or null without minutes.
 */
export function dayTotals(heatmap: number[][]): { minutes: number; hour: number | null }[] {
  return heatmap.map((hours) => {
    const minutes = hours.reduce((sum, n) => sum + n, 0);
    const top = Math.max(...hours);
    return { minutes, hour: minutes ? hours.indexOf(top) : null };
  });
}

/** An hour of the peak as the sentence says it: the end at midnight is 24, "tra le 21 e le 24". */
export const peakHour = (hour: number, end = false) => (end && hour === 0 ? 24 : hour);

type Peak = components['schemas']['Peak'];

/** The peak as a sentence, "la notte, tra le 22 e l’una": one is "l’una" in Italian. */
export function peakText(peak: Peak): string {
  const start = m.home_rhythm_hour({ hour: peakHour(peak.start_hour) });
  const end = m.home_rhythm_hour({ hour: peakHour(peak.end_hour, true) });
  const text = {
    morning: m.home_rhythm_morning,
    afternoon: m.home_rhythm_afternoon,
    evening: m.home_rhythm_evening,
    night: m.home_rhythm_night
  };
  return text[peak.period]({ start, end });
}

/** "+18%", "−5%" or "0%": the change of this week against the week before. */
export function formatChange(percent: number): string {
  return percent > 0 ? `+${percent}%` : percent < 0 ? `−${-percent}%` : '0%';
}

/** One translated sentence, including accounts that only have audiobooks. */
export function welcome(count: number, book: boolean): string {
  if (book) return count ? m.home_welcome_book({ count }) : m.home_book_only();
  return count ? m.home_welcome_new({ count }) : m.home_welcome_none();
}

/** Content time left in the whole book. Seeking changes progress, never music listening time. */
export function bookStats(
  book: { duration_ms: number; progress?: { position_ms: number; chapter_idx: number } | null },
  live?: { position: number; chapter?: { idx: number } }
) {
  const position = live?.position ?? book.progress?.position_ms ?? 0;
  return {
    position,
    number: (live?.chapter?.idx ?? book.progress?.chapter_idx ?? 0) + 1,
    remaining: Math.max(0, book.duration_ms - position)
  };
}

/** Keep the seven positions fixed and plot through the local day of the statistics clock. */
export function weekLine(days: number[], dayIndex: number, width = 320, height = 90) {
  const values = days.slice(0, dayIndex + 1);
  const max = Math.max(1, ...values);
  const dots = values.map((v, i) => ({
    x: (i * width) / 6,
    y: height - 8 - ((height - 20) * v) / max
  }));
  const line = dots.map(({ x, y }) => x + ',' + y).join(' ');
  const end = dots[dayIndex];
  return { dots, end, line, area: `M0,${height} L${line} L${end.x},${height} Z` };
}

type GenreCount = { name: string; plays: number };

/** Apportion the remaining percentage points by largest remainder, keeping rank order. */
export function genreSlices(genres: GenreCount[], plays: number) {
  if (!plays) return [];
  const sum = (rows: GenreCount[]) => rows.reduce((total, row) => total + row.plays, 0);
  const top = genres.slice(0, 5);
  const rows: { name: string | null; plays: number }[] =
    sum(top) < plays
      ? [...top.slice(0, 4), { name: null, plays: plays - sum(top.slice(0, 4)) }]
      : top;
  const slices = rows.map(({ name, plays: count }) => ({
    name,
    percent: Math.floor((count * 100) / plays)
  }));
  const left = 100 - slices.reduce((total, s) => total + s.percent, 0);
  const ranked = rows
    .map((row, i) => ({ i, remainder: (row.plays * 100) % plays }))
    .sort((a, b) => b.remainder - a.remainder);
  for (const { i } of ranked.slice(0, left)) slices[i].percent++;
  return slices;
}

/** Reserve the last slot for creation and leave the featured mix at the top of the page. */
export function playlistShelf<P, M>({
  playlists,
  mixes,
  canCreate
}: {
  playlists: P[];
  mixes: M[];
  canCreate: boolean;
}) {
  const [first, ...rest] = playlists;
  const createLarge = !first && canCreate;
  const createLast = !!first && canCreate;
  const slots = createLast ? 5 : 6;
  const others = rest.slice(0, slots);
  return {
    first,
    createLarge,
    others,
    mixes: mixes.slice(1, 1 + slots - others.length),
    createLast
  };
}

/** Keep the order supplied by each status query. A book may change status between requests. */
export function shelfBooks<T extends { id: number }>(current: T[], fresh: T[], finished: T[]): T[] {
  const books = [...current, ...fresh, ...finished];
  return books.filter((b, i) => books.findIndex((item) => item.id === b.id) === i).slice(0, 7);
}
