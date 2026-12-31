import { diagnosing } from '../diagnostics/active';
import { SvelteSet } from 'svelte/reactivity';
import { live } from '../api/events.svelte';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import type { Station } from './catalog';
import { favorites, surprise } from './mine';

export type RadioState = 'idle' | 'loading' | 'playing' | 'error';

/** The stream of a station, through the server (docs/radio.md, "Streams"). */
export function streamOf(id: string): string {
  return `/api/radio/stations/${encodeURIComponent(id)}/stream`;
}

/**
 * The station on air, on an audio element of its own: the music pauses while it
 * plays, and its queue stays as it was.
 */
export class Radio {
  station = $state<Station | null>(null);
  /** Order at the time playback started, independent of later searches and filters. */
  list = $state.raw<Station[]>([]);
  state = $state<RadioState>('idle');
  /** When the station began to play, in ms; null while it does not. */
  since = $state<number | null>(null);
  /** Listening time in ms at stop, also available when reopening the panel. */
  stoppedDuration = $state<number | null>(null);
  /** The full player of the radio is open: its station stays there, also stopped (`live`). */
  expanded = $state(false);
  /** The stations that played since the app opened: a list loaded before still calls them never heard. */
  readonly heard = new SvelteSet<string>();
  /** Called before a station starts: the music pauses. */
  onstart?: () => void;
  onselectstart?: () => void;
  /** Called when the element of the station empties (`emptied`), as after a stop: the Media Session. */
  onemptied?: () => void;
  /** The volume of the music player (`connectRadio`). */
  #volume = 1;
  #selection = 0;
  #audio: HTMLAudioElement | undefined;
  readonly #make: () => HTMLAudioElement;

  constructor(make: () => HTMLAudioElement = () => new Audio()) {
    this.#make = make;
  }

  /** A station is starting or playing. */
  get on(): boolean {
    return this.state === 'loading' || this.state === 'playing';
  }

  // Distinct from a pending station lookup. Only playing a new stream replaces this one.
  #playAttempt = 0;
  #lastTitle = $state<string | null>(null);

  /** Keep the last song visible on the stopped station, without reporting it as on air. */
  get displayTitle(): string | null {
    return this.state === 'idle' ? this.#lastTitle : this.title;
  }

  /** The title on air, from the event `radio.title`; null until the station tells one, and once stopped. */
  get title(): string | null {
    const on = live.radio;
    return this.on && on && on.station_id === this.station?.id && on.title ? on.title : null;
  }

  /**
   * The station the player shows: on air, or stopped with no music to go back to
   * (`music`: the queue has a track). A stopped station gives the player back to the music, once its
   * full player is closed.
   */
  live(music: boolean): Station | null {
    const shown = this.state !== 'idle' || !music || this.expanded;
    return this.station && shown ? this.station : null;
  }

  /** `id` is the station on air. */
  playing(id: string): boolean {
    return this.on && this.station?.id === id;
  }

  observeRadio(station?: Station) {
    if (!station && !this.on) return;
    const retry = this.state === 'error' && this.station?.id === station?.id;
    const retune = this.on && this.station?.id !== station?.id;
    diagnosing()?.begin(
      'radio',
      !station ? 'attach' : retry ? 'manual-retry' : retune ? 'retune' : 'play',
      () => {
        const audio = this.#audio;
        if (!audio || audio.paused || audio.error || this.state !== 'playing') return;
        return { position: audio.currentTime };
      },
      station ? 0 : this.#audio?.currentTime
    );
  }

