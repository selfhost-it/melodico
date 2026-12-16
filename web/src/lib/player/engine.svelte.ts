import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import type { PlayCounter } from './plays';
import { moveTo, release, type Slot } from './slot';
import { streamUrl, support, type Support } from './stream';

/** A track as the engine needs it: the API's Track has these fields. */
export type Track = { id: number; duration_ms: number };

export type PlayerState = 'idle' | 'loading' | 'playing' | 'paused' | 'buffering' | 'error';

/** The next track starts loading this many seconds before the end of the current one. */
export const PRELOAD_SECONDS = 15;
/** Where the browser keeps the volume. */
export const VOLUME_KEY = 'melodico.volume';
/** `MediaError.MEDIA_ERR_NETWORK`: the only error worth a second attempt. */
const NETWORK_ERROR = 2;

export type EngineOptions = {
  /** Makes an audio element; tests give a simulated one. */
  create?: () => HTMLAudioElement;
  /** Asks the server what a stream is (HEAD); tests give a simulated one. */
  fetch?: typeof fetch;
  storage?: Pick<Storage, 'getItem' | 'setItem'>;
  /** The engine moved on by itself, at the end of a track or after an error (null: nothing left). */
  onadvance?: (track: Track | null) => void;
  /** The current track failed, after the toast: who handles it picks what plays, else `next` plays. */
  onfailed?: () => void;
  /** Told of each play and of the position as it plays: the play count (`PlayCounter`). */
  plays?: Pick<PlayCounter, 'start' | 'progress'>;
  /** Told when the state or the track changes: "now playing" (`NowPlayingReporter`). */
  onchange?: (engine: AudioEngine) => void;
};

/**
 * The audio engine of the web player: two audio elements, the current one and the next
 * track preloaded about 15 s before the end, swapped on `ended` for a near-gapless change.
 * See docs/streaming.md, "Web player".
 */
export class AudioEngine {
  #state: PlayerState = $state('idle');
  track: Track | null = $state(null);
  /** Seconds from the start of the track, in steps of a quarter second. */
  position = $state(0);
  /** Seconds, from the metadata of the track. */
  duration = $state(0);
  /** 0 to 1, kept in the browser. */
  volume = $state(1);
  /** Muted ("M"): the elements play at volume 0, `volume` stays for when it ends; `setVolume` ends it. */
  muted = $state(false);
  /** The track after this one: preloaded near the end, played when this one ends. */
  next: Track | null = null;

  #current: Slot;
  #spare: Slot;
  #support: Support;
  #fetch: typeof fetch;
  #storage: EngineOptions['storage'];
  #onadvance: EngineOptions['onadvance'];
  #onfailed: EngineOptions['onfailed'];
  #plays: EngineOptions['plays'];
  #onchange: EngineOptions['onchange'];
  #unlocked = false;
  /** A track shown paused by `cue`, opened only by `resume`; `transcoded` once HEAD answered. */
  #cued: { track: Track; at: number; transcoded?: boolean } | null = null;
  /**
   * The last seek still waiting for HEAD: the time of the element is older than `position` until it
   * ends. A new track (`#show`) drops it, so a slow HEAD holds back only the track of its seek.
   */
  #seek: object | null = null;

  constructor({
    create = () => new Audio(),
    fetch = (input, init) => globalThis.fetch(input, init),
    storage = globalThis.localStorage,
    onadvance,
    onfailed,
    plays,
    onchange
  }: EngineOptions = {}) {
    this.#fetch = fetch;
    this.#storage = storage;
    this.#onadvance = onadvance;
    this.#onfailed = onfailed;
    this.#plays = plays;
    this.#onchange = onchange;
    this.#current = this.#slot(create());
    this.#spare = this.#slot(create());
    this.#support = support(this.#current.audio);
    const saved = parseFloat(storage?.getItem(VOLUME_KEY) ?? '');
    this.#applyVolume(saved >= 0 && saved <= 1 ? saved : 1);
  }

  get state(): PlayerState {
    return this.#state;
  }

