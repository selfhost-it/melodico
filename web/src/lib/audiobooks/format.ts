import { formatClock, formatDuration, numberFormat } from '../i18n/format';
import { m } from '../paraglide/messages';
import { getLocale, type Locale } from '../paraglide/runtime';
import type { Audiobook } from './types';

export const clock = (ms: number) => formatClock(ms / 1000);
export const duration = (ms: number) => formatDuration(ms / 1000);
/** Only time left changes with playback speed. Seek positions and durations stay in book time. */
function atSpeed(time: string, speed: number, locale: Locale) {
  return speed === 1
    ? time
    : m.book_at_speed({ time, speed: numberFormat(locale, {}).format(speed) }, { locale });
}

export function remaining(ms: number, speed: number, locale = getLocale()) {
  const time = formatDuration(ms / speed / 1000, locale);
  return atSpeed(m.book_left({ time }, { locale }), speed, locale);
}

export function countdown(ms: number, speed: number, locale = getLocale()) {
  return atSpeed('−' + formatClock(Math.ceil(ms / speed / 1000)), speed, locale);
}

export const cover = (book: Audiobook, size = 512) =>
  book.cover_hash
    ? `/api/audiobooks/${book.id}/cover?size=${size}&v=${encodeURIComponent(book.cover_hash)}`
    : undefined;
export const percent = (book: Audiobook, position = book.progress?.position_ms ?? 0) =>
  Math.min(100, Math.round((100 * position) / (book.duration_ms || 1)));
export const series = (book: Audiobook) =>
  [book.series, book.series_index].filter((v) => v != null).join(' · ');
export const count = (book: Audiobook) =>
  book.chapter_count === 1 ? m.book_one() : m.book_count({ count: book.chapter_count });
export const action = (status: Audiobook['status']) =>
  status === 'finished'
    ? m.book_again()
    : status === 'in_progress'
      ? m.book_resume()
      : m.book_start();

export function byline(book: Audiobook) {
  return [
    book.authors.length ? m.book_by({ name: book.authors.join(', ') }) : '',
    book.narrators.length ? m.book_narrated({ name: book.narrators.join(', ') }) : ''
  ]
    .filter(Boolean)
    .join(' · ');
}