  play(station: Station, list?: Station[]): void {
    this.cancelSelection();
    if (list) this.list = [...list];
    else if (!this.list.some((s) => s.id === station.id)) this.list = [];
    this.observeRadio(station);
    this.onstart?.();
    const audio = (this.#audio ??= this.#listen(this.#make()));
    this.station = station;
    this.state = 'loading';
    this.since = null;
    this.stoppedDuration = null;
    live.radio = null;
    audio.volume = this.#volume;
    audio.src = streamOf(station.id);
    const attempt = ++this.#playAttempt;
    audio.play().catch((error: DOMException) => {
      // A policy refusal may arrive without a media error. A stop or replacement
      // can reject too, even if the new station uses the same element.
      if (
        error?.name === 'NotAllowedError' &&
        attempt === this.#playAttempt &&
        this.state === 'loading'
      )
        this.#failed(audio);
    });
  }

  toggle(station: Station, list?: Station[]): void {
    if (this.playing(station.id)) this.stop();
    else this.play(station, list);
  }

  /** A newer choice supersedes a pending station lookup, even before its audio starts. */
  cancelSelection(): void {
    this.#selection++;
  }

  /** A superseded response leaves both the station and the page unchanged. */
  async pickSurprise() {
    const turn = ++this.#selection;
    this.onselectstart?.();
    try {
      const found = await surprise();
      if (turn !== this.#selection) return;
      if (found) this.play(found.station);
      return found;
    } catch {
      if (turn === this.#selection) toast(m.error_generic());
    }
  }

  /** Cycle through the starting list. A standalone station falls back to the favorites. */
  async step(delta: 1 | -1): Promise<void> {
    const step = ++this.#selection;
    if (!this.list.length) this.onselectstart?.();
    const list = this.list.length ? this.list : await favorites().catch(() => []);
    if (step !== this.#selection || !list.length) return;
    const at = list.findIndex((s) => s.id === this.station?.id);
    const next = at < 0 ? (delta > 0 ? 0 : list.length - 1) : at + delta;
    this.play(list[(next + list.length) % list.length]);
  }

  setVolume(volume: number): void {
    this.#volume = volume;
    if (this.#audio) this.#audio.volume = volume;
  }

  /** Stops the stream; the station stays shown. */
  stop(): void {
    this.cancelSelection();
    if (this.state === 'idle') return;
    const stopped = diagnosing()?.radioStop();
    this.#lastTitle = this.title;
    this.stoppedDuration = this.since === null ? null : Date.now() - this.since;
    if (this.#audio) {
      this.#audio.pause();
      this.#audio.removeAttribute('src');
      this.#audio.load();
    }
    stopped?.();
    this.state = 'idle';
    this.since = null;
  }

  #listen(audio: HTMLAudioElement): HTMLAudioElement {
    // A late event of a stream already stopped does not put it back on air.
    audio.addEventListener('playing', () => {
      if (this.state !== 'loading') return;
      this.state = 'playing';
      this.since = Date.now();
      if (this.station) this.heard.add(this.station.id);
    });
    audio.addEventListener('emptied', () => this.onemptied?.());
    audio.addEventListener('error', () => this.#failed(audio));
    // A station has no end: it closed the stream, or the server stopped.
    audio.addEventListener('ended', () => this.#failed(audio, true));
    return audio;
  }

  #failed(audio: HTMLAudioElement, ended = false) {
    if (!audio.src || !this.on) return;
    const meter = diagnosing();
    if (meter && ended) meter.radio.unexpected_end++;
    meter?.stop('radio', true);
    this.state = 'error';
    this.since = null;
    toast(m.radio_unavailable({ name: this.station?.name ?? '' }));
  }
}

let instance: Radio | undefined;

/** The radio of the app, one per page. */
export function appRadio(): Radio {
  return (instance ??= new Radio());
}

/**
 * Ties the radio to the music player: a station pauses the music; the music stops the radio
 * (`appPlayer`, when its engine starts); the volume of the player is the radio's. Returns the stop.
 */
export function connectRadio(player: {
  pause(): void;
  engine: { volume: number; muted: boolean };
}): () => void {
  const radio = appRadio();
  radio.onstart = () => player.pause();
  const stop = $effect.root(() => {
    $effect(() => radio.setVolume(player.engine.muted ? 0 : player.engine.volume));
  });
  return () => {
    stop();
    instance?.stop();
    instance = undefined;
  };
}
