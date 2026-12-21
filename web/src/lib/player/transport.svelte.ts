import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { Decoded } from './decoded';
import { Output } from './output.svelte';
import { Seams } from './seams';
import { OFF, gainOf, type Playback } from './playback';
import { moveTo, release, type Voice } from './slot';
import type { EngineOptions, Track, PlayerState } from './engine-types';

/** `MediaError.MEDIA_ERR_NETWORK`: the only error worth a second attempt. */
const NETWORK_ERROR = 2;

/** Transport of a single track, including restored positions, seeks and network retries. */
export abstract class Transport extends Output {
  protected abstract changed(): void;
  protected abstract show(track: Track): void;
  protected abstract advance(): void;
  protected abstract tick(): void;

  #state: PlayerState = $state('idle');
  track: Track | null = $state(null);
  /** Seconds from the start of the track, in steps of a quarter second. */
  position = $state(0);
  /** Seconds, from the metadata of the track. */
  duration = $state(0);
  gain = $state(1);
  protected seams: Seams;
  protected playback: () => Playback;
  protected decoded: Decoded;
  mode = $state<'element' | 'buffer'>('element');
  protected get current() {
    return this.decoded.current ?? this.elements.current;
  }
  protected element() {
    this.decoded.reset();
    this.mode = 'element';
  }
  protected callbacks: Pick<EngineOptions, 'onadvance' | 'onfailed' | 'plays' | 'onchange'>;
  /** A track shown paused by `cue`, opened only by `resume`; `transcoded` once HEAD answered. */
  protected cued: { track: Track; at: number; transcoded?: boolean } | null = null;
  /** Ignore stale position events while a seek waits for HEAD. */
  protected pendingSeek: object | null = null;

  constructor(options: EngineOptions = {}) {
    super(options);
    this.playback = options.playback ?? (() => OFF);
    this.seams = new Seams(this.graph);
    this.callbacks = options;
    this.decoded = new Decoded(this.graph, this.elements, options.fetch);
    this.listen(this.elements.current);
    this.listen(this.elements.spare);
  }

  protected connected() {
    this.level();
  }

  protected interrupted() {
    this.decoded.cancel();
    if (!this.decoded.current || this.decoded.current.audio.paused) return;
    this.pause();
    return () => this.resume();
  }

  protected unlockPlayback() {
    this.unlock(this.playback(), !!this.decoded.current);
  }

  protected cancel() {
    this.decoded.cancel();
    const fading = this.seams.fading;
    this.seams.finish();
    if (fading) this.level();
  }

  protected level(smooth = false): void {
    const node = this.current.gain;
    const gain = node && this.track ? gainOf(this.track, this.playback().gain) : 1;
    if (smooth && gain !== this.gain) {
      // A pending ramp still targets the previous normalization level.
      this.decoded.cancel();
      this.seams.finish();
    }
    if (node && (!smooth || gain !== this.gain)) this.graph.set(node, gain, smooth ? 0.1 : 0);
    this.gain = gain;
  }

  get state(): PlayerState {
    return this.#state;
  }