  set state(state: PlayerState) {
    if (state === this.#state) return;
    this.#state = state;
    this.#onchange?.(this);
  }

  /** Plays `track` from the start. Call it from a gesture of the user, such as a click. */
  play(track: Track): void {
    this.#unlock();
    this.#show(track);
    this.#open(track, 0, true);
  }

  pause(): void {
    if (!this.track) return;
    this.#current.audio.pause();
    this.state = 'paused';
  }

  resume(): void {
    this.#unlock();
    const cued = this.#cued;
    if (cued?.transcoded !== undefined)
      this.#open(cued.track, cued.at, true, false, cued.transcoded);
    else if (cued) {
      this.#open(cued.track, 0, true);
      if (cued.at > 0) this.seek(cued.at);
    } else if (this.track) this.#start(this.#current.audio);
  }

  /**
   * Shows `track` paused at `seconds`, as a restored queue does: nothing loads until
   * `resume`, which opens it there. A HEAD request asks now whether it is a transcode, so `resume`
   * can open the stream at its offset at once, in the gesture of the user.
   */
  cue(track: Track, seconds = 0): void {
    release(this.#current);
    this.#show(track);
    const at = Math.min(Math.max(seconds, 0), this.duration);
    const cued: { track: Track; at: number; transcoded?: boolean } = { track, at };
    this.#cued = cued;
    this.position = cued.at;
    this.state = 'paused';
    if (cued.at === 0) return;
    this.#current.track = track;
    void this.#transcoded(this.#current).then((transcoded) => (cued.transcoded = transcoded));
  }

  /** Stops and holds nothing: the queue is empty. */
  stop(): void {
    this.next = null;
    this.#cued = null;
    release(this.#current);
    release(this.#spare);
    this.track = null;
    this.state = 'idle';
    this.position = this.duration = 0;
  }

  /**
   * Moves to `seconds` of the current track: the original file seeks in the element (Range),
   * a transcode opens again with `offset` there, playing or paused as it is when the server answers.
   */
  seek(seconds: number): void {
    const [slot, track] = [this.#current, this.track];
    if (!track) return;
    const at = Math.min(Math.max(seconds, 0), this.duration);
    this.position = at;
    if (this.#cued) {
      this.#cued.at = at;
      return;
    }
    const pending = (this.#seek = {});
    void this.#transcoded(slot).then((transcoded) => {
      if (this.#seek === pending) this.#seek = null;
      if (slot !== this.#current || slot.track?.id !== track.id) return;
      // Playing or paused as it is now: the user can pause while the server answers.
      if (transcoded) this.#open(track, at, this.#playing(), slot.retried, true);
      else moveTo(slot.audio, at);
    });
  }

  /** Plays the next track now; without one, stops. */
  skip(): void {
    this.#advance();
  }

  setVolume(volume: number): void {
    this.muted = false;
    this.#applyVolume(Math.min(Math.max(volume, 0), 1));
    try {
      this.#storage?.setItem(VOLUME_KEY, String(this.volume));
    } catch {
      // A browser that keeps nothing (private mode, full storage): the volume lasts for the page.
    }
  }

  setMuted(muted: boolean): void {
    this.muted = muted;
    this.#applyVolume(this.volume);
  }

  #applyVolume(volume: number): void {
    this.volume = volume;
    for (const slot of [this.#current, this.#spare]) slot.audio.volume = this.muted ? 0 : volume;
  }

  /**
   * Safari lets an element play without a gesture of the user only once it played with one: the spare
   * element starts and stops in the first gesture, so it can play the next track at the end of this one.
   */
  #unlock(): void {
    if (this.#unlocked || this.#spare.track) return;
    this.#unlocked = true;
    this.#spare.audio.play().catch(() => {});
    this.#spare.audio.pause();
  }

  #slot(audio: HTMLAudioElement): Slot {
    const slot: Slot = { audio, track: null, offset: 0, retried: false };
    // The spare element preloads in silence: only the current one moves the state.
    const on = (name: string, handler: () => void) =>
      audio.addEventListener(name, () => {
        if (slot === this.#current) handler();
      });
    on('playing', () => {
      this.state = 'playing';
      slot.retried = false;
    });
    on('waiting', () => {
      if (this.state === 'playing') this.state = 'buffering';
    });
    on('pause', () => {
      if (!audio.ended && (this.state === 'playing' || this.state === 'buffering')) {
        this.state = 'paused';
      }
    });
    on('timeupdate', () => this.#tick());
    on('ended', () => this.#advance());
    on('error', () => this.#failed(slot));
    return slot;
  }

  #show(track: Track): void {
    this.track = track;
    this.duration = track.duration_ms / 1000;
    this.position = 0;
    this.#seek = null;
    this.#plays?.start(track);
    this.#onchange?.(this);
  }

  #playing(): boolean {
    return this.state === 'playing' || this.state === 'buffering' || this.state === 'loading';
  }

  /**
   * Opens `track` in the current element at `at` seconds, playing or paused: a transcode starts
   * there (`offset`), the original file seeks there.
   */
  #open(track: Track, at: number, playing: boolean, retried = false, transcoded = false): void {
    const slot = this.#current;
    this.#cued = null;
    this.state = playing ? 'loading' : 'paused';
    if (slot.track?.id !== track.id) slot.kind = undefined;
    const offset = transcoded ? at : 0;
    Object.assign(slot, { track, offset, retried });
    // The start in the original file goes in the URL (a media fragment): WebKit drops a currentTime
    // set before the metadata.
    const start = at > offset ? `#t=${at.toFixed(3)}` : '';
    slot.audio.src = streamUrl(track.id, this.#support, offset) + start;
    if (playing) this.#start(slot.audio);
  }

  /**
   * Whether `slot` holds a transcode, which has no ranges: `X-Melodico-Stream` of a HEAD request, asked
   * once per track. Without an answer, a transcode is the stream of unknown length (no ranges).
   */
  async #transcoded(slot: Slot): Promise<boolean> {
    const url = streamUrl(slot.track!.id, this.#support);
    const kind = (slot.kind ??= this.#fetch(url, { method: 'HEAD' })
      .then((answer) => answer.headers.get('X-Melodico-Stream'))
      .catch(() => null));
    const answer = await kind;
    if (answer) return answer !== 'original';
    if (slot.kind === kind) slot.kind = undefined;
    return slot.audio.duration === Infinity;
  }

  #start(audio: HTMLAudioElement): void {
    audio.play().catch((error: DOMException) => {
      // Autoplay refused until the user acts on the page; an AbortError is a newer source.
      if (error.name === 'NotAllowedError' && audio === this.#current.audio) this.state = 'paused';
    });
  }

  #tick(): void {
    // A late timeupdate, such as the one of a pause, would take the position back before the seek, and
    // the next arrow key would seek from there.
    if (this.#seek) return;
    const slot = this.#current;
    this.position = Math.floor((slot.offset + slot.audio.currentTime) * 4) / 4;
    this.#plays?.progress(this.position);
    const next = this.next;
    const near = this.duration - this.position <= PRELOAD_SECONDS;
    if (next && near && this.#spare.track?.id !== next.id) this.#preload(next);
  }

  #preload(track: Track): void {
    const spare = this.#spare;
    Object.assign(spare, { track, offset: 0, retried: false, kind: undefined });
    spare.audio.preload = 'auto';
    spare.audio.src = streamUrl(track.id, this.#support);
  }

  #advance(): void {
    const next = this.next;
    this.next = null;
    this.#cued = null;
    if (!next) {
      this.#current.audio.pause();
      if (this.state !== 'error') this.state = 'idle';
      this.#onadvance?.(null);
      return;
    }
    const spare = this.#spare;
    this.#show(next);
    if (spare.track?.id === next.id && !spare.audio.error) {
      this.#spare = this.#current;
      this.#current = spare;
      release(this.#spare);
      this.state = 'loading';
      this.#start(spare.audio);
    } else {
      release(spare);
      this.#open(next, 0, true);
    }
    this.#onadvance?.(next);
  }

  /** One more attempt after a network error; else the toast, and the next track. */
  #failed(slot: Slot): void {
    const error = slot.audio.error;
    if (!error || !slot.track) return;
    if (error.code === NETWORK_ERROR && !slot.retried) {
      const [track, at] = [slot.track, this.position];
      slot.retried = true;
      void this.#transcoded(slot).then((transcoded) => {
        if (slot === this.#current && slot.track === track) {
          this.#open(track, at, this.state !== 'paused', true, transcoded);
        }
      });
      return;
    }
    toast(m.player_unplayable());
    this.state = 'error';
    if (this.#onfailed) this.#onfailed();
    else this.#advance();
  }
}
