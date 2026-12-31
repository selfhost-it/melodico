import { AudioEngine, type EngineOptions } from './engine.svelte';
import { isPlaybackActive } from './playback';
import { Queue, type QueueTrack, type Repeat } from './queue.svelte';

/** What changed the queue, the current track or the position: the user, a pause, or the player alone. */
export type Change = 'gesture' | 'pause' | 'automatic';

export type PlayerOptions = Omit<EngineOptions, 'onadvance' | 'onfailed'> & {
  /** The draw of the shuffle, from 0 to 1; tests give their own. */
  random?: () => number;
};

/**
 * The web player: the queue drives the audio engine. After each change the engine gets the
 * track to preload (`next`), and `onchange` tells the save to the server. See docs/streaming.md,
 * "Queue".
 */
export class Player {
  readonly queue: Queue;
  /** Reads started by Play next and Add to queue belong to this player alone. */
  readonly queueReads = new AbortController();
  readonly engine: AudioEngine;
  /** After each change of the queue, of the current track or of the position. */
  onchange?: (change: Change) => void;
  /** Only a playback command competes with a pending station choice. */
  onplay?: () => void;
  /** Counts what the user starts or pauses: tracks still on their way from the server give way to it. */
  turns = 0;
  /** Tracks failed one after the other since one played to its end or the user chose one. */
  #failures = 0;

  constructor({ random, ...options }: PlayerOptions = {}) {
    this.queue = new Queue(random);
    this.engine = new AudioEngine({
      ...options,
      onadvance: () => this.#advanced(),
      onfailed: () => this.#failed()
    });
  }

  /**
   * "Riproduci": `tracks` replace the queue and play in order from `start`. Call it from a gesture of the
   * user. Returns false if there is no playable track at or after the start, leaving the queue unchanged.
   */
  play(tracks: QueueTrack[], start = 0): boolean {
    return this.#play(this.queue.playNow(tracks, start));
  }

  /** "Casuale": as `play`, but shuffled from a track at random. A toast says when nothing can play. */
  shuffle(tracks: QueueTrack[]): boolean {
    return this.#play(this.queue.playShuffled(tracks));
  }

  playNext(tracks: QueueTrack[], label?: string): void {
    this.queue.playNext(tracks, label);
    this.#changed();
  }

  add(tracks: QueueTrack[], label?: string): void {
    this.queue.add(tracks, label);
    this.#changed();
  }

  /** Removes the entry `i`; for the current one, the next takes its place, playing or paused as it was. */
  remove(i: number): void {
    if (!this.queue.remove(i)) return this.#changed();
    const track = this.queue.current;
    if (!track) this.engine.stop();
    else if (this.engine.state === 'paused' || this.engine.state === 'idle') this.engine.cue(track);
    else this.engine.play(track);
    this.#changed();
  }

  move(from: number, to: number): void {
    this.queue.move(from, to);
    this.#changed();
  }

  clear(): void {
    this.queue.clear();
    this.engine.stop();
    this.#changed();
  }

  /** Pauses; the position is saved at once. */
  pause(): void {
    this.turns++;
    this.engine.pause();
    this.onchange?.('pause');
  }

  /** The queue shown here is the one the user listens to again. Without a track there is none. */
  resume(): void {
    this.turns++;
    if (this.engine.track) this.onplay?.();
    this.engine.resume();
    if (this.engine.track) this.onchange?.('gesture');
  }

  /** Playing, or about to: what the Play/Pause button shows as Pause. */
  get playing(): boolean {
    return isPlaybackActive(this.engine.state);
  }

  /** Play/Pause: pauses a playing track, else resumes the current one. */
  toggle(): void {
    if (this.playing) this.pause();
    else if (this.engine.track) this.resume();
  }

  seek(seconds: number): void {
    this.engine.seek(seconds);
    this.onchange?.('gesture');
  }

  /** The queue saved on the server: shown paused at `seconds` of its current track, nothing to save. */
  restore(tracks: QueueTrack[], index: number, seconds: number): void {
    this.queue.restore(tracks, index);
    const track = this.queue.current;
    // Another track than the saved one (that one was disabled since): from its start.
    if (track) this.engine.cue(track, this.queue.index === index ? seconds : 0);
    this.engine.next = this.queue.peek();
  }

  /** The next track now; at the end of the queue nothing changes. */
  next(): void {
    this.#play(this.queue.next());
  }

  previous(): void {
    this.#play(this.queue.previous());
  }

  /** Plays the entry `i` of the queue. */
  jump(i: number): void {
    this.#play(this.queue.jump(i));
  }

  setShuffle(on: boolean): void {
    this.queue.setShuffle(on);
    this.#changed();
  }

  /** A track disabled or enabled again, maybe on another device: no save, the change is not of the queue. */
  setDisabled(id: number, disabled: boolean): void {
    this.queue.setDisabled(id, disabled);
    this.engine.next = this.queue.peek();
  }

  setRepeat(repeat: Repeat): void {
    this.queue.repeat = repeat;
    // The server does not keep it.
    this.#changed('automatic');
  }

  /** Plays the `track` the queue moved to; false for none. */
  #play(track: QueueTrack | null): boolean {
    if (!track) return false;
    this.turns++;
    this.onplay?.();
    this.#failures = 0;
    this.engine.play(track);
    this.#changed();
    return true;
  }

  /** The engine moved on by itself to the track it had as `next`: the queue follows. */
  #advanced(): void {
    this.#failures = 0;
    this.queue.next(true);
    this.#changed('automatic');
  }

  /**
   * The current track failed: the next one plays, as with Next, so "ripeti uno" does not play the
   * failed track again. Once every playable track failed in a row, the queue stops there.
   */
  #failed(): void {
    const playable = this.queue.tracks.filter((t) => !t.disabled).length;
    const track = ++this.#failures < playable ? this.queue.next() : null;
    if (track) this.engine.play(track);
    this.#changed('automatic');
  }

  #changed(change: Change = 'gesture'): void {
    this.engine.next = this.queue.peek();
    this.onchange?.(change);
  }
}
