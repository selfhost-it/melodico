import { appBook } from '../audiobooks/player.svelte';
import { appRadio, type Radio } from '../radio/listen.svelte';
import type { Player } from './player.svelte';

/** The keyboard shortcuts of the player; `help` opens the "Scorciatoie" dialog. */
export type Shortcut =
  | 'lyrics'
  | 'toggle'
  | 'back'
  | 'forward'
  | 'previous'
  | 'next'
  | 'louder'
  | 'quieter'
  | 'mute'
  | 'help';

/** How far ←/→ move, in seconds, and ↑/↓ change the volume. */
export const SEEK_STEP = 5;
export const VOLUME_STEP = 0.1;

type Key = Pick<
  KeyboardEvent,
  'key' | 'shiftKey' | 'ctrlKey' | 'metaKey' | 'altKey' | 'defaultPrevented' | 'target'
>;

// Fields where a key types text: the shortcuts stay off there.
const textInput =
  /^(text|search|email|password|url|tel|number|date|time|datetime-local|month|week)$/;
// Controls that Space presses or moves: Space plays only elsewhere (the page, a list after a skip link).
const control =
  'button, a[href], input, select, textarea, summary, [role], [tabindex]:not([tabindex="-1"])';

function inText(target: HTMLElement): boolean {
  if (target.isContentEditable || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT')
    return true;
  return target.tagName === 'INPUT' && textInput.test((target as HTMLInputElement).type);
}

/**
 * The shortcut of a key press, if any: none in a text field, with Ctrl, Cmd or Alt, or when the
 * focused control used the key itself (a slider moves with the arrows, a list with Space).
 */
export function shortcutOf(event: Key): Shortcut | undefined {
  if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return;
  // The element with the focus; the document or the window when there is none.
  const target = event.target as HTMLElement | null;
  if (target?.tagName && inText(target)) return;
  switch (event.key) {
    case ' ':
      return target?.matches?.(control) ? undefined : 'toggle';
    case 'ArrowLeft':
      return event.shiftKey ? 'previous' : 'back';
    case 'ArrowRight':
      return event.shiftKey ? 'next' : 'forward';
    case 'ArrowUp':
      return 'louder';
    case 'ArrowDown':
      return 'quieter';
    case 'm':
    case 'M':
      return 'mute';
    case 't':
    case 'T':
      return 'lyrics';
    case '?':
      return 'help';
  }
}

/**
 * Does `shortcut` on `player`, or on the station `radio` shows (no seek, previous and next
 * go round the starting list); `help` is the caller's. False when there is nothing to do.
 */
export function run(
  shortcut: Exclude<Shortcut, 'lyrics'>,
  player: Player,
  radio: Radio = appRadio(),
  book = appBook()
): boolean {
  const engine = player.engine;
  if (book.detail) {
    if (shortcut === 'toggle') {
      book.toggle();
      return true;
    }
    if (
      shortcut === 'back' ||
      shortcut === 'forward' ||
      shortcut === 'previous' ||
      shortcut === 'next'
    ) {
      book.move(shortcut);
      return true;
    }
  }
  const station = book.detail ? null : radio.live(!!engine.track);
  if (shortcut === 'help' || !(book.detail || engine.track || station)) return false;
  const volume = (step: number) => engine.setVolume(Math.round((engine.volume + step) * 100) / 100);
  if (station) {
    if (shortcut === 'back' || shortcut === 'forward') return false;
    const onAir = {
      toggle: () => radio.toggle(station),
      previous: () => radio.step(-1),
      next: () => radio.step(1)
    };
    if (shortcut in onAir) {
      void onAir[shortcut as keyof typeof onAir]();
      return true;
    }
  }
  ({
    toggle: () => player.toggle(),
    back: () => player.seek(engine.position - SEEK_STEP),
    forward: () => player.seek(engine.position + SEEK_STEP),
    previous: () => player.previous(),
    next: () => player.next(),
    louder: () => volume(VOLUME_STEP),
    quieter: () => volume(-VOLUME_STEP),
    mute: () => engine.setMuted(!engine.muted)
  })[shortcut]();
  return true;
}
