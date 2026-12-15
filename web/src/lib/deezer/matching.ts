import type { components } from '../api/schema';
import { m } from '../paraglide/messages';

/** Step 3: the files of the album with the track of Deezer each one matches. */
export type Matching = components['schemas']['DeezerMatching'];
export type FileMatch = components['schemas']['DeezerFileMatch'];
export type DeezerTrack = components['schemas']['DeezerAlbumTrack'];
/** How a file got its track: a method of the server, or "Scelto da te". */
export type Method = components['schemas']['DeezerMatchMethod'] | 'manual';
/** A choice of the user for a file: a track of Deezer, or none ("Non importare il titolo"). */
export type Choice = { track: number | null; method: 'manual' | 'none' };
/** The choices of the user, by the id of the track of the library. */
export type Choices = Record<number, Choice>;
/** A row of the table "Tuo file | Brano di Deezer | Come". */
export type Row = { file: FileMatch; track: DeezerTrack | undefined; method: Method };

/** The rows: the match of the server, or the choice of the user where there is one. */
export function rowsOf(matching: Matching, choices: Choices): Row[] {
  const byId = new Map(matching.tracks.map((t) => [t.id, t]));
  return matching.files.map((file) => {
    const choice = choices[file.track_id];
    const id = choice ? choice.track : file.deezer_track_id;
    return {
      file,
      track: id == null ? undefined : byId.get(id),
      method: choice ? choice.method : file.method
    };
  });
}

/**
 * The choices after the user gives `track` (null: none) to `file`: a track of Deezer goes to one file
 * at most, so a file that had it loses it.
 */
export function choose(
  matching: Matching,
  choices: Choices,
  file: number,
  track: number | null
): Choices {
  const next: Choices = { ...choices, [file]: { track, method: 'manual' } };
  if (track === null) return next;
  for (const row of rowsOf(matching, choices)) {
    if (row.file.track_id !== file && row.track?.id === track) {
      next[row.file.track_id] = { track: null, method: 'none' };
    }
  }
  return next;
}

/** What the import gets: the Deezer track of each file, null for none. */
export type Mapped = components['schemas']['DeezerMapped'];

/** The mapping that the import sends: each file with the track of its row. */
export function mappingOf(rows: Row[]): Mapped[] {
  return rows.map((r) => ({ track_id: r.file.track_id, deezer_track_id: r.track?.id ?? null }));
}

/** Whether the user should check the match of a row: "da controllare". */
export function toCheck(row: Row): boolean {
  return !!row.track && (row.method === 'duration_twin' || row.method === 'duration_near');
}

/** The files matched, those to check and those without a track. */
export function summaryOf(rows: Row[]): { matched: number; check: number; none: number } {
  const check = rows.filter(toCheck).length;
  const none = rows.filter((r) => !r.track).length;
  return { matched: rows.length - check - none, check, none };
}

/**
 * Whether every file has the track of its title and every track a file: then step 2
 * can import at once.
 */
export function allTitlesMatch(matching: Matching, rows: Row[]): boolean {
  return (
    rows.length > 0 &&
    rows.length === matching.tracks.length &&
    rows.every((r) => !!r.track && r.method === 'same_title')
  );
}

/**
 * The row "Brani" of step 2: "Tutti e 11 i titoli coincidono", or "11 file
 * e 14 brani su Deezer: 9 abbinati da soli, 2 da controllare".
 */
export function tracksLine(matching: Matching, rows: Row[]): string {
  if (allTitlesMatch(matching, rows)) return m.deezer_titles_same({ count: rows.length });
  const { matched, check, none } = summaryOf(rows);
  const parts = [
    m.deezer_matched_alone({ count: matched }),
    check ? m.deezer_match_check({ count: check }) : '',
    none ? m.deezer_match_none({ count: none }) : ''
  ];
  return m.deezer_tracks_line({
    files: m.deezer_files({ count: rows.length }),
    tracks: m.deezer_tracks({ count: matching.tracks.length }),
    parts: parts.filter((part) => !!part).join(', ')
  });
}

/** The tracks of Deezer that no file has: they are not added to the library. */
export function extrasOf(matching: Matching, rows: Row[]): DeezerTrack[] {
  const used = new Set(rows.map((r) => r.track?.id));
  return matching.tracks.filter((t) => !used.has(t.id));
}

/** How long a track of Deezer is against the file: "stessa durata", "+3 s" or "−3 s". */
export function deltaOf(file: number, track: number): string {
  if (file === track) return m.deezer_delta_same();
  return `${track > file ? '+' : '−'}${Math.abs(track - file)} s`;
}

/** The label of a method. */
export function methodLabel(method: Method): string {
  return {
    same_title: m.deezer_method_same_title,
    file_name: m.deezer_method_file_name,
    same_duration: m.deezer_method_same_duration,
    duration_twin: m.deezer_method_duration_twin,
    duration_near: m.deezer_method_duration_near,
    manual: m.deezer_method_manual,
    none: m.deezer_method_none
  }[method]();
}
