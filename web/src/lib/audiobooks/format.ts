import { formatClock, formatDuration, numberFormat } from '../i18n/format';
import { m } from '../paraglide/messages';
import { getLocale, type Locale } from '../paraglide/runtime';
import type { Audiobook, AudiobookBookmark, AudiobookDetail } from './types';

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

type Playback = ReturnType<typeof import('./listen.svelte').stateOf>;

export function shortStatus(book: Audiobook, state: Pick<Playback, 'status' | 'position' | 'idx'>) {
  if (state.status === 'finished') return m.book_finished();
  if (state.status === 'not_started') return duration(book.duration_ms);
  return book.chapter_count === 1
    ? percent(book, state.position) + '%'
    : m.book_of({ n: state.idx + 1, count: book.chapter_count });
}

export function playLabel({ title }: Audiobook, state: Playback) {
  if (state.playing) return m.action_pause({ title });
  if (state.status === 'finished') return m.book_play_again({ title });
  if (state.status === 'in_progress') return m.book_play_resume({ title });
  return m.book_play_start({ title });
}

export const titleSize = (title: string) =>
  title.length <= 14 ? '13cqw' : title.length <= 22 ? '11.5cqw' : '10cqw';

export const heroTitleSize = (title: string) => (Array.from(title).length > 22 ? 56 : 72);

/** The files the listener had reached are missing: the place reads as the end of the book. */
export const placeMissing = (book: Audiobook, state: Pick<Playback, 'status' | 'position'>) =>
  state.status === 'in_progress' && state.position >= book.duration_ms;

export function primaryLabel(detail: AudiobookDetail, state: Playback) {
  const { book } = detail;
  if (state.playing) return m.player_pause();
  if (state.status !== 'in_progress' || book.chapter_count <= 1 || placeMissing(book, state))
    return action(state.status);
  const start = detail.chapters[state.idx]?.start_ms ?? 0;
  return m.book_resume_at({ n: state.idx + 1, time: clock(state.position - start) });
}

export function captions(book: Audiobook, state: Playback, speed: number) {
  const total = duration(book.duration_ms);
  if (state.status === 'finished') return [m.book_finished(), m.book_heard_total({ time: total })];
  if (state.status === 'not_started') return [[m.book_new(), count(book)].join(' · '), total];
  if (placeMissing(book, state)) return [m.book_place_missing()];
  const heard = m.book_heard({ percent: percent(book, state.position) });
  return [
    book.chapter_count > 1 ? heard + ' · ' + shortStatus(book, state) : heard,
    remaining(book.duration_ms - state.position, speed)
  ];
}

export function bookmarkTime(detail: AudiobookDetail, mark: AudiobookBookmark) {
  const start = detail.chapters[mark.chapter_idx]?.start_ms ?? 0;
  return { n: mark.chapter_idx + 1, time: clock(mark.position_ms - start) };
}
