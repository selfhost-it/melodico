export type AudiobookProgress = {
  position_ms: number;
  chapter_idx: number;
  started_at: number;
  updated_at: number;
  finished: boolean;
};
export type Audiobook = {
  id: number;
  title: string;
  authors: string[];
  narrators: string[];
  series: string | null;
  series_index: number | null;
  year: number | null;
  genre: string | null;
  description: string | null;
  cover_hash: string | null;
  format_summary: string | null;
  kind: 'm4b' | 'files';
  added_at: number;
  duration_ms: number;
  chapter_count: number;
  status: 'not_started' | 'in_progress' | 'finished';
  progress: AudiobookProgress | null;
};
export type AudiobookChapter = {
  idx: number;
  title: string;
  start_ms: number;
  end_ms: number;
  file_id: number;
  file_offset_ms: number;
};
export type AudiobookDetail = {
  book: Audiobook;
  folder: string;
  files: { id: number; ord: number; name: string; duration_ms: number }[];
  chapters: AudiobookChapter[];
};

export type AudiobookBookmark = {
  id: number;
  position_ms: number;
  chapter_idx: number;
  note: string | null;
  created_at: number;
};
export type RecentBookmark = AudiobookBookmark & { book_id: number; book_title: string };