  set state(state: PlayerState) {
    if (state === 'paused' || state === 'error' || state === 'idle') this.focus.pause();
    if (state === this.#state) return;
    this.#state = state;
    this.changed();
  }

  pause(): void {
    this.cancel();
    if (!this.track) return;
    this.current.audio.pause();
    this.state = 'paused';
  }

  resume(): void {
    if (!this.track) return;
    this.unlockPlayback();
    const cued = this.cued;
    if (cued && this.elements.selectQuality()) cued.transcoded = undefined;
    if (cued?.transcoded !== undefined)
      this.open(cued.track, cued.at, true, false, cued.transcoded);
    else if (cued) {
      this.open(cued.track, 0, true);
      if (cued.at > 0) this.seek(cued.at);
    } else if (this.track) this.start();
  }

  /**
   * Shows `track` paused at `seconds`, as a restored queue does: nothing loads until
   * `resume`, which opens it there. A HEAD request asks now whether it is a transcode, so `resume`
   * can open the stream at its offset at once, in the gesture of the user.
   */
  cue(track: Track, seconds = 0): void {
    this.cancel();
    this.element();
    release(this.elements.current);
    this.show(track);
    const at = Math.min(Math.max(seconds, 0), this.duration);
    const cued: { track: Track; at: number; transcoded?: boolean } = { track, at };
    this.cued = cued;
    this.position = cued.at;
    this.state = 'paused';
    if (cued.at === 0) return;
    const slot = this.elements.current;
    slot.track = track;
    void this.elements.transcoded(slot).then((transcoded) => (cued.transcoded = transcoded));
  }

  /**
   * Moves to `seconds` of the current track: the original file seeks in the element (Range),
   * a transcode opens again with `offset` there, playing or paused as it is when the server answers.
   */
  seek(seconds: number): void {
    this.cancel();
    const [slot, track] = [this.current, this.track];
    if (!track) return;
    const at = Math.min(Math.max(seconds, 0), this.duration);
    this.position = at;
    if (this.cued) {
      this.cued.at = at;
      return;
    }
    const pending = (this.pendingSeek = {});
    void this.elements.transcoded(slot).then((transcoded) => {
      if (this.pendingSeek === pending) this.pendingSeek = null;
      if (slot !== this.current || slot.track?.id !== track.id) return;
      // Playing or paused as it is now: the user can pause while the server answers.
      if (transcoded) this.open(track, at, this.#playing(), slot.retried, true);
      else moveTo(slot.audio, at);
    });
  }

  protected listen(slot: Voice): void {
    const { audio } = slot;
    // The spare element preloads in silence: only the current one moves the state.
    const on = (name: string, handler: () => void) =>
      audio.addEventListener(name, () => {
        if (slot === this.current) handler();
      });
    on('playing', () => {
      this.state = 'playing';
      this.seams.playing(slot, this.gain);
      slot.retried = false;
    });
    let stalledAt = 0;
    on('waiting', () => {
      stalledAt = audio.currentTime;
      this.decoded.cancel();
      this.seams.cancel();
      if (this.state === 'playing') this.state = 'buffering';
    });
    on('pause', () => {
      if (!audio.ended && (this.state === 'playing' || this.state === 'buffering')) {
        this.state = 'paused';
      }
    });
    on('timeupdate', () => {
      // WebKit can resume after a seek without another playing event.
      if (this.state === 'buffering' && !audio.paused && audio.currentTime > stalledAt)
        this.state = 'playing';
      this.tick();
    });
    on('ended', () => this.advance());
    on('error', () => this.#failed(slot));
  }

  #playing(): boolean {
    return this.state === 'playing' || this.state === 'buffering' || this.state === 'loading';
  }

  /** Opens the current stream at `at` seconds, playing or paused. */
  protected open(
    track: Track,
    at: number,
    playing: boolean,
    retried = false,
    transcoded = false
  ): void {
    this.cued = null;
    this.state = playing ? 'loading' : 'paused';
    this.element();
    this.elements.open(track, at, retried, transcoded);
    this.level();
    if (playing) this.start();
  }

  protected start(): void {
    const { audio } = this.current;
    audio.play().catch((error: DOMException) => {
      // Autoplay refused until the user acts on the page; an AbortError is a newer source.
      if (error.name === 'NotAllowedError' && audio === this.current.audio) this.state = 'paused';
    });
  }

  /** One more attempt after a network error; else the toast, and the next track. */
  #failed(slot: Voice): void {
    this.cancel();
    const error = slot.audio.error;
    if (!error || !slot.track) return;
    if (error.code === NETWORK_ERROR && !slot.retried) {
      const [track, at] = [slot.track, this.position];
      slot.retried = true;
      void this.elements.transcoded(slot).then((transcoded) => {
        if (slot === this.current && slot.track === track) {
          this.open(track, at, this.state !== 'paused', true, transcoded);
        }
      });
      return;
    }
    toast(m.player_unplayable());
    this.state = 'error';
    if (this.callbacks.onfailed) this.callbacks.onfailed();
    else this.advance();
  }
}
