import type { BufferAudio } from './buffer-audio';
import type { Track } from './engine.svelte';

/** An audio element of the engine and what it holds. */
export type Slot<A = HTMLAudioElement> = {
  audio: A;
  gain?: GainNode;
  track: Track | null;
  /** Where the stream starts in the track, in seconds: a transcode opened with `offset`. */
  offset: number;
  /** Whether this is the second attempt of a stream that failed although the server gives it. */
  retried: boolean;
  /** What the server sends, `X-Melodico-Stream` of a HEAD request: `original` or a transcode. */
  kind?: Promise<string | null>;
};

export type Buffered = Slot<BufferAudio> & { gain: GainNode };
export type Voice = Slot | Buffered;

export function slot(audio: HTMLAudioElement): Slot {
  return { audio, track: null, offset: 0, retried: false };
}

/**
 * Moves `audio` to `seconds` of its source. Before the metadata a browser can drop the move (WebKit
 * does, and the track starts at 0): it waits for them, unless the source changes first.
 */
export function moveTo(
  audio: HTMLAudioElement | BufferAudio,
  seconds: number,
  signal?: AbortSignal
): void {
  // HTMLMediaElement.HAVE_METADATA
  if (audio.readyState >= 1) {
    audio.currentTime = seconds;
    return;
  }
  const src = audio.src;
  const move = () => {
    if (audio.src === src) audio.currentTime = seconds;
  };
  audio.addEventListener('loadedmetadata', move, { once: true, signal });
}

/** Empties `slot`, so its download stops. */
export function release(slot: Voice): void {
  slot.track = null;
  slot.kind = undefined;
  slot.audio.pause();
  slot.audio.removeAttribute('src');
  slot.audio.load();
}
