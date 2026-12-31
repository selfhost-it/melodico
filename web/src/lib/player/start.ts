import { ApiError } from '../api';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { markPlayed } from '../playlists/queries';
import { appRadio } from '../radio/listen.svelte';
import { appPlayer } from './app';
import type { Player } from './player.svelte';
import type { QueueTrack } from './queue.svelte';
import { tracksOf, type Playable } from './sources';

/** What the server gives; undefined when it does not, and a toast says so with `message`. */
export async function given<T>(
  answer: T | Promise<T>,
  message: string = m.error_generic(),
  signal?: AbortSignal
): Promise<T | undefined> {
  try {
    return await answer;
  } catch (e) {
    // The API client has already said why it refused a 403.
    if (!signal?.aborted && !(e instanceof ApiError && e.status === 403)) toast(message);
  }
}

/**
 * "Riproduci", or another `start`: `tracks` replace the queue, unless the user started something, paused
 * the music or pressed again before the server gave them. A toast says when it does not give them (undefined:
 * the caller has said so). Call it from a gesture of the user; false when nothing plays.
 */
export async function startTracks(
  tracks: QueueTrack[] | Promise<QueueTrack[] | undefined>,
  start: (player: Player, tracks: QueueTrack[]) => boolean = (player, list) => player.play(list)
): Promise<boolean> {
  const player = appPlayer();
  const turn = ++player.turns;
  appRadio().cancelSelection();
  const list = await given(tracks);
  // After a sign-out the app has another player, for the next user.
  return !!list && player === appPlayer() && player.turns === turn && start(player, list);
}

/** "Riproduci" of an item of the library. Call it from a gesture of the user. */
export async function playItem(item: Playable): Promise<void> {
  if ((await startTracks(tracksOf(item))) && item.kind === 'playlist') void markPlayed(item.id);
}
