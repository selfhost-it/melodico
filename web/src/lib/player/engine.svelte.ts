import type { Quality } from '../users/rights';
import { Transport } from './transport.svelte';
import { OFF, gainOf, transitionOf } from './playback';
import { release, type Buffered } from './slot';
import { prepare } from './transitions';
import type { Track } from './engine-types';

export type { EngineOptions, Track, PlayerState } from './engine-types';
export { VOLUME_KEY } from './output.svelte';
export { PRELOAD_SECONDS } from './transitions';

/** Coordinates queue changes and transitions between streaming and decoded tracks. */
export class AudioEngine extends Transport {
  seam = $state<number | null>(null);
  #next: Track | null = null;
  #nextQuality?: Quality;
  get next() {
    return this.#next;
  }
  set next(next: Track | null) {
    const quality = next ? this.elements.preferredQuality : undefined;
    const changed = next?.id !== this.#next?.id;
    if (changed || quality !== this.#nextQuality) {
      this.seams.cancel();
      if (changed) this.decoded.cancel();
      // During an element crossfade the spare is still playing the outgoing track.
      if (!this.seams.fading && this.elements.spare.track) release(this.elements.spare);
    }
    this.#next = next;
    this.#nextQuality = quality;
    this.decoded.keep(next || this.decoded.current ? this.track : null, next);
  }

  #checkQuality() {
    const next = this.#next;
    if (!next || this.#nextQuality === this.elements.preferredQuality) return false;
    this.next = next;
    return true;
  }

  protected changed() {
    this.callbacks.onchange?.(this);
  }

  /** Plays `track` from the start. Call it from a gesture of the user, such as a click. */
  play(track: Track): void {
    this.observeMusic('play', 0);
    this.cancel();
    this.unlockPlayback();
    this.show(track);
    const voice = this.focus.active && this.decoded.cached(track);
    if (voice) this.#use(voice, false);
    else this.open(track, 0, true);
  }

  /** Stops and holds nothing: the queue is empty. */
  stop(): void {
    this.cancel();
    this.next = null;
    this.cued = null;
    this.releaseBuffers();
    release(this.elements.current);
    this.track = null;
    this.state = 'idle';
    this.position = this.duration = 0;
  }

  /** Plays the next track now; without one, stops. */
  skip(): void {
    this.cancel();
    this.advance();
  }

  protected show(track: Track): void {
    this.elements.selectQuality();
    this.elements.current.kind = undefined;
    this.track = track;
    this.duration = track.duration_ms / 1000;
    this.position = 0;
    this.pendingSeek = null;
    this.silence.reset();
    this.seam = null;
    this.decoded.keep(track, this.next);
    this.callbacks.plays?.start(track);
    this.changed();
  }

  protected tick(): void {
    // A late timeupdate, such as the one of a pause, would take the position back before the seek, and
    // the next arrow key would seek from there.
    this.level(true);
    if (this.pendingSeek) return;
    const slot = this.current;
    this.position = Math.floor((slot.offset + slot.audio.currentTime) * 4) / 4;
    this.callbacks.plays?.progress(this.position);
    const next = this.next;
    if (!next || !this.track || this.seams.fading || slot.audio.ended) return;
    this.#checkQuality();
    const prefs = this.graph.running ? this.playback() : OFF;
    const remaining =
      (this.decoded.current?.audio.duration ?? this.duration) -
      slot.offset -
      slot.audio.currentTime;
    prepare(
      this.decoded,
      this.elements,
      this.seams,
      this.track,
      next,
      this.focus.active ? prefs : { ...prefs, gapless: false },
      remaining,
      this.state === 'playing',
      this.gain,
      (voice) => {
        this.mode = 'buffer';
        this.listen(voice);
        this.tick();
      },
      () => {
        if (this.next?.id === next.id && this.state === 'playing') this.tick();
      },
      (fade) => {
        if (
          this.next?.id === next.id &&
          this.state === 'playing' &&
          this.track &&
          transitionOf(this.track, next, this.playback()).fade === fade
        )
          this.advance(Math.min(fade, remaining));
      }
    );
  }

  #use(voice: Buffered, started: boolean) {
    this.cued = null;
    this.decoded.reset();
    this.decoded.current = voice;
    this.mode = 'buffer';
    release(this.elements.current);
    release(this.elements.spare);
    this.listen(voice);
    if (this.seams.fading) this.gain = gainOf(this.track!, this.playback().gain);
    else this.level();
    if (started) this.state = 'playing';
    else this.start();
  }

  protected advance(fade = 0): void {
    // A late quality change invalidates the incoming voice. Keep the current
    // track playing and prepare a replacement for the remaining overlap.
    if (this.#checkQuality() && fade) return this.tick();
    // A timer can fire after the spare stalls, even if it had data at the last tick.
    if (fade && !this.seams.scheduled && !this.elements.canFade) return this.seams.cancel();
    const scheduled = this.seams.take();
    this.cancel();
    const old = this.current;
    const level = this.gain;
    const next = this.next;
    this.#next = null;
    if (!next) {
      // Keep the final position for queue sync. Replay opens a fresh stream in its own gesture.
      if (this.decoded.current && this.track) {
        this.cued = {
          replay: true,
          track: this.track,
          at: old.audio.ended ? 0 : this.position,
          transcoded: this.decoded.transcoded(this.track)
        };
      } else old.audio.pause();
      this.releaseBuffers();
      if (this.state !== 'error') this.state = 'idle';
      this.callbacks.onadvance?.(null);
      return;
    }
    this.cued = null;
    const buffered = !!this.decoded.current;
    if (buffered && fade) this.decoded.current = undefined;
    this.observeMusic('advance', 0);
    this.show(next);
    const voice = scheduled?.voice ?? (buffered ? this.decoded.cached(next) : undefined);
    if (voice) {
      if (scheduled?.fade) this.seams.overlap(old, level, scheduled.fade, true);
      this.#use(voice, !!scheduled);
      this.seam = scheduled?.seam ?? null;
      this.callbacks.onadvance?.(next);
      return;
    }
    this.element();
    if (this.elements.promote(next, fade > 0)) {
      this.state = 'loading';
      this.level();
      if (fade) {
        this.graph.set(this.elements.current.gain!, 0);
        this.seams.overlap(old, level, fade, buffered, () => this.level());
      }
      this.start();
    } else {
      if (buffered && fade) release(old);
      this.open(next, 0, true);
    }
    this.callbacks.onadvance?.(next);
  }
}
