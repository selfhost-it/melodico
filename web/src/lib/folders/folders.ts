import type { components } from '../api/schema';
import { formatNumber } from '../i18n/format';
import { settingsHref, type LibraryRoot } from '../settings/tabs';
import type { ServerAdminInfo } from '../settings/settings';
import { m } from '../paraglide/messages';

export type Root = { id: LibraryRoot; name: string; path: string };
export type BookEntry = components['schemas']['AudiobookEntry'];

export function rootsOf(server: ServerAdminInfo): Root[] {
  const roots: Root[] = [];
  for (const id of ['music', 'audiobooks'] as const) {
    const path = server[`${id}_dir`]?.path;
    if (path) roots.push({ id, path, name: path.split('/').filter(Boolean).at(-1) ?? path });
  }
  return roots;
}

export type Folder = components['schemas']['Folder'];
export type Entry = components['schemas']['FolderEntry'];
export type FileTags = components['schemas']['FileTags'];

/** The names of the folder `path` of the API: none for the music folder. */
export function namesOf(path: string): string[] {
  return path ? path.split('/') : [];
}

/** Encode each name once. Never let a malformed old URL normalize outside Library. */
export function folderHref(root: LibraryRoot | null, names: string[] = []): string {
  if (!root) return settingsHref('library');
  const path = names.some((name) => name === '.' || name === '..')
    ? '.invalid'
    : names.map(encodeURIComponent).join('/');
  return settingsHref('library', path ? `${root}/${path}` : root);
}

export function crumbsOf(root: Root | undefined, names: string[]) {
  const home = { name: m.nav_folders(), href: folderHref(null) };
  if (!root) return [home];
  return [
    home,
    { name: root.name, href: folderHref(root.id) },
    ...names.map((name, i) => ({ name, href: folderHref(root.id, names.slice(0, i + 1)) }))
  ];
}

/** The extension of a file name in capitals: `FLAC`; none for `.hidden` or `README`. */
function extension(name: string): string {
  const dot = name.lastIndexOf('.');
  return dot > 0 ? name.slice(dot + 1).toUpperCase() : '';
}

/** The "Tipo" column: an album or a folder, else the format of the file. */
export function typeOf(entry: Entry | BookEntry): string {
  if (entry.kind === 'folder') {
    return 'album_id' in entry && entry.album_id ? m.folders_type_album() : m.folders_type_folder();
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
