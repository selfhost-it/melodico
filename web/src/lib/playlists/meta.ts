import { formatRelative } from '../i18n/format';
import { getLocale } from '../paraglide/runtime';
import { m } from '../paraglide/messages';

type Summary = { kind: string; track_count: number; updated_at: number };

/**
 * The line under a playlist in the list: "32 brani · aggiornata ieri"; a smart playlist changes by
 * itself, "32 brani · Si aggiorna da sola".
 */
export function playlistMeta(playlist: Summary, now = new Date()): string {
  const count = m.tracks_count({ count: playlist.track_count });
  const when =
    playlist.kind === 'smart'
      ? m.playlist_updates_itself()
      : m.playlist_updated({ when: formatRelative(new Date(playlist.updated_at * 1000), now) });
  return `${count} · ${when}`;
}

type Listed = { mine: boolean; kind: string };

/** The filters of the list: "Le mie" are the manual playlists of the user. */
export const playlistFilters = {
  all: () => true,
  mine: (p: Listed) => p.mine && p.kind === 'manual',
  smart: (p: Listed) => p.kind === 'smart',
  shared: (p: Listed) => !p.mine
} satisfies Record<string, (p: Listed) => boolean>;

export type PlaylistFilter = keyof typeof playlistFilters;

/** `base`, else "`base` 2", "`base` 3"…: the first name that `taken` does not hold. */
export function freeName(base: string, taken: string[]): string {
  const names = new Set(taken);
  let name = base;
  for (let n = 2; names.has(name); n++) name = `${base} ${n}`;
  return name;
}

type Picked = { artists: { name: string }[]; genres: { name: string }[] };

/**
 * The name a new playlist of `tracks` gets first: "Il meglio di Pittori" when they
 * share their only artist, "Jazz · selezione" their only genre, else "Selezione del 9 dicembre".
 */
export function suggestName(tracks: Picked[], now = new Date(), locale = getLocale()): string {
  const only = (names: string[][]) => {
    const all = new Set(names.flat());
    return all.size === 1 && names.every((n) => n.length) ? [...all][0] : undefined;
  };
  const artist = only(tracks.map((t) => t.artists.map((a) => a.name)));
  if (artist) return m.selection_name_artist({ artist });
  const genre = only(tracks.map((t) => t.genres.map((g) => g.name)));
  if (genre) return m.selection_name_genre({ genre });
  const date = new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'long' }).format(now);
  return m.selection_name_date({ date });
}
