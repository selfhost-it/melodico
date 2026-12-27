import { nowOf } from '../albums/now';
import type { components } from '../api/schema';
import { m } from '../paraglide/messages';
import { appPlayer } from '../player/app';
import type { QueueTrack } from '../player/queue.svelte';
import { shown } from './userdata.svelte';

type Track = Pick<components['schemas']['Track'], 'id' | 'title' | 'disabled'>;

/** The parts of a row with an action of their own, with the space around the stars and the buttons. */
const APART = 'a, button:not(.play), .stars, .rating, .actions';
/** What a press anywhere on the page closes: a menu, the list of a select, the full player. */
const OVERLAY =
  '[role="menu"]:not([data-state="closed"]), [role="listbox"][data-state="open"], #player-panel.in';

const isOff = (track: Track) => shown('track', track.id, 'disabled', track.disabled);
const now = (track: Track) => nowOf(track.id, appPlayer().queue.current?.id);
const overlayOpen = () => !!document.querySelector(OVERLAY);

/** Whether the last press on a row found an overlay open: the press closes it before the click comes. */
let closedOverlay = false;

/**
 * What the Play button on the row of `track` shows: its name and its icon, the pause on the track that
 * plays; `off` for a disabled track. The button has the class "play" and no handler: the row has it.
 */
export function playButton(track: Track) {
  const { title } = track;
  const off = isOff(track);
  const playing = now(track) === 'playing';
  return {
    off,
    icon: playing ? ('pause' as const) : ('play' as const),
    label: off
      ? m.tracks_play_disabled({ title })
      : playing
        ? m.action_pause({ title })
        : m.action_play({ title })
  };
}

/**
 * Plays `tracks` from the one at `index`, each disabled or not as its row shows it: a change the server has
 * not confirmed yet counts. False if none plays.
 */
export function playFrom(tracks: (QueueTrack & Track)[], index: number): boolean {
  const list = tracks.map((track) => ({ ...track, disabled: isOff(track) }));
  return appPlayer().play(list, index);
}

/**
 * The handlers of the row of `track`: a click anywhere on it, its Play button included, calls `start`,
 * which plays the list from there; on the track of the player it pauses or resumes. A click that closes
 * an overlay does no more than that. The row takes no focus and no role: from the keyboard, the Play
 * button does the same.
 */
export function playOnClick(track: Track | null | undefined, start: () => void) {
  return {
    onpointerdown() {
      closedOverlay = overlayOpen();
    },
    onclick(event: MouseEvent) {
      if (!track || isOff(track) || (event.target as Element).closest(APART)) return;
      // The second click of a double click would pause the track that the first one started. A click
      // from the keyboard has no press, and 0 as `detail`.
      if (event.detail > 1 || (event.detail && (closedOverlay || overlayOpen()))) return;
      const state = now(track);
      if (state === 'playing') appPlayer().pause();
      else if (state === 'paused') appPlayer().resume();
      else start();
    }
  };
}
