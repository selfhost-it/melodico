import type { Decoded } from './decoded';
import { withinDecodeLimit } from './decoder';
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
  // A long successor must play through the spare. Keep decoding a short
  // successor after a long track: its buffer can serve the following seam.
  const eligible = withinDecodeLimit(next);
  if (!gapless || !eligible) decoded.cancel();
  const buffer = eligible && (gapless || (!!current && fade > 0));
  const gain = gainOf(next, prefs.gain);
  if (
    seams.scheduled &&
    (!buffer || seams.scheduled.fade !== fade || seams.scheduled.gain !== gain)
  )
    seams.cancel();
  const preload = remaining <= PRELOAD_SECONDS + fade;
  const streaming = elements.current.audio.networkState === 2;
  const reload = preload && !elements.preloaded(next);
  let switching = false;
  if (buffer) {
    if (!playing) return;
    // A backward seek can leave the spare downloading outside its window.
    // Free that slot before either decoder request, keeping completed preloads.
    if (!preload && elements.spare.track && elements.spare.audio.networkState === 2)
      release(elements.spare);
    // Wait for the first idle interval before starting a short track's decode.
    // The element can return to NETWORK_LOADING (2) between range requests.
    const short = track.duration_ms <= PRELOAD_SECONDS * 1000;
    const canDecode = !preload || (short && (decoded.has(track) || !streaming));
    const stage =
      !current &&
      canDecode &&
      decoded.prepare(track, remaining, level, handover, preload ? refresh : undefined);
    switching = !!stage;
    // The short track already preloads an element. Recheck both downloads when
    // the first decode finishes. A spare due to reload below also needs a slot.
    const free = !streaming || (!reload && elements.spare.audio.networkState !== 2);
    if (remaining <= 60 && (current || !preload || (stage === 'switching' && free))) {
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
    // Give the spare priority over a pending decode when a queue or quality
    // change would otherwise start a third download.
    if (!current && (!switching || (streaming && reload))) decoded.cancelPending();
    elements.preload(next);
  }
  // Once inside the overlap, wait for data before fading into a replacement
  // element. The next update can still use a late buffer or the natural end.
  if (playing && (remaining > fade || elements.canFade))
    seams.plan(remaining, fade, () => advance(fade), current, level);
}
