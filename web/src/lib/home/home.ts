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

/** The share of the heat map a cell takes, 0 (no play) to 4 (the most), against the busiest hour. */
export function heatLevel(plays: number, max: number): number {
  return plays > 0 && max > 0 ? Math.max(1, Math.ceil((plays / max) * 4)) : 0;
}

/** The names of the weekdays, Monday first: `narrow` for the rows of the map, `long` for the text. */
export function weekdays(style: 'narrow' | 'long', locale: Locale = getLocale()): string[] {
  const format = new Intl.DateTimeFormat(locale, { weekday: style });
  // 1 January 2024 was a Monday.
  return Array.from({ length: 7 }, (_, i) => format.format(new Date(2024, 0, 1 + i)));
}

/**
 * The text alternative of the heat map: for each day from Monday, its plays and the hour with the
 * most of them (the earliest on a tie), or null without plays.
 */
export function dayTotals(heatmap: number[][]): { plays: number; hour: number | null }[] {
  return heatmap.map((hours) => {
    const plays = hours.reduce((sum, n) => sum + n, 0);
    const top = Math.max(...hours);
    return { plays, hour: plays ? hours.indexOf(top) : null };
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
