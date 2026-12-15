import type { components } from '../api/schema';
import { formatNumber } from '../i18n/format';
import { m } from '../paraglide/messages';

// The Folders page: the folders of the music folder as the disk has them
// (GET /api/folders, docs/library-api.md).

export type Folder = components['schemas']['Folder'];
export type Entry = components['schemas']['FolderEntry'];
export type FileTags = components['schemas']['FileTags'];

/** The names of the folder `path` of the API: none for the music folder. */
export function namesOf(path: string): string[] {
  return path ? path.split('/') : [];
}

/** The `[...path]` of the page of the folder `names`: each name encoded, `/` between them. */
export function routePath(names: string[]): string {
  return names.map(encodeURIComponent).join('/');
}

/** The breadcrumb: "Server", then each folder down to `names`. */
export function crumbsOf(names: string[]): { name: string; names: string[] }[] {
  return [
    { name: m.folders_root(), names: [] },
    ...names.map((name, i) => ({ name, names: names.slice(0, i + 1) }))
  ];
}

/** The extension of a file name in capitals: `FLAC`; none for `.hidden` or `README`. */
function extension(name: string): string {
  const dot = name.lastIndexOf('.');
  return dot > 0 ? name.slice(dot + 1).toUpperCase() : '';
}

/** The "Tipo" column: an album or a folder, else the format of the file. */
export function typeOf(entry: Entry): string {
  if (entry.kind === 'folder') {
    return entry.album_id ? m.folders_type_album() : m.folders_type_folder();
  }
  const format = extension(entry.name);
  if (entry.kind === 'audio') return m.folders_type_audio({ format });
  return format ? m.folders_type_file({ format }) : m.folders_type_other();
}

/** Whether a track of the library is in the folder or below it: "Riproduci" then shows. */
export function hasAudio(folder: Folder): boolean {
  // The size of a subfolder is that of its tracks.
  return folder.entries.some((e) => e.track_id != null || (e.kind === 'folder' && e.size > 0));
}

/** The sums of the entries of a folder: its subfolders, and the tracks of the library below it with
 * their bytes and seconds. */
export function totals(entries: Entry[]): {
  folders: number;
  tracks: number;
  size: number;
  seconds: number;
} {
  const counted = entries.filter((e) => e.tracks > 0);
  const sum = (of: (e: Entry) => number) => counted.reduce((n, e) => n + of(e), 0);
  return {
    folders: entries.filter((e) => e.kind === 'folder').length,
    tracks: sum((e) => e.tracks),
    // The size of a file that is no track of the library is not audio of the library.
    size: sum((e) => e.size),
    seconds: Math.round(sum((e) => e.duration_ms) / 1000)
  };
}

/** "3", or "3 di 11" when the total is known; '' without a number. */
function numbered(n?: number | null, total?: number | null): string {
  if (n == null) return '';
  return total ? m.folders_of({ n: formatNumber(n), total: formatNumber(total) }) : formatNumber(n);
}

/** The fields of the "Metadati" panel: a tag the file lacks is ''. */
export function tagFields(tags: FileTags): { label: string; value: string }[] {
  return [
    { label: m.tag_title(), value: tags.title ?? '' },
    { label: m.tag_artist(), value: tags.artists.join(', ') },
    { label: m.tag_album_artist(), value: tags.album_artists.join(', ') },
    { label: m.tag_album(), value: tags.album ?? '' },
    { label: m.tag_track(), value: numbered(tags.track, tags.track_total) },
    { label: m.tag_disc(), value: numbered(tags.disc, tags.disc_total) },
    { label: m.tag_year(), value: tags.year != null ? String(tags.year) : (tags.date ?? '') },
    { label: m.tag_genre(), value: tags.genres.join(', ') }
  ];
}
