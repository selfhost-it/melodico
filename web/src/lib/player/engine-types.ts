import type { components } from '../api/schema';
import type { Quality } from '../users/rights';
import type { PlayCounter } from './plays';
import type { Playback } from './playback';
import type { AudioEngine } from './engine.svelte';
/** A track as the engine needs it: the API's Track has these fields. */
export type Track = { id: number; duration_ms: number } & Partial<
  Pick<components['schemas']['Track'], 'album_id' | 'replay_gain'>
>;

export type PlayerState = 'idle' | 'loading' | 'playing' | 'paused' | 'buffering' | 'error';

export type EngineOptions = {
  playback?: () => Playback;
  context?: () => AudioContext;
  /** The preference at the start of each track. */
  quality?: () => Quality;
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
