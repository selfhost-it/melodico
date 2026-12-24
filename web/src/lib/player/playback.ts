import type { Prefs } from '../shell/session';
import type { PlayerState, Track } from './engine.svelte';

export type Playback = { gain: Prefs['replay_gain']; gapless: boolean; crossfade: number };
export const OFF: Playback = { gain: 'off', gapless: false, crossfade: 0 };

/** Playback remains active while waiting for audio, even when the position stands still. */
export function isPlaybackActive(state: PlayerState): boolean {
  return state === 'playing' || state === 'loading' || state === 'buffering';
}

export function playbackOf(prefs?: Prefs): Playback {
  if (!prefs) return OFF;
  return { gain: prefs.replay_gain, gapless: prefs.gapless, crossfade: prefs.crossfade };
}

export function wanted(p: Playback): boolean {
  return p.gain !== 'off' || p.gapless || p.crossfade > 0;
}

/** Use the peak that belongs to the chosen gain. An unknown peak leaves no headroom. */
export function gainOf(track: Track, mode: Playback['gain']): number {
  const tags = track.replay_gain;
  if (mode === 'off' || !tags) return 1;
  const album = mode === 'album' ? tags.album_gain != null : tags.track_gain == null;
  const db = album ? tags.album_gain : tags.track_gain;
  const peak = (album ? tags.album_peak : tags.track_peak) ?? 1;
  if (db == null || !Number.isFinite(db) || !Number.isFinite(peak) || peak <= 0) return 1;
  return Math.min(10 ** (db / 20), 1 / peak);
}

export function transitionOf(current: Track, next: Track, p: Playback) {
  const different =
    current.id !== next.id &&
    current.album_id != null &&
    next.album_id != null &&
    current.album_id !== next.album_id;
  const fade = different
    ? Math.min(p.crossfade, current.duration_ms / 2000, next.duration_ms / 2000)
    : 0;
  return { fade, gapless: p.gapless && fade === 0 };
}
