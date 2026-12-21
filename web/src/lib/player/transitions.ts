import type { Decoded } from './decoded';
import type { Elements } from './elements';
import type { Track } from './engine-types';
import { gainOf, transitionOf, type Playback } from './playback';
import type { Seams } from './seams';
import { release, type Buffered } from './slot';

export const PRELOAD_SECONDS = 15;

/** Decide which source to prepare without tying download completion to queue advancement. */
export function prepare(
  decoded: Decoded,
  elements: Elements,
  seams: Seams,
  track: Track,
  next: Track,
  prefs: Playback,
  remaining: number,
  playing: boolean,
  level: number,
  handover: (voice: Buffered) => void,
  refresh: () => void,
  advance: (fade: number) => void
) {
  const current = decoded.current;
  const { fade, gapless } = transitionOf(track, next, prefs);
  if (!gapless) decoded.cancel();
  const buffer = gapless || (!!current && fade > 0);
  const gain = gainOf(next, prefs.gain);
  if (
    seams.scheduled &&
    (!buffer || seams.scheduled.fade !== fade || seams.scheduled.gain !== gain)
  )
    seams.cancel();
  const preload = remaining <= PRELOAD_SECONDS + fade;
  let switching = false;
  if (buffer) {
    if (!playing) return;
    // Wait for the first idle interval before starting a short track's decode.
    // The element can return to NETWORK_LOADING (2) between range requests.
    const short = track.duration_ms <= PRELOAD_SECONDS * 1000;
    const canDecode =
      !preload || (short && (decoded.has(track) || elements.current.audio.networkState !== 2));
    switching = !current && canDecode && decoded.prepare(track, remaining, level, handover);
    if (remaining <= 60 && (current || switching || !preload)) {
      decoded.keep(track, next);
      const entry = decoded.ahead(next, refresh);
      if (!entry.buffer && seams.scheduled) seams.cancel();
      if (current && entry.buffer) {
        if (!seams.scheduled) {
          seams.cancel();
          if (elements.spare.track) release(elements.spare);
          seams.schedule(current, decoded.voice(next, entry), gain, fade, level, () =>
            advance(fade)
          );
        }
        return;
      }
    }
  }
  if (preload) {
    if (!current && !switching) decoded.cancelPending();
    elements.preload(next);
  }
  if (playing) seams.plan(remaining, fade, () => advance(fade), current, level);
}
