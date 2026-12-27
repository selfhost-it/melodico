import { SvelteMap } from 'svelte/reactivity';
import { ApiError } from '../api/errors';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { markProgress, refreshBooks, saveProgress } from './api';
import type { AudiobookFilePosition } from './types';

/** Shared by positions following one Play or jump. Only the first send is explicit. */
type Choice = { state: 'new' | 'sending' | 'sent' };

/** A point in a book, and in its file. */
type Place = { position: number; file?: AudiobookFilePosition };

/** One session's ordered progress writes. Only the latest unsent position per book matters. */
export class ProgressWrites {
  #session = new AbortController();
  #saving = Promise.resolve();
  #queued = new SvelteMap<number, Place & { choice: Choice }>();
  #choice: Choice = { state: 'sent' };
  /** The position of the last save, if it failed. */
  #failed?: number;

  constructor(
    private save: typeof saveProgress,
    /** `again`: the same save may succeed later. */
    private retry: (id: number, position: number, again: boolean) => void,
    /** The user went on with the book on another device. */
    private superseded: (id: number) => void
  ) {}

  get disabled() {
    return this.#session.signal.aborted;
  }

  setAllowed(allowed: boolean) {
    if (allowed) {
      if (this.disabled) this.#session = new AbortController();
    } else {
      this.#session.abort();
      this.#saving = Promise.resolve();
      this.#queued.clear();
      this.#choice = { state: 'sent' };
    }
  }

  settled() {
    return this.#saving;
  }

  mark(id: number, at: number | null) {
    // A flush on pagehide can bypass the queue. Drop pending positions and serialize
    // this explicit change after every save already dispatched, including keepalives.
    this.#queued.delete(id);
    const { signal } = this.#session;
    const saved = this.#saving.then(async () => {
      if (signal.aborted) return;
      try {
        await markProgress(id, at, signal);
        return true;
      } catch {
        if (!signal.aborted) toast(m.book_save_failed());
      }
    });
    // Only the menu waits for the new order. Playback and later saves need just the write.
    this.#saving = saved.then(() => {});
    return saved.then((ok) => (ok && !signal.aborted ? refreshBooks() : undefined));
  }

  /** The user played the book or jumped in it. Every other save is automatic. */
  gesture() {
    this.#choice = { state: 'new' };
  }

  queue(id: number, at: Place, immediate = false) {
    const { signal } = this.#session;
    // A queued pause keeps its original choice even if a new chapter starts before dispatch.
    this.#queued.set(id, { ...at, choice: this.#choice });
    if (!immediate) this.#saving = this.#saving.then(() => this.#send(id, false, signal));
  }

  /** Dispatch even a paused or closed book's last position before the page goes away. */
  drain() {
    if (!this.#queued.size) return;
    const sends = Array.from(this.#queued.keys(), (id) => this.#send(id, true));
    this.#saving = Promise.all([this.#saving, ...sends]).then(() => {});
  }

  async #send(id: number, skipCache: boolean, signal = this.#session.signal) {
    if (signal.aborted) return;
    const place = this.#queued.get(id);
    if (!place) return;
    this.#queued.delete(id);
    const { position: at, file, choice } = place;
    const { state } = choice;
    const automatic = state !== 'new';
    if (!automatic) choice.state = 'sending';
    try {
      const saved = await this.save(id, at, skipCache, signal, { automatic, file });
      this.#failed = undefined;
      if (!saved && this.#choice === choice) {
        // A keepalive may overtake Play. Retry its point automatically once Play settles.
        if (state === 'sending') this.retry(id, at, true);
        else this.superseded(id);
      }
    } catch (error) {
      if (signal.aborted) return;
      const refused = error instanceof ApiError && error.status < 500 && error.status !== 429;
      if (this.#choice === choice) this.retry(id, at, !refused);
      // A paused book tries the same position again: one message is enough.
      if (this.#failed !== at) toast(m.book_save_failed());
      this.#failed = at;
    } finally {
      // Even if the answer was lost, the server may have applied the choice already.
      if (!automatic) choice.state = 'sent';
    }
  }
}
