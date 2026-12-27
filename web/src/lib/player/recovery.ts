import { FIRST_DELAY, LAST_DELAY } from '../api/events.svelte';

/** A request without an answer, or a stream that stops, is lost after this long: nothing else may tell. */
export const TIMEOUT = 10_000;

/** `kind`: what the server sends, `original` or a transcode; null for a track that cannot play. */
type Found = { kind: string | null; waited: boolean };

/**
 * Finds out why a stream failed: an audio element tells neither the status nor the headers of its answer.
 * While the server is out of reach, or has every transcode slot taken, it waits and asks again.
 */
export class Recovery {
  #asking?: AbortController;

  constructor(
    private fetch: typeof globalThis.fetch = (input, init) => globalThis.fetch(input, init)
  ) {}

  stop(): void {
    this.#asking?.abort();
  }

  /** What the server says of the stream `url`, and whether that took a wait. Undefined once stopped. */
  async find(url: string): Promise<Found | undefined> {
    this.stop();
    const { signal } = (this.#asking = new AbortController());
    let round = new AbortController();
    const next = () => round.abort();
    signal.addEventListener('abort', next);
    // This also ends a request that left before the network was back.
    addEventListener('online', next, { signal });
    let delay = FIRST_DELAY;
    for (let waited = false; ; waited = true) {
      const answer = await this.#ask(url, round.signal);
      if (signal.aborted) return;
      if (typeof answer !== 'number') {
        // The headers are enough: the transcode of this request gives its slot back.
        this.stop();
        return { kind: answer, waited };
      }
      await sleep(answer || delay, round.signal);
      if (signal.aborted) return;
      // An answer, or a network that is back, starts the waits again from the first.
      delay = answer || round.signal.aborted ? FIRST_DELAY : Math.min(delay * 2, LAST_DELAY);
      round = new AbortController();
    }
  }

  /** The stream the server gives, null for none, or the ms it asks to wait: 0 when nothing says how long. */
  async #ask(url: string, round: AbortSignal): Promise<string | null | number> {
    try {
      // A GET: the HEAD of a transcode answers well even with every slot taken.
      const answer = await this.fetch(url, {
        signal: AbortSignal.any([round, AbortSignal.timeout(TIMEOUT)])
      });
      if (answer.ok) return answer.headers.get('X-Melodico-Stream');
      // Every error of melodico has a code. Without one, or without JSON (`catch`), a proxy answered in place of
      // a server that is starting again.
      const { error } = (await answer.json()) as { error?: { code?: unknown } };
      if (typeof error?.code !== 'string') return 0;
      const busy = answer.status > 500 && error.code !== 'transcode_unavailable';
      return busy ? Number(answer.headers.get('Retry-After')) * 1000 : null;
    } catch {
      return 0;
    }
  }
}

/** Resolves after `ms`, or as soon as `signal` aborts. */
function sleep(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise((done) => {
    if (signal.aborted) return done();
    const timer = setTimeout(done, ms);
    signal.addEventListener('abort', () => {
      clearTimeout(timer);
      done();
    });
  });
}
