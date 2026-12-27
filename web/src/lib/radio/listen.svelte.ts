import { SvelteSet } from 'svelte/reactivity';
import { live } from '../api/events.svelte';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import type { Station } from './catalog';
import { favorites } from './mine';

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
  /** Called when the element of the station empties (`emptied`), as after a stop: the Media Session. */
  onemptied?: () => void;
  /** The volume of the music player (`connectRadio`). */
  #volume = 1;
  #audio: HTMLAudioElement | undefined;
  readonly #make: () => HTMLAudioElement;

  constructor(make: () => HTMLAudioElement = () => new Audio()) {
    this.#make = make;
  }

  /** A station is starting or playing. */
  get on(): boolean {
    return this.state === 'loading' || this.state === 'playing';
  }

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

  play(station: Station, list?: Station[]): void {
    if (list) this.list = [...list];
    else if (!this.list.some((s) => s.id === station.id)) this.list = [];
    this.onstart?.();
    const audio = (this.#audio ??= this.#listen(this.#make()));
    this.station = station;
    this.state = 'loading';
    this.since = null;
    this.stoppedDuration = null;
    live.radio = null;
    audio.volume = this.#volume;
    audio.src = streamOf(station.id);
    // A failure comes as an error event; a stop before the start rejects too.
    audio.play().catch(() => {});
  }

  toggle(station: Station, list?: Station[]): void {
    if (this.playing(station.id)) this.stop();
    else this.play(station, list);
  }

  /** Cycle through the starting list. A standalone station falls back to the favorites. */
  async step(delta: 1 | -1): Promise<void> {
    const list = this.list.length ? this.list : await favorites().catch(() => []);
    if (!list.length) return;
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
    if (this.state === 'idle') return;
    this.#lastTitle = this.title;
    this.stoppedDuration = this.since === null ? null : Date.now() - this.since;
    if (this.#audio) {
      this.#audio.pause();
      this.#audio.removeAttribute('src');
      this.#audio.load();
    }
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
    const failed = () => {
      if (!audio.src || !this.on) return;
      this.state = 'error';
      this.since = null;
      toast(m.radio_unavailable({ name: this.station?.name ?? '' }));
    };
    audio.addEventListener('error', failed);
    // A station has no end: it closed the stream, or the server stopped.
    audio.addEventListener('ended', failed);
    return audio;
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
