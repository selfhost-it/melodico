import { play, type Target } from '../actions/actions';
import { appPlayer } from '../player/app';

/** Where an album or a track stands in the player: it plays, it is paused, or it is not the current one. */
export type Now = 'playing' | 'paused' | undefined;

/** The album of the current track of the player (queue tracks come from the API with `album_id`). */
export function currentAlbum(): number | undefined {
  const track = appPlayer().queue.current as { album_id?: number } | undefined;
  return track?.album_id;
}

/**
 * How the album or the track `id` stands in the player, where `current` is the current one. A queue
 * that has ended ('idle') or failed ('error') plays nothing: the album then plays again from its first
 * track, the track from its start.
 */
export function nowOf(id: number, current: number | undefined): Now {
  if (id !== current) return undefined;
  const player = appPlayer();
  if (player.playing) return 'playing';
  return player.engine.state === 'paused' ? 'paused' : undefined;
}

/** The play button of an album: pauses or resumes the album that plays, else plays it. */
export function toggle(target: Target & { kind: 'album' }, now: Now): void {
  const player = appPlayer();
  if (now === 'playing') player.pause();
  else if (now === 'paused') player.resume();
  else void play(target);
}
