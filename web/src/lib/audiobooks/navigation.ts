import { defaultSkips } from './book-prefs';
import type { AudiobookDetail } from './types';

export function chapterAt(detail: AudiobookDetail, position: number) {
  return detail.chapters.findLast((c) => c.start_ms <= position) ?? detail.chapters[0];
}

/** The same point in its file, which stays right when a scan changes the files before it. */
export function pointInFile(detail: AudiobookDetail, position: number) {
  const chapter = chapterAt(detail, position);
  return (
    chapter && {
      id: chapter.file_id,
      position_ms: position - chapter.start_ms + chapter.file_offset_ms
    }
  );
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
