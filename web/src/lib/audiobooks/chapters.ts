import { m } from '../paraglide/messages';
import { clock, count, duration } from './format';
import type { Audiobook, AudiobookChapter, AudiobookDetail } from './types';

export function isGeneric(title: string) {
  return /^(?:chapter|track|capitolo|traccia|cap\.?|ch\.?)?\s*0*\d+$/i.test(title.trim());
}

export function chapterTitle({ title, idx }: AudiobookChapter) {
  return isGeneric(title) ? m.book_chapter_n({ n: idx + 1 }) : title;
}

export function allGeneric(chapters: AudiobookChapter[]) {
  return chapters.every((ch) => isGeneric(ch.title));
}

export function chapterSummary({ book, chapters }: AudiobookDetail) {
  const parts = [count(book), duration(book.duration_ms)];
  if (chapters.length > 1 && allGeneric(chapters)) parts.push(m.book_no_titles());
  return parts.join(' · ');
}

export function window(
  count: number,
  current: number,
  status: Audiobook['status'],
  expanded: boolean
) {
  const start = !expanded && status === 'in_progress' ? Math.max(0, current - 2) : 0;
  return { start, end: expanded ? count : Math.min(count, start + 12) };
}

export function chapterLabel(
  ch: AudiobookChapter,
  current: boolean,
  done: boolean,
  position: number,
  playing: boolean
) {
  const n = ch.idx + 1;
  const title = isGeneric(ch.title) ? '' : m.book_chapter_title({ title: ch.title });
  if (current) {
    if (playing) return m.book_chapter_pause({ n, title });
    return m.book_chapter_resume({ n, title, time: clock(position - ch.start_ms) });
  }
  return done ? m.book_chapter_replay({ n, title }) : m.book_chapter_play({ n, title });
}
