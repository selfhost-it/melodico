import type { AudiobookDetail } from './types';

export function fakeBook(single = true): AudiobookDetail {
  return {
    import: null,
    book: {
      id: 3,
      title: 'Book',
      authors: [],
      author_ids: [],
      narrators: [],
      series: null,
      series_index: null,
      year: null,
      genre: null,
      description: null,
      cover_hash: null,
      favorite: false,
      rating: null,
      dominant_color: null,
      ambient_color: null,
      format_summary: null,
      kind: single ? 'm4b' : 'files',
      added_at: 1,
      duration_ms: 20000,
      chapter_count: 2,
      status: 'in_progress',
      progress: {
        position_ms: 12345,
        chapter_idx: 1,
        started_at: 1,
        updated_at: 1,
        finished: false
      }
    },
    folder: '',
    files: [],
    chapters: [0, 1].map((idx) => ({
      idx,
      title: String(idx),
      file_id: single ? 4 : 4 + idx,
      start_ms: idx * 10000,
      end_ms: (idx + 1) * 10000,
      file_offset_ms: single ? idx * 10000 : 0
    }))
  };
}
