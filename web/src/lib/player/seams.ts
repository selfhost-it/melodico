import type { Graph } from './graph';
import { release, type Voice, type Buffered } from './slot';

type Scheduled = { voice: Buffered; seam: number; fade: number; gain: number };

/** Owns the pending transition and the old voice until its ramp finishes. */
export class Seams {
  #timer?: ReturnType<typeof setTimeout>;
  #cleanup?: ReturnType<typeof setTimeout>;
  #out?: {
    slot: Voice;
    gain: number;
    seconds: number;
    restoreIncoming?: () => void;
    clocked: boolean;
  };
  #scheduled?: Scheduled;
  #restore?: () => void;

  constructor(private readonly graph: Graph) {}
  get fading() {
    return !!this.#out;
  }
  get scheduled() {
    return this.#scheduled;
  }

  /** A queue edit or a transport command can undo the outgoing automation until promotion. */
  #ramp(current: Buffered, level: number, at: number, fade: number) {
    this.graph.fade(current.gain, level, 0, at, fade);
    this.#restore = () => this.graph.set(current.gain, level);
  }

  schedule(
    current: Buffered,
    voice: Buffered,
    gain: number,
    fade = 0,
    level = 1,
    advance?: () => void
  ) {
    const end = current.audio.endsAt;
    const when = Math.max(this.graph.now(), end - fade);
    if (end <= this.graph.now()) {
      release(voice);
      return;
    }
    const seconds = end - when;
    if (seconds > 0) {
      this.#ramp(current, level, when, seconds);
      this.graph.fade(voice.gain, 0, gain, when, seconds);
      // The audio clock starts both ramps. This event only updates the queue and interface.
      voice.audio.addEventListener(
        'playing',
        () => {
          if (this.#scheduled?.voice === voice) advance?.();
        },
        { once: true }
      );
    } else this.graph.set(voice.gain, gain);
    this.#scheduled = { voice, seam: (when - end) * 1000, fade, gain };
    voice.audio.startAt(when, 0);
  }

  take() {
    const scheduled = this.#scheduled;
    this.#scheduled = undefined;
    this.#restore = undefined;
    return scheduled;
  }

  /** An element has no startAt. Use its unrounded position near the boundary. */
  plan(remaining: number, seconds: number, begin: () => void, current?: Buffered, level = 1) {
    if (!seconds || remaining > seconds + 0.3 || this.#timer !== undefined || remaining <= 0)
      return;
    const at = current && Math.max(this.graph.now(), current.audio.endsAt - seconds);
    if (current && at !== undefined) this.#ramp(current, level, at, Math.min(seconds, remaining));
    const start = () => {
      if (at !== undefined && at > this.graph.now()) {
        this.#timer = setTimeout(start, Math.max(10, (at - this.graph.now()) * 1000));
        return;
      }
      this.#timer = undefined;
      // Keep the outgoing ramp reversible until the engine takes the transition.
      begin();
    };
    this.#timer = setTimeout(start, Math.max(0, remaining - seconds) * 1000);
  }

  overlap(
    slot: Voice,
    gain: number,
    seconds: number,
    clocked = false,
    restoreIncoming?: () => void
  ) {
    this.#out = { slot, gain, seconds, clocked, restoreIncoming };
    if (clocked) {
      if (slot.audio.ended) this.finish();
      else
        slot.audio.addEventListener(
          'ended',
          () => {
            if (this.#out?.slot === slot) this.finish();
          },
          { once: true }
        );
    }
  }

  playing(slot: Voice, gain: number) {
    const out = this.#out;
    if (!out?.restoreIncoming) return;
    out.restoreIncoming = undefined;
    const at = this.graph.now();
    if (!out.clocked) this.graph.fade(out.slot.gain!, out.gain, 0, at, out.seconds);
    this.graph.fade(slot.gain!, 0, gain, at, out.seconds);
    if (!out.clocked) this.#cleanup = setTimeout(() => this.finish(), (out.seconds + 0.2) * 1000);
  }

  cancel() {
    this.#restore?.();
    const scheduled = this.take();
    if (scheduled) release(scheduled.voice);
    clearTimeout(this.#timer);
    this.#timer = undefined;
  }

  finish() {
    this.cancel();
    clearTimeout(this.#cleanup);
    // The element may still be waiting for playing when the outgoing buffer ends.
    this.#out?.restoreIncoming?.();
    if (this.#out) release(this.#out.slot);
    this.#out = undefined;
  }
}
