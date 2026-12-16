import type { components } from '../api/schema';
import type { MenuHeader, MenuItem, Submenu } from '../components/menu';
import { formatClock } from '../i18n/format';
import { m } from '../paraglide/messages';

type Track = components['schemas']['Track'];

/** What the actions act on: a track as the API gives it, an album, an artist. */
export type Target =
  | { kind: 'track'; track: Track }
  | {
      kind: 'album';
      id: number;
      title: string;
      artist_id?: number | null;
      /** The hash of the cover when known: null for an album without one, which shows the placeholder. */
      cover_hash?: string | null;
    }
  | { kind: 'artist'; id: number; name: string };

/**
 * What the user may do beyond listening: a listener never changes anything (docs/permissions.md).
 * `metadata`: search Deezer for the metadata of an album (Deezer on, "Modificare i metadati").
 */
export type Can = { contribute: boolean; download: boolean; metadata: boolean };

/** What the entries do: lib/actions/actions.ts. */
export type Run = {
  playNext: (target: Target) => void;
  add: (target: Target) => void;
  goToAlbum: (id: number) => void;
  goToArtist: (id: number) => void;
  download: (kind: 'track' | 'album', id: number) => void;
  setDisabled: (track: Track, disabled: boolean) => void;
  /** The playlists of the user, to add a track or an album to (lib/playlists/PlaylistChoices.svelte). */
  playlists: (target: Target) => Submenu;
  /** "Cerca metadati": the panel "Metadati da Deezer" of the album (lib/deezer/panel.ts). */
  searchMetadata: (albumId: number) => void;
};

const albumCover = (id: number, hash?: string) =>
  `/api/images/album/${id}?size=64${hash ? `&v=${hash}` : ''}`;

/** What the menu of `target` acts on, at its top (the Tracks page: title, then "artist · duration"). */
export function headerOf(target: Target): MenuHeader {
  if (target.kind === 'artist') return { title: target.name };
  if (target.kind === 'album') {
    const { title, id, cover_hash } = target;
    // Without a cover, the placeholder alone: asking for the picture would be a 404.
    return { title, cover: cover_hash === null ? null : albumCover(id, cover_hash) };
  }
  const { track } = target;
  const artists = track.artists.map((a) => a.name).join(', ');
  const duration = formatClock(track.duration_ms / 1000);
  return {
    title: track.title,
    subtitle: artists ? `${artists} · ${duration}` : duration,
    cover: track.cover_hash ? albumCover(track.album_id, track.cover_hash) : null
  };
}

/**
 * The entries of the menu of `target`, the same in every page ("Altre azioni"): queue,
 * with "Aggiungi a playlist" for a track or an album, then where to go, the download and "Cerca
 * metadati" for an album, then "Disattiva".
 */
export function menuOf(target: Target, can: Can, run: Run): MenuItem[] {
  const off = target.kind === 'track' && target.track.disabled;
  const queue: MenuItem[] = [
    {
      label: m.action_play_next(),
      icon: 'play-next',
      disabled: off,
      onSelect: () => run.playNext(target)
    },
    {
      label: m.action_add_to_queue(),
      icon: 'queue-add',
      disabled: off,
      onSelect: () => run.add(target)
    }
  ];
  if (can.contribute && target.kind !== 'artist') {
    queue.push({
      label: m.action_add_to_playlist(),
      // An album goes in whole, at the end of the playlist.
      hint: target.kind === 'album' ? m.action_add_album_hint() : m.action_add_to_playlist_hint(),
      icon: 'playlist-add',
      submenu: run.playlists(target)
    });
  }
  const go: MenuItem[] = [];
  const toAlbum = (id: number) =>
    go.push({ label: m.action_go_to_album(), icon: 'album', onSelect: () => run.goToAlbum(id) });
  const toArtist = (id: number | null | undefined) => {
    if (id != null) {
      go.push({ label: m.action_go_to_artist(), icon: 'user', onSelect: () => run.goToArtist(id) });
    }
  };
  const download = (kind: 'track' | 'album', id: number) => {
    if (can.download) {
      go.push({
        label: m.action_download(),
        icon: 'download',
        onSelect: () => run.download(kind, id)
      });
    }
  };
  const toggle: MenuItem[] = [];
  if (target.kind === 'track') {
    const { track } = target;
    toAlbum(track.album_id);
    toArtist(track.artists[0]?.id);
    download('track', track.id);
    if (can.contribute) {
      toggle.push({
        label: off ? m.action_enable() : m.action_disable(),
        hint: off ? m.action_enable_hint() : m.action_disable_hint(),
        icon: off ? 'enable' : 'disable',
        onSelect: () => run.setDisabled(track, !off)
      });
    }
  } else if (target.kind === 'album') {
    toArtist(target.artist_id);
    download('album', target.id);
    if (can.metadata) {
      const { id } = target;
      go.push({
        label: m.deezer_search_open(),
        icon: 'search',
        onSelect: () => run.searchMetadata(id)
      });
    }
  }
  return [queue, go, toggle]
    .filter((group) => group.length)
    .flatMap((group, i) => (i ? [{ separator: true } as const, ...group] : group));
}
