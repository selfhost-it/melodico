import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import type { components } from '../api/schema';
import { submenu, type MenuHeader, type MenuItem } from '../components/menu';
import { toast } from '../components/toast.svelte';
import { searchable } from '../deezer/deezer';
import { searchMetadata } from '../deezer/panel';
import { m } from '../paraglide/messages';
import PlaylistChoices from '../playlists/PlaylistChoices.svelte';
import { appPlayer } from '../player/app';
import type { QueueTrack } from '../player/queue.svelte';
import { artistRadio, tracksOf } from '../player/sources';
import { given, startTracks } from '../player/start';
import { download } from './download';
import { headerOf, menuOf, type Can, type Run, type Target } from './menus';
import { setDisabled, shown } from './userdata.svelte';

export type { Target } from './menus';
type Me = components['schemas']['Me'];
/** The `features` of the server info: Deezer on or off. */
type Features = { deezer: boolean } | null | undefined;

/**
 * What `me` may do; nothing while it loads. A listener never votes, adds favorites or disables tracks.
 * Without `features`, no search of metadata.
 */
export function can(me: Me | undefined, features?: Features): Can {
  return {
    contribute: !!me && me.role !== 'listener',
    download: !!me?.permissions.includes('download_originals'),
    metadata: searchable(me, features)
  };
}

/** A track as the user sees it now: disabled or not with the change not yet confirmed. */
function current(target: Target): Target {
  if (target.kind !== 'track') return target;
  const { track } = target;
  return {
    kind: 'track',
    track: { ...track, disabled: shown('track', track.id, 'disabled', track.disabled) }
  };
}

/** The tracks of `target` and the name the toast gives them (a track names itself). */
async function tracksFor(
  target: Target,
  signal?: AbortSignal
): Promise<[QueueTrack[], string | undefined]> {
  if (target.kind === 'track') return [[target.track], undefined];
  const tracks = await tracksOf({ kind: target.kind, id: target.id, target: target.id }, signal);
  return [tracks, target.kind === 'album' ? target.title : target.name];
}

/** What "Riproduci" and "Casuale" play for `target`. */
const listOf = async (target: Target) => (await tracksFor(current(target)))[0];

/** "Riproduci": the tracks of `target` replace the queue, in order. Call it from a gesture of the user. */
export async function play(target: Target): Promise<void> {
  await startTracks(listOf(target));
}

/**
 * "Casuale": as "Riproduci" (`startTracks`), with `tracks` shuffled. A toast also says when none can play.
 * Call it from a gesture of the user; false when nothing plays.
 */
export function shuffleTracks(tracks: QueueTrack[] | Promise<QueueTrack[]>): Promise<boolean> {
  return startTracks(tracks, (player, list) => player.shuffle(list));
}

/** "Casuale" of `target`. Call it from a gesture of the user. */
export async function shuffle(target: Target): Promise<void> {
  await shuffleTracks(listOf(target));
}

/** "Radio dell’artista": the artist radio of today replaces the queue. Call it from a gesture of the user. */
export async function playRadio(artist: number): Promise<void> {
  await startTracks(artistRadio(artist), (player, tracks) => {
    if (!tracks.length) toast(m.artist_radio_empty());
    return player.play(tracks);
  });
}

/** Puts the tracks of `target` in the queue; a toast says when the server does not give them. */
async function enqueue(target: Target, place: 'playNext' | 'add'): Promise<void> {
  const player = appPlayer();
  const { signal } = player.queueReads;
  const tracks = await given(tracksFor(target, signal), undefined, signal);
  if (tracks && !signal.aborted && player === appPlayer()) player[place](...tracks);
}

const run: Run = {
  playNext: (target) => void enqueue(target, 'playNext'),
  add: (target) => void enqueue(target, 'add'),
  goToAlbum: (id) => void goto(resolve('/(app)/albums/[id]', { id: String(id) })),
  goToArtist: (id) => void goto(resolve('/(app)/artists/[id]', { id: String(id) })),
  download,
  setDisabled: (track, disabled) => void setDisabled(track.id, track.title, disabled),
  playlists: (target) => submenu(PlaylistChoices, { target }),
  searchMetadata
};

/**
 * The menu of `target` for `me`, with its head and its name ("Azioni per …"): spread it into a
 * ContextMenu and into the "Altre azioni" DropdownMenu. `features`, the server info's, adds "Cerca
 * metadati" to an album.
 */
export function menu(
  target: Target,
  me: Me | undefined,
  features?: Features
): { items: MenuItem[]; header: MenuHeader; menuLabel: string } {
  const header = headerOf(target);
  return {
    items: menuOf(current(target), can(me, features), run),
    header,
    menuLabel: m.action_menu({ title: header.title })
  };
}
