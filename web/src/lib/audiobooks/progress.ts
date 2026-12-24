import { SvelteMap } from 'svelte/reactivity';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { markProgress, refreshBooks, saveProgress } from './api';

/** One session's ordered progress writes. Only the latest unsent position per book matters. */
export class ProgressWrites {
  #session = new AbortController();
  #saving = Promise.resolve();
  #queued = new SvelteMap<number, number>();

  constructor(
    private save: typeof saveProgress,
    private retry: (id: number, position: number) => void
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

  queue(id: number, position: number, immediate = false) {
    const { signal } = this.#session;
    this.#queued.set(id, position);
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
    const at = this.#queued.get(id);
    if (at === undefined) return;
    this.#queued.delete(id);
    try {
      await this.save(id, at, skipCache, signal);
    } catch {
      if (signal.aborted) return;
      this.retry(id, at);
      toast(m.book_save_failed());
    }
  }
}
