import { getLocale } from '../paraglide/runtime';
import { formatDuration } from '../i18n/format';
import type { MenuItem } from '../components/menu';
import { m } from '../paraglide/messages';

type Head = {
  mine: boolean;
  owner: string;
  kind?: string;
  track_count: number;
  duration_ms: number;
};

/**
 * The line under the name of a playlist: "Creata da te · 12 brani · 48 min", "di Marco · …"; a smart
 * one ends with "Si aggiorna da sola".
 */
export function headMeta(playlist: Head): string {
  return [
    playlist.mine ? m.playlist_by_you() : m.playlist_by({ owner: playlist.owner }),
    m.tracks_count({ count: playlist.track_count }),
    formatDuration(playlist.duration_ms / 1000),
    ...(playlist.kind === 'smart' ? [m.playlist_updates_itself()] : [])
  ].join(' · ');
}

/** The day a track joined the playlist: "6 dic 2026". */
export function addedOn(seconds: number, locale = getLocale()): string {
  const format = { day: 'numeric', month: 'short', year: 'numeric' } as const;
  return new Intl.DateTimeFormat(locale, format).format(new Date(seconds * 1000));
}

type Keys = Pick<KeyboardEvent, 'key' | 'altKey' | 'ctrlKey' | 'metaKey' | 'shiftKey'>;

/**
 * Where Alt+ArrowUp and Alt+ArrowDown move the row at `index` of `length`; undefined for any
 * other key or past the ends.
 */
export function keyMove(event: Keys, index: number, length: number): number | undefined {
  if (!event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return undefined;
  const to =
    event.key === 'ArrowUp' ? index - 1 : event.key === 'ArrowDown' ? index + 1 : undefined;
  return to !== undefined && to >= 0 && to < length ? to : undefined;
}

/** The tracks of `entries` still in the library, in order: only those play. */
export const tracksIn = <T>(entries: { track?: T | null }[]): T[] =>
  entries.flatMap((e) => (e.track ? [e.track] : []));

/** The queue skips missing rows and keeps repeated tracks in their original positions. */
export function queueIndex(entries: { track?: unknown }[], index: number): number | undefined {
  if (!entries[index]?.track) return undefined;
  let start = 0;
  for (let i = 0; i < index; i++) if (entries[i].track) start++;
  return start;
}

/** A copy of `list` with the item at `from` moved to `to`. */
export function moved<T>(list: T[], from: number, to: number): T[] {
  const copy = list.slice();
  const [item] = copy.splice(from, 1);
  copy.splice(to, 0, item);
  return copy;
}

/**
 * The menu of the row at `i` of `length` in a manual playlist of the user: "Sposta in cima", "Sposta
 * su", "Sposta giù" and "Togli dalla playlist".
 */
export function rowMenu(
  i: number,
  length: number,
  move: (from: number, to: number) => void,
  remove: (i: number) => void
): MenuItem[] {
  return [
    {
      label: m.playlist_move_top(),
      icon: 'chevron-up',
      disabled: i === 0,
      onSelect: () => move(i, 0)
    },
    {
      label: m.playlist_move_up(),
      icon: 'chevron-up',
      disabled: i === 0,
      onSelect: () => move(i, i - 1)
    },
    {
      label: m.playlist_move_down(),
      icon: 'chevron-down',
      disabled: i === length - 1,
      onSelect: () => move(i, i + 1)
    },
    { separator: true },
    { label: m.playlist_remove(), icon: 'close', onSelect: () => remove(i) }
  ];
}
