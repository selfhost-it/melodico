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
  get next() {
    return this.#next;
  }
  set next(next: Track | null) {
    if (next?.id !== this.#next?.id) {
      this.seams.cancel();
      this.decoded.cancel();
    }
    this.#next = next;
    this.decoded.keep(this.track, next);
  }

  protected changed() {
    this.callbacks.onchange?.(this);
  }

  /** Plays `track` from the start. Call it from a gesture of the user, such as a click. */
  play(track: Track): void {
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
    this.element();
    release(this.elements.current);
    release(this.elements.spare);
    this.decoded.keep(null, null);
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
          this.advance(fade);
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
    const scheduled = this.seams.take();
    this.cancel();
    const old = this.current;
    const level = this.gain;
    const next = this.next;
    this.#next = null;
    this.cued = null;
    if (!next) {
      this.current.audio.pause();
      if (this.state !== 'error') this.state = 'idle';
      this.callbacks.onadvance?.(null);
      return;
    }
    const buffered = !!this.decoded.current;
    if (buffered && fade) this.decoded.current = undefined;
    this.show(next);
    const voice = scheduled?.voice ?? (buffered ? this.decoded.cached(next) : undefined);
    if (voice) {
      if (scheduled?.fade) this.seams.overlap(old, level, scheduled.fade, true, true);
      this.#use(voice, !!scheduled);
      this.seam = scheduled?.seam ?? null;
      this.callbacks.onadvance?.(next);
      return;
    }
    this.element();
    if (this.elements.promote(next, fade > 0)) {
      if (fade) this.seams.overlap(old, level, fade, buffered);
      this.state = 'loading';
      this.level();
      if (fade) this.graph.set(this.elements.current.gain!, 0);
      this.start();
    } else {
      if (buffered && fade) release(old);
      this.open(next, 0, true);
    }
    this.callbacks.onadvance?.(next);
  }
}
