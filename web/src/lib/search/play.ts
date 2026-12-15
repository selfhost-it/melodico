import type { Playable } from '../player/sources';

/**
 * What Shift+Enter in the palette plays: the player sets `play` when the app starts
 * (lib/player/app.ts); until then Shift+Enter opens the item, as Enter does.
 */
export const playback: { play?: (item: Playable) => void } = {};
