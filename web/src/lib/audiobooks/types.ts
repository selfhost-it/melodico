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
  author_ids: number[];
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
  favorite: boolean;
  rating: number | null;
  dominant_color: string | null;
  ambient_color: string | null;
  status: 'not_started' | 'in_progress' | 'finished';
  progress: AudiobookProgress | null;
};
/** A point in one file of a book. */
export type AudiobookFilePosition = { id: number; position_ms: number };
export type AudiobookChapter = {
  idx: number;
  title: string;
  start_ms: number;
  end_ms: number;
  file_id: number;
  file_offset_ms: number;
};
export type AudiobookDetail = {
  import: {
    provider: string;
    work_id: string;
    work_title: string;
    edition_id: string | null;
    mode: string;
    use_cover: boolean;
    cover_imported: boolean;
    imported_at: number;
    fetched_at: number;
  } | null;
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
