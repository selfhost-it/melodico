import type { Track } from './engine.svelte';

/** An audio element of the engine and what it holds. */
export type Slot = {
  audio: HTMLAudioElement;
  track: Track | null;
  /** Where the stream starts in the track, in seconds: a transcode opened with `offset`. */
  offset: number;
  /** Whether a network error already had its second attempt. */
  retried: boolean;
  /** What the server sends, `X-Melodico-Stream` of a HEAD request: `original` or a transcode. */
  kind?: Promise<string | null>;
};

/**
 * Moves `audio` to `seconds` of its source. Before the metadata a browser can drop the move (WebKit
 * does, and the track starts at 0): it waits for them, unless the source changes first.
 */
export function moveTo(audio: HTMLAudioElement, seconds: number): void {
  // HTMLMediaElement.HAVE_METADATA
  if (audio.readyState >= 1) {
    audio.currentTime = seconds;
    return;
  }
  const src = audio.src;
  const move = () => {
    if (audio.src === src) audio.currentTime = seconds;
  };
  audio.addEventListener('loadedmetadata', move, { once: true });
}

/** Empties `slot`, so its download stops. */
export function release(slot: Slot): void {
  slot.track = null;
  slot.kind = undefined;
  slot.audio.pause();
  slot.audio.removeAttribute('src');
  slot.audio.load();
}
