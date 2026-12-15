import type { Track } from './engine.svelte';

/**
 * A play counts after this much listening, or half of the track if shorter; a track of
 * unknown duration (0: the scanner could not read it) counts after this much.
 */
export const COUNT_AFTER_MS = 240_000;
/**
 * The largest step of the position, in seconds, that counts as listening: `timeupdate` moves it a
 * quarter of a second at a time, a seek jumps further.
 */
export const MAX_STEP = 2;
/** A play the server could not take is sent again after this long. */
export const RETRY_MS = 30_000;

/** The body of `POST /api/plays`. */
export type Play = { track_id: number; played_at: number; listened_ms: number };

export type PlayCounterOptions = {
  fetch?: typeof fetch;
  /** Milliseconds since the epoch; tests give a fixed clock. */
  now?: () => number;
  /** The server took a play. */
  onsent?: () => void;
};

/**
 * Counts the plays of the web player: the time actually listened grows only while the
 * position moves by small steps, so a seek or a pause adds nothing. Once it reaches half of the track
 * or 4 minutes, the play goes to the server; one that fails waits in memory and goes again. The
 * listening goes on counting: `finish` (a pause, a stop, the page closing) and the next play send
 * the same play again with the time listened so far, and the server keeps the longest.
 * The engine calls `start` for each play and `progress` as the position moves.
 */
export class PlayCounter {
  #track: Track | null = null;
  #playedAt = 0;
  /** Seconds listened of this play. */
  #listened = 0;
  #last = 0;
  /** The play counted: sent once it reached the rule. */
  #sent = false;
  /** The time listened the server was last told for this play, in milliseconds. */
  #reported = 0;
  #pending: Play[] = [];
  #sending = false;
  /** The run of `#flush` under way, if any: `settled` waits for it. */
  #flushing: Promise<void> = Promise.resolve();
  #retry: ReturnType<typeof setTimeout> | undefined;
  #fetch: typeof fetch;
  #now: () => number;
  #onsent: PlayCounterOptions['onsent'];

  constructor({
    fetch = (input, init) => globalThis.fetch(input, init),
    now = Date.now,
    onsent
  }: PlayCounterOptions = {}) {
    this.#fetch = fetch;
    this.#now = now;
    this.#onsent = onsent;
  }

  /** A new play of `track` starts, from its start: a new track, or the same one again. */
  start(track: Track): void {
    this.finish();
    this.#track = track;
    this.#playedAt = Math.floor(this.#now() / 1000);
    this.#listened = 0;
    this.#last = 0;
    this.#sent = false;
    this.#reported = 0;
  }

  /** The listening stops for now: the server gets the time listened since it was last told. */
  finish(): void {
    if (this.#sent && this.#ms() > this.#reported) this.#report();
  }

  /** The position of the track is now `seconds`. */
  progress(seconds: number): void {
    const track = this.#track;
    if (!track) return;
    const step = seconds - this.#last;
    this.#last = seconds;
    if (step > 0 && step <= MAX_STEP) this.#listened += step;
    const half = track.duration_ms > 0 ? track.duration_ms / 2 : Infinity;
    if (this.#sent || this.#ms() < Math.min(half, COUNT_AFTER_MS)) return;
    this.#sent = true;
    this.#report();
  }

  /**
   * The time listened, at most the length of the track: the server refuses a longer one, as after
   * a seek back and listening again.
   */
  #ms(): number {
    const ms = Math.round(this.#listened * 1000);
    const length = this.#track?.duration_ms ?? 0;
    return length > 0 ? Math.min(ms, length) : ms;
  }

  /** Sends this play with the time listened so far. */
  #report(): void {
    const track = this.#track!;
    this.#reported = this.#ms();
    this.#pending.push({
      track_id: track.id,
      played_at: this.#playedAt,
      listened_ms: this.#reported
    });
    this.#flush();
  }

  /**
   * Before a sign-out: a play waiting to go again later (`RETRY_MS`) goes now, so no retry
   * fires after the session has ended, to a 401. Resolves once every play sent has its answer; one
   * that fails again waits for `dispose`, which drops it.
   */
  settled(): Promise<void> {
    clearTimeout(this.#retry);
    this.#retry = undefined;
    this.#flush();
    return this.#flushing;
  }

  /**
   * The user signed out: the plays still waiting are dropped and no retry follows, so none goes
   * under the session of whoever signs in next in this tab.
   */
  dispose(): void {
    clearTimeout(this.#retry);
    this.#retry = undefined;
    this.#pending = [];
    this.#track = null;
    this.#sent = false;
  }

  /** Sends the plays waiting, in order; on a failure of the network or the server, again later. */
  #flush(): void {
    if (this.#sending || this.#retry !== undefined) return;
    this.#sending = true;
    this.#flushing = this.#sendPending().finally(() => {
      this.#sending = false;
    });
  }

  async #sendPending(): Promise<void> {
    while (this.#pending.length > 0) {
      if (!(await this.#send(this.#pending[0]))) {
        this.#retry = setTimeout(() => {
          this.#retry = undefined;
          this.#flush();
        }, RETRY_MS);
        return;
      }
      this.#pending.shift();
    }
  }

  /** False if the play should go again: no answer, a server error, or too many requests. */
  async #send(play: Play): Promise<boolean> {
    try {
      const answer = await this.#fetch('/api/plays', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(play),
        // It still goes when the page closes (`finish` on pagehide).
        keepalive: true
      });
      if (answer.ok) this.#onsent?.();
      // A play the server refuses (a track gone, a user signed out) would be refused again.
      return answer.status < 500 && answer.status !== 408 && answer.status !== 429;
    } catch {
      return false;
    }
  }
}
