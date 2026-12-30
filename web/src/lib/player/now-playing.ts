import type { PlayerState, Track } from './engine.svelte';
import { isPlaybackActive } from './playback';

/** While a track plays or waits paused, the server hears of it this often. */
export const REPORT_EVERY_MS = 30_000;
/** An update without an answer after this long gives way to the next one. */
export const SEND_TIMEOUT_MS = 10_000;

/** What the reporter reads of the engine. */
export type Playback = { state: PlayerState; track: Track | null; position: number };

/** The state as the server knows it (`PUT /api/me/now-playing`). */
export type Status = 'playing' | 'paused' | 'stopped';

export function status({ state, track }: Playback): Status {
  if (!track) return 'stopped';
  if (isPlaybackActive(state)) return 'playing';
  return state === 'paused' ? 'paused' : 'stopped';
}

export type ReporterOptions = { fetch?: typeof fetch };

/**
 * Tells the server what the web player plays: at each change of the track or of the state,
 * and every 30 seconds while a track plays or waits paused, so the entry of the session does not end
 * (it ends 90 s after the last update). The engine calls `changed` (its `onchange`). The updates go
 * one after the other, so the server applies them in order.
 */
export class NowPlayingReporter {
  #last = 'stopped';
  #started: number | undefined;
  #latest: Playback | null = null;
  #queue: Promise<unknown> = Promise.resolve();
  #timer: ReturnType<typeof setInterval> | undefined;
  #fetch: typeof fetch;

  constructor({ fetch = (input, init) => globalThis.fetch(input, init) }: ReporterOptions = {}) {
    this.#fetch = fetch;
  }

  /**
   * The track or the state of `playback` may have changed. One call of the engine can pass through
   * steps (a new track while still `paused`, then `loading`): the report waits for the end of the
   * call and tells only where it ended.
   */
  changed(playback: Playback): void {
    const waiting = this.#latest !== null;
    this.#latest = playback;
    if (waiting) return;
    queueMicrotask(() => {
      const latest = this.#latest!;
      this.#latest = null;
      this.#report(latest);
    });
  }

  #report(playback: Playback): void {
    // Loading and buffering count as active for presence, but only the engine's
    // playing transition means playback has actually started.
    const id = playback.track?.id;
    if (playback.state === 'playing' && id != null && id !== this.#started) {
      this.#started = id;
      void this.#fetch(`/api/tracks/${id}/started`, {
        method: 'POST',
        signal: AbortSignal.timeout(SEND_TIMEOUT_MS)
      }).catch(() => {});
    } else if (playback.state === 'idle' || playback.state === 'error' || id !== this.#started) {
      this.#started = undefined;
    }
    const now = status(playback);
    const key = now === 'stopped' ? now : `${now} ${playback.track?.id}`;
    if (key === this.#last) return;
    this.#last = key;
    clearInterval(this.#timer);
    this.#timer = undefined;
    this.#send(playback);
    if (now !== 'stopped') this.#timer = setInterval(() => this.#send(playback), REPORT_EVERY_MS);
  }

  /** Resolves once every update so far has had its answer, or has given up (SEND_TIMEOUT_MS). */
  async settled(): Promise<void> {
    // A change waits a microtask before it goes out (`changed`).
    await Promise.resolve();
    await this.#queue;
  }

  #send(playback: Playback): void {
    const state = status(playback);
    const stopped = state === 'stopped';
    const body = {
      track_id: stopped ? null : (playback.track?.id ?? null),
      state,
      position_ms: stopped ? 0 : Math.round(playback.position * 1000)
    };
    // A lost update matters little: the next one comes within 30 seconds.
    const send = () =>
      this.#fetch('/api/me/now-playing', {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
        signal: AbortSignal.timeout(SEND_TIMEOUT_MS)
      });
    this.#queue = this.#queue.then(send).catch(() => {});
  }
}
