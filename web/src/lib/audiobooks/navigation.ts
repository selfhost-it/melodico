import { defaultSkips } from './book-prefs';
import type { AudiobookDetail } from './types';

export function chapterAt(detail: AudiobookDetail, position: number) {
  return detail.chapters.findLast((c) => c.start_ms <= position) ?? detail.chapters[0];
}

export type BookMove = 'back' | 'forward' | 'previous' | 'next';

export function destination(
  detail: AudiobookDetail,
  position: number,
  move: BookMove,
  skips = defaultSkips
) {
  const chapter = chapterAt(detail, position);
  switch (move) {
    case 'back':
      return Math.max(0, position - skips.back * 1000);
    case 'forward':
      return Math.min(detail.book.duration_ms, position + skips.forward * 1000);
    case 'previous':
      return detail.chapters[chapter.idx - 1]?.start_ms ?? 0;
    case 'next':
      return detail.chapters[chapter.idx + 1]?.start_ms;
  }
}
